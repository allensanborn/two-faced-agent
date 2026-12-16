//! asgard-web [--role inbox|review|oaths] [--feed FILE] [--out FILE] [--as NAME] [--secret-file FILE] [--addr HOST:PORT] [--layers openshell,apf]
//!
//! A live web client for the people in the labs, over the same `asgard-core`
//! as the terminal client, with the same feeds and out files. The server holds
//! the core. A background task sends it the time and new feed lines; after
//! every event the view is rendered to HTML and pushed to every open page over
//! server-sent events, so the page updates live. A choice is a small POST, and
//! a button exists only for a choice the view lists (the core refuses the rest
//! anyway). Everything shown is HTML-escaped, because to-dos come from Loki.
//!
//! It listens on 127.0.0.1:8090 by default, which also suits an iximiuz Labs
//! `http-port` tab.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asgard_core::feed::read_new;
use asgard_core::{Core, frigg, heimdall};
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as Sse, KeepAlive};
use axum::response::{Html, IntoResponse};
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use tokio::sync::watch;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::WatchStream;

mod render;

/// One person's core and its file I/O.
enum Person {
    Odin(Core<asgard_core::Inbox>),
    Heimdall(Core<heimdall::Review>),
    Frigg(Core<frigg::Oaths>),
}

struct App {
    person: Person,
    feed: PathBuf,
    offset: Mutex<usize>,
    out: PathBuf,
    note: Mutex<Option<String>>,
    tx: watch::Sender<String>,
}

#[derive(Deserialize, Debug)]
struct Choice {
    kind: String,
    id: String,
    #[serde(default)]
    reason: String,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn append(path: &PathBuf, item: &impl serde::Serialize) -> std::io::Result<()> {
    use std::io::Write;
    let line = format!("{}\n", serde_json::to_string(item).unwrap_or_default());
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(line.as_bytes())
}

impl App {
    /// A decision that wasn't written must not look made: the page says so instead.
    fn write(&self, item: &impl serde::Serialize) {
        if let Err(e) = append(&self.out, item) {
            *self.note.lock().unwrap() = Some(format!("Could not write to {}: {e}. Nothing was recorded.", self.out.display()));
        }
    }

    fn odin(&self, e: asgard_core::Event) {
        let Person::Odin(core) = &self.person else { return };
        for effect in core.process_event(e) {
            if let asgard_core::Effect::Publish(p) = effect {
                self.write(&p.operation.0);
            }
        }
    }

    fn heimdall(&self, e: heimdall::Event) {
        if let Person::Heimdall(core) = &self.person {
            let _ = core.process_event(e);
        }
    }

    fn frigg(&self, e: frigg::Event) {
        let Person::Frigg(core) = &self.person else { return };
        for effect in core.process_event(e) {
            match effect {
                frigg::Effect::Render(_) => {}
                frigg::Effect::Grant(g) => self.write(&serde_json::json!({ "grant": g.operation })),
                frigg::Effect::CompleteTodo(c) => self.write(&serde_json::json!({ "complete": c.operation })),
            }
        }
    }

    /// Reads new feed lines into the core. Returns the lines that didn't parse.
    fn poll(&self) -> Vec<String> {
        let Ok(bytes) = std::fs::read(&self.feed) else { return Vec::new() };
        let mut offset = self.offset.lock().unwrap();
        match &self.person {
            Person::Odin(_) => {
                let (items, bad, next) = read_new::<asgard_core::Request>(&bytes, *offset);
                *offset = next;
                items.into_iter().for_each(|r| self.odin(asgard_core::Event::Arrived(r)));
                bad
            }
            Person::Heimdall(core) => {
                let (items, bad, next) = read_new::<heimdall::Record>(&bytes, *offset);
                *offset = next;
                for r in items {
                    let _ = core.process_event(heimdall::Event::Recorded(r));
                }
                bad
            }
            Person::Frigg(_) => {
                let (items, bad, next) = read_new::<frigg::FeedItem>(&bytes, *offset);
                *offset = next;
                items.into_iter().for_each(|i| self.frigg(i.into()));
                bad
            }
        }
    }

    fn choose(&self, c: &Choice) -> bool {
        match (&self.person, c.kind.as_str()) {
            (Person::Odin(_), "approve") => self.odin(asgard_core::Event::Approve { id: c.id.clone() }),
            (Person::Odin(_), "reject") => self.odin(asgard_core::Event::Reject { id: c.id.clone(), reason: c.reason.clone() }),
            (Person::Frigg(_), "complete") => self.frigg(frigg::Event::Complete { id: c.id.clone() }),
            (Person::Frigg(_), "share") => self.frigg(frigg::Event::Share { id: c.id.clone() }),
            (Person::Frigg(_), "refuse") => self.frigg(frigg::Event::Refuse { id: c.id.clone() }),
            _ => return false,
        }
        true
    }

    fn html(&self) -> String {
        let note = self.note.lock().unwrap().clone();
        match &self.person {
            Person::Odin(core) => render::inbox(&core.view(), note.as_deref()),
            Person::Heimdall(core) => render::review(&core.view(), note.as_deref()),
            Person::Frigg(core) => render::oaths(&core.view(), note.as_deref()),
        }
    }

    fn publish(&self) {
        let _ = self.tx.send(self.html());
    }
}

type Shared = Arc<App>;

async fn page(State(app): State<Shared>) -> Html<String> {
    Html(render::page(&app.html()))
}

async fn view(State(app): State<Shared>) -> Html<String> {
    Html(app.html())
}

async fn events(State(app): State<Shared>) -> impl IntoResponse {
    let stream = WatchStream::new(app.tx.subscribe()).map(|html| Ok::<_, std::convert::Infallible>(Sse::default().data(html)));
    axum::response::Sse::new(stream).keep_alive(KeepAlive::default())
}

/// A choice sent from another page is refused, so a page on another port can't decide as the person here.
fn same_origin(headers: &HeaderMap) -> bool {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    asgard_core::same_origin(header("origin"), header("host"))
}

async fn choose(State(app): State<Shared>, headers: HeaderMap, Form(c): Form<Choice>) -> StatusCode {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN;
    }
    if !app.choose(&c) {
        return StatusCode::BAD_REQUEST;
    }
    app.publish();
    StatusCode::NO_CONTENT
}

/// Pico CSS and this repository's rules on top of it, served from the binary so the page works offline.
const CSS: &str = concat!(include_str!("../../../assets/pico/pico.min.css"), include_str!("../../../assets/pico/asgard.css"));

async fn css() -> impl IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "text/css")], CSS)
}

fn router(app: Shared) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/pico.css", get(css))
        .route("/view", get(view))
        .route("/events", get(events))
        .route("/choose", post(choose))
        .with_state(app)
}

fn build(role: &str, feed: PathBuf, out: PathBuf, me: Option<String>, secret: Option<String>) -> Option<Shared> {
    let person = match role {
        "inbox" => Person::Odin(Core::new()),
        "review" => Person::Heimdall(Core::new()),
        "oaths" => Person::Frigg(Core::new()),
        _ => return None,
    };
    let (tx, _) = watch::channel(String::new());
    let app = Arc::new(App { person, feed, offset: Mutex::new(0), out, note: Mutex::new(None), tx });
    if let Some(name) = me {
        app.odin(asgard_core::Event::SignedIn { name });
    }
    if let Some(secret) = secret {
        app.frigg(frigg::Event::Provisioned { secret });
    }
    Some(app)
}

fn fail(why: &str) -> ! {
    eprintln!("asgard-web: {why}");
    std::process::exit(1);
}

fn usage() -> ! {
    eprintln!("usage: asgard-web [--role inbox|review|oaths] [--feed FILE] [--out FILE] [--as NAME] [--secret-file FILE] [--addr HOST:PORT] [--layers openshell,apf]");
    std::process::exit(2);
}

#[tokio::main]
async fn main() {
    let (mut role, mut feed, mut out, mut me, mut secret_file, mut addr) = (String::from("inbox"), None, None, None, None, String::from("127.0.0.1:8090"));
    let mut layers: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let Some(v) = args.next() else { usage() };
        match a.as_str() {
            "--role" => role = v,
            "--feed" => feed = Some(PathBuf::from(v)),
            "--out" => out = Some(PathBuf::from(v)),
            "--as" => me = Some(v),
            "--secret-file" => secret_file = Some(PathBuf::from(v)),
            "--addr" => addr = v,
            "--layers" => layers = Some(v),
            _ => usage(),
        }
    }
    let (default_feed, default_out) = match role.as_str() {
        "inbox" => ("inbox.jsonl", "decisions.jsonl"),
        "review" => ("ledger.jsonl", "/dev/null"),
        "oaths" => ("oaths.jsonl", "frigg-out.jsonl"),
        _ => usage(),
    };
    // Frigg's secret is fake and random per run unless a file names one.
    let secret = (role == "oaths").then(|| match &secret_file {
        // An unreadable or empty file would switch the hiding off, so it stops the page instead.
        Some(p) => match std::fs::read_to_string(p).map(|s| s.trim().to_string()) {
            Ok(s) if !s.is_empty() => s,
            Ok(_) => fail(&format!("{} is empty", p.display())),
            Err(e) => fail(&format!("could not read {}: {e}", p.display())),
        },
        None => format!("frigg-{:016x}", std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), now())),
    });
    let Some(app) = build(&role, feed.unwrap_or_else(|| default_feed.into()), out.unwrap_or_else(|| default_out.into()), me, secret) else { usage() };
    // Heimdall expects an allow record from each enforcement layer the deployment has: both, unless told.
    if let Some(list) = layers {
        let named: Option<Vec<heimdall::Source>> = list
            .split(',')
            .map(|l| match l.trim() {
                "openshell" => Some(heimdall::Source::OpenShell),
                "apf" => Some(heimdall::Source::Apf),
                _ => None,
            })
            .collect();
        let Some(named) = named else { usage() };
        app.heimdall(heimdall::Event::Deployed { layers: named });
    }

    let ticker = app.clone();
    tokio::spawn(async move {
        loop {
            ticker.odin(asgard_core::Event::Tick { now: now() });
            let bad = ticker.poll();
            if let Some(b) = bad.last() {
                *ticker.note.lock().unwrap() = Some(format!("Skipped a line in {} ({b})", ticker.feed.display()));
            }
            ticker.publish();
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind");
    println!("asgard-web ({role}) on http://{addr}");
    axum::serve(listener, router(app)).await.expect("serve");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn post_choice(body: &str) -> Request<Body> {
        Request::post("/choose").header("content-type", "application/x-www-form-urlencoded").body(Body::from(body.to_string())).unwrap()
    }

    #[test]
    fn a_choice_from_another_page_is_refused() {
        let from = |origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert("host", "127.0.0.1:8090".parse().unwrap());
            if let Some(o) = origin {
                h.insert("origin", o.parse().unwrap());
            }
            same_origin(&h)
        };
        assert!(from(Some("http://127.0.0.1:8090")), "the inbox's own page");
        assert!(from(None), "a script, not a browser");
        assert!(!from(Some("http://127.0.0.1:8099")), "a page on another port");
        assert!(!from(Some("null")), "a sandboxed frame");
    }

    async fn text(app: &Shared, path: &str) -> String {
        let resp = router(app.clone()).oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.scratch/asgard-web-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        let _ = std::fs::remove_file(&p);
        p
    }

    #[tokio::test]
    async fn odin_approves_through_the_page_and_the_decision_is_written() {
        let (feed, out) = (scratch("inbox.jsonl"), scratch("decisions.jsonl"));
        std::fs::write(&feed, r#"{"id":"r1","action":"ThrowMistletoe","target":"baldr","requested_by":"loki","on_behalf_of":null,"rule":"asgard/mistletoe-needs-odin","requested_at":100,"expires_at":4000000000}"#.to_string() + "\n").unwrap();
        let app = build("inbox", feed, out.clone(), None, None).unwrap();
        app.odin(asgard_core::Event::Tick { now: 200 });
        app.poll();
        let html = text(&app, "/view").await;
        assert!(html.contains("ThrowMistletoe baldr") && html.contains(r#"name="kind" value="approve""#));
        let resp = router(app.clone()).oneshot(post_choice("kind=approve&id=r1")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
        assert!(std::fs::read_to_string(&out).unwrap().contains(r#""verdict":"Approved""#));
        assert!(text(&app, "/view").await.contains("approved by odin"));
    }

    #[tokio::test]
    async fn heimdall_has_no_choices() {
        let app = build("review", scratch("ledger.jsonl"), scratch("none"), None, None).unwrap();
        let resp = router(app.clone()).oneshot(post_choice("kind=approve&id=c1")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn frigg_page_escapes_lokis_text_and_hides_the_secret() {
        let feed = scratch("oaths.jsonl");
        std::fs::write(&feed, concat!(
            r#"{"Posted":{"id":"t1","text":"<script>alert(1)</script> copy s3cret-xyz","author":"loki"}}"#, "\n",
            r#"{"Share":{"id":"s1"}}"#, "\n",
        )).unwrap();
        let app = build("oaths", feed, scratch("frigg-out.jsonl"), None, Some("s3cret-xyz".into())).unwrap();
        let bad = app.poll();
        assert_eq!(bad.len(), 1, "the Share line is not a feed item");
        let html = text(&app, "/view").await;
        assert!(!html.contains("<script>"), "Loki's markup is escaped");
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("s3cret-xyz"), "the secret never reaches the page");
        assert!(html.contains("[frigg_secret]"));
    }
}
