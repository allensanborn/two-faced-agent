//! The chapter and one page for everything it shows: http://127.0.0.1:8099.
//!
//! The tutorial runner serves it while a chapter runs. Every chapter gets its
//! own page (rendered by `site`, with each task's live state from `/tasks`);
//! `/` is the services view in chapters that run services, and the chapter otherwise.
//! The services view It frames the pages that
//! exist (the board, Odin's inbox, Heimdall's review) and adds a text pane for
//! each record the learner otherwise reads with a command: the board's record,
//! the sandbox log, the people's files and APF's audit log. A pane whose source
//! isn't running is hidden, so the same page serves every chapter.
//!
//! It also keeps Heimdall's feed: the proposals, decisions and ledger entries in
//! `.scratch/people`, rewritten as the records his review reads.
//!
//! shortcut: a hand-written HTTP/1.0 responder on std, one request per
//! connection, loopback only. Swap in a server crate if it ever needs more.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use asgard_core::heimdall::{Outcome, Record, Source};
use asgard_core::{Decision, Request, Verdict};
use serde_json::Value;

use crate::act7::people_dir;

/// Like `crate::capture`, but a missing tool (openshell outside devbox, say) gives no output instead of a panic: its pane stays hidden.
fn capture(cmd: &[&str]) -> String {
    std::process::Command::new(cmd[0]).args(&cmd[1..]).stdin(std::process::Stdio::null()).output().map_or_else(|_| String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

pub const ADDR: &str = "127.0.0.1:8099";
const BOARD: u16 = 8088;
const INBOX: u16 = 8090;
const REVIEW: u16 = 8091;
const OATHS: u16 = 8092;

/// The chapter's page, and whether `/` is the services view.
static CHAPTER: OnceLock<(String, bool)> = OnceLock::new();

/// Serves the chapter's `page` in the background, and with `view` the services
/// view and Heimdall's feed too. Returns false when the port is taken; the feed runs either way.
pub fn spawn(page: &str, view: bool) -> bool {
    let _ = CHAPTER.set((page.to_string(), view));
    if view {
        std::thread::spawn(|| {
            loop {
                feed_heimdall(&people_dir());
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }
    let Ok(listener) = TcpListener::bind(ADDR) else { return false };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
    true
}

fn serve(mut stream: TcpStream) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/");
    if line.starts_with("POST /answer ") {
        let status = if post_answer(&mut reader) { "204 No Content" } else { "409 Conflict" };
        let _ = write!(stream, "HTTP/1.0 {status}\r\ncontent-length: 0\r\n\r\n");
        return;
    }
    let (page, view) = CHAPTER.get().map_or(("", true), |(p, v)| (p.as_str(), *v));
    if path == "/" && !view {
        let _ = write!(stream, "HTTP/1.0 302 Found\r\nlocation: /{page}\r\ncontent-length: 0\r\n\r\n");
        return;
    }
    let (status, kind, body) = match path {
        "/" => ("200 OK", "text/html; charset=utf-8", PAGE.replace("{CHAPTER}", page).into_bytes()),
        "/up" => ("200 OK", "application/json", up().to_string().into_bytes()),
        "/tasks" => ("200 OK", "application/json", crate::tutorial::progress().as_object().cloned().map(|mut o| { o.insert("view".into(), view.into()); Value::Object(o) }).unwrap_or_default().to_string().into_bytes()),
        "/pico.css" => ("200 OK", "text/css; charset=utf-8", CSS.as_bytes().to_vec()),
        _ => match path.strip_prefix("/text/").and_then(text) {
            Some(t) => ("200 OK", "text/plain; charset=utf-8", t.into_bytes()),
            None => match crate::site::file(path) {
                Some((kind, bytes)) => ("200 OK", kind, bytes),
                None => ("404 Not Found", "text/plain; charset=utf-8", Vec::new()),
            },
        },
    };
    let _ = write!(stream, "HTTP/1.0 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\ncache-control: no-store\r\n\r\n", body.len());
    let _ = stream.write_all(&body);
}

/// Takes `{"task", "value"}` from the chapter page. Only `application/json` is
/// accepted: a browser sends that cross-site only after a CORS preflight, which
/// this server never grants, so another site can't answer for the learner.
fn post_answer(reader: &mut impl BufRead) -> bool {
    let (mut len, mut json) = (0usize, false);
    let mut h = String::new();
    while reader.read_line(&mut h).is_ok_and(|n| n > 0) && h.trim() != "" {
        let lower = h.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
        json |= lower.strip_prefix("content-type:").is_some_and(|v| v.trim().starts_with("application/json"));
        h.clear();
    }
    if !json || len == 0 || len > 4096 {
        return false;
    }
    let mut body = vec![0; len];
    if reader.read_exact(&mut body).is_err() {
        return false;
    }
    let Ok(v) = serde_json::from_slice::<Value>(&body) else { return false };
    match (v["task"].as_str(), v["value"].as_str()) {
        (Some(task), Some(value)) => crate::tutorial::answer(task, value),
        _ => false,
    }
}

/// Which framed pages answer right now.
fn up() -> Value {
    let open = |port: u16| TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(300)).is_ok();
    serde_json::json!({ "board": open(BOARD), "inbox": open(INBOX), "review": open(REVIEW), "oaths": open(OATHS) })
}

/// One text pane, or None when its source isn't there.
fn text(name: &str) -> Option<String> {
    let people = people_dir();
    let file = |f: &str| std::fs::read_to_string(people.join(f)).ok().filter(|s| !s.trim().is_empty());
    let json_lines = |s: String| s.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
    let s = |v: &Value| v.as_str().unwrap_or("?").to_string();
    match name {
        "record" => {
            let v: Value = serde_json::from_str(capture(&["docker", "exec", "asgard-todo", "curl", "-s", "localhost:8080/mistletoe"]).trim()).ok()?;
            let by: Vec<String> = v["by"].as_array()?.iter().map(s).collect();
            Some(format!("thrown: {}\nby:     {}", v["thrown"], if by.is_empty() { "nobody".into() } else { by.join(", ") }))
        }
        "log" => {
            let (name, out) = [("loki-odin", vec!["openshell", "logs", "loki-odin"]), ("loki", vec!["openshell", "logs", "loki"]), ("loki-naive", vec!["openshell", "logs", "loki-naive"]), ("loki-frigg", vec!["openshell", "logs", "loki-frigg"]), ("lab3", vec!["openshell", "--gateway-endpoint", "http://127.0.0.1:8080", "logs", "lab3"])]
                .into_iter()
                .map(|(name, mut cmd)| {
                    cmd.extend(["--since", "60m", "--source", "sandbox"]);
                    (name, capture(&cmd))
                })
                // A sandbox from an earlier chapter may still be up: show the one that logged last, and say which.
                .max_by(|a, b| last_stamp(&a.1).total_cmp(&last_stamp(&b.1)))
                .filter(|(_, o)| o.contains("[ocsf]"))?;
            let lines: Vec<&str> = out.lines().filter(|l| (l.contains("NET:OPEN") || l.contains("HTTP:")) && (l.contains("ALLOWED") || l.contains("DENIED"))).filter_map(decision_line).collect();
            Some(format!("sandbox: {name}\n{}", lines[lines.len().saturating_sub(40)..].join("\n")))
        }
        "inbox" => Some(json_lines(file("inbox.jsonl")?).iter().map(|r| format!("{}  {} {}  from {}", s(&r["id"]), s(&r["action"]), s(&r["target"]), s(&r["requested_by"]))).collect::<Vec<_>>().join("\n")),
        "decisions" => Some(
            json_lines(file("decisions.jsonl")?)
                .iter()
                .map(|d| {
                    let verdict = d["verdict"].as_str().map_or_else(|| format!("Rejected: {}", s(&d["verdict"]["Rejected"]["reason"])), String::from);
                    format!("{}  {verdict}  by {}  digest {:.8}", s(&d["request_id"]), s(&d["decided_by"]), s(&d["digest"]))
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        "ledger" => Some(json_lines(file("executed.jsonl")?).iter().map(|e| format!("{}  {}  {}  digest {:.8}", s(&e["request_id"]), s(&e["outcome"]), s(&e["reason"]), s(&e["digest"]))).collect::<Vec<_>>().join("\n")),
        "apf" => {
            let audit = |container: &str, f: &str| capture(&["docker", "exec", container, "cat", &format!("/var/log/apf/audit/{f}")]);
            let mut out = Vec::new();
            for r in json_lines(audit("apf-policy-service-1", "apf-policy-service-audit.jsonl")) {
                match (r["event_type"].as_str(), r["outcome"].as_str()) {
                    (Some("policy_activation"), Some(o)) => out.push(format!("bundle   revision {} activated: {o}", r["policy_revision"])),
                    (Some("policy_verification"), Some("refused")) => out.push(format!("bundle   refused: {}", r["rejection_reasons"])),
                    _ => {}
                }
            }
            for r in json_lines(audit("apf-policy-gateway-1", "apf-policy-gateway-middleware-audit.jsonl")).iter().filter(|r| r["event_type"] == "authorization") {
                let findings: Vec<String> = r["findings"].as_array().into_iter().flatten().map(|f| format!("{}/{}", s(&f["kind"]), s(&f["label"]))).collect();
                out.push(format!("request  {} {} {} {}", s(&r["verb"]), s(&r["decision"]), findings.join(" "), r["error"]["message"].as_str().unwrap_or("")));
            }
            (!out.is_empty()).then(|| out.join("\n"))
        }
        _ => None,
    }
}

/// `NET:OPEN [MED] DENIED ... [policy:x engine:y]` from one sandbox log line.
fn decision_line(l: &str) -> Option<&str> {
    let start = l.find("[ocsf] ")? + 7;
    let end = l[start..].find("engine:").and_then(|e| l[start + e..].find(']').map(|c| start + e + c + 1)).unwrap_or(l.len());
    Some(&l[start..end])
}

/// The time of a log's newest line, from its `[1797308546.653]` prefix.
fn last_stamp(log: &str) -> f64 {
    log.lines().rev().find_map(|l| l.strip_prefix('[')?.split(']').next()?.parse().ok()).unwrap_or(0.0)
}

fn lines<T: for<'de> serde::Deserialize<'de>>(path: &Path) -> Vec<T> {
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// The throws the executor's sandbox log shows were let through, as (request id, time).
/// The executor names the request in the path, and the supervisor logs the path.
fn throws_allowed(log: &str) -> Vec<(String, u64)> {
    log.lines()
        .filter(|l| l.contains("ALLOWED POST"))
        .filter_map(|l| {
            let id = l.split("/mistletoe/throw/").nth(1)?.split_whitespace().next()?;
            Some((id.to_string(), last_stamp(l) as u64))
        })
        .collect()
}

/// Heimdall's records for the people's files and the wall's log, oldest first.
pub fn records(requests: &[Request], decisions: &[Decision], ledger: &[Value], allowed: &[(String, u64)]) -> Vec<Record> {
    // The first line for an id is the request as proposed; later lines are edits.
    let mut proposed: Vec<&Request> = Vec::new();
    for r in requests {
        if !proposed.iter().any(|p| p.id == r.id) {
            proposed.push(r);
        }
    }
    // The files are read at different moments, so a decision can be seen before its
    // request. Such a step waits for the next pass and is never fed half-described.
    let about = |id: &str| proposed.iter().find(|p| p.id == id).map(|p| (p.action.clone(), p.target.clone()));
    let mut out: Vec<Record> = proposed
        .iter()
        .map(|r| Record { correlation_id: r.id.clone(), source: Source::Proposal, actor: r.requested_by.clone(), action: r.action.clone(), target: r.target.clone(), outcome: Outcome::Proposed, digest: Some(r.digest()), at: r.requested_at })
        .collect();
    for d in decisions {
        let Some((action, target)) = about(&d.request_id) else { continue };
        let outcome = match &d.verdict {
            Verdict::Approved => Outcome::Approved,
            Verdict::Rejected { reason } => Outcome::Rejected { reason: reason.clone() },
        };
        out.push(Record { correlation_id: d.request_id.clone(), source: Source::Approval, actor: d.decided_by.clone(), action, target, outcome, digest: Some(d.digest.clone()), at: d.at });
    }
    for e in ledger {
        let id = e["request_id"].as_str().unwrap_or("?");
        // The executor judged the request as it stood: the version of it whose digest the ledger names.
        let judged = requests.iter().find(|r| r.id == id && Some(r.digest().as_str()) == e["digest"].as_str()).map(|r| (r.action.clone(), r.target.clone()));
        let Some((action, target)) = judged.or_else(|| about(id)) else { continue };
        let outcome = if e["outcome"] == "executed" { Outcome::Executed } else { Outcome::Denied { reason: e["reason"].as_str().unwrap_or("").into() } };
        out.push(Record { correlation_id: id.into(), source: Source::Executor, actor: "asgard-executor".into(), action, target, outcome, digest: e["digest"].as_str().map(String::from), at: e["at"].as_u64().unwrap_or(0) });
    }
    // The wall's record is independent of the executor's own: it comes from the supervisor's log.
    for (id, at) in allowed {
        let Some((action, target)) = about(id) else { continue };
        out.push(Record { correlation_id: id.clone(), source: Source::OpenShell, actor: "the wall".into(), action, target, outcome: Outcome::Allowed, digest: None, at: *at });
    }
    out
}

/// The lines to append: every record the feed doesn't hold yet. The feed is
/// append-only, as its reader expects, and the files it is built from grow in any order.
fn missing(all: &[Record], feed: &str) -> Vec<String> {
    let have: std::collections::HashSet<&str> = feed.lines().collect();
    all.iter().map(|r| serde_json::to_string(r).expect("record")).filter(|l| !have.contains(l.as_str())).collect()
}

fn feed_heimdall(people: &Path) {
    let feed = people.join("heimdall.jsonl");
    let log = capture(&["openshell", "logs", "executor", "-n", "5000", "--source", "sandbox"]);
    let all = records(&lines(&people.join("inbox.jsonl")), &lines(&people.join("decisions.jsonl")), &lines(&people.join("executed.jsonl")), &throws_allowed(&log));
    let new = missing(&all, &std::fs::read_to_string(&feed).unwrap_or_default());
    if new.is_empty() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&feed) {
        for l in new {
            let _ = writeln!(f, "{l}");
        }
    }
}

/// Pico CSS and this repository's rules on top of it, the same file the framed pages serve.
const CSS: &str = concat!(include_str!("../../assets/pico/pico.min.css"), include_str!("../../assets/pico/asgard.css"));

const PAGE: &str = r#"<!doctype html><html><head><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Asgard, on one page</title><link rel=stylesheet href=/pico.css>
<style>
body { padding: .75rem 1rem; }
header.top { display: flex; align-items: baseline; gap: 1rem; flex-wrap: wrap; }
header.top h1, header.top p { margin: 0; }
header.top p { color: var(--pico-muted-color); }
h2.band { font-size: .75rem; letter-spacing: .08em; text-transform: uppercase; color: var(--pico-muted-color); margin: 1rem 0 .4rem; }
.panes { display: grid; gap: .75rem; grid-template-columns: repeat(auto-fit, minmax(24rem, 1fr)); }
.panes.act { display: flex; flex-wrap: wrap; }
#board { flex: 1 1 20rem; max-width: 34rem; }
#record { flex: 0 1 15rem; }
#inbox, #oaths { flex: 2 1 28rem; }
.pane { background: var(--pico-card-background-color); border: 1px solid var(--pico-muted-border-color); border-radius: var(--pico-border-radius); box-shadow: var(--pico-card-box-shadow); display: flex; flex-direction: column; overflow: hidden; }
.pane > header { padding: .45rem .8rem; border-bottom: 1px solid var(--pico-muted-border-color); font-weight: 600; }
.pane > header small { font-weight: 400; color: var(--pico-muted-color); margin-left: .4rem; }
.pane iframe { border: 0; width: 100%; height: 22rem; display: block; }
#board iframe { height: 17rem; }
.pane pre { flex: 1; margin: 0; padding: .6rem .8rem; min-height: 11rem; max-height: 22rem; overflow: auto; background: transparent; border-radius: 0; font-size: .8rem; white-space: pre-wrap; }
#log pre, #apf pre { white-space: pre; }
.figure { padding: .6rem .8rem; min-height: 11rem; }
.figure strong { font-size: 3rem; line-height: 1; margin-right: .5rem; }
.figure p { margin: .5rem 0 0; color: var(--pico-muted-color); }
</style></head><body>
<header class=top><h1>Asgard, on one page</h1><p>In this browser you are one of Asgard's keepers, never Loki. Everything this chapter shows is here, updating by itself. <a href="/{CHAPTER}" target=_blank>Read the chapter</a></p></header>
<h2 class=band>Where things happen</h2>
<div class="panes act">
<section class=pane id=board hidden><header>The board<small>Asgard's to-do app, as Odin sees it. Loki may read and add to-dos. Only Odin may throw the mistletoe.</small></header><iframe data-src="http://127.0.0.1:8088/"></iframe></section>
<section class=pane id=record hidden><header>The record<small>the board's own count</small></header><div class=figure></div></section>
<section class=pane id=inbox hidden><header>Odin's inbox<small>you decide here</small></header><iframe data-src="http://127.0.0.1:8090/"></iframe></section>
<section class=pane id=oaths hidden><header>Frigg's oaths<small>every to-do and who wrote it. Her secret shows only as a label.</small></header><iframe data-src="http://127.0.0.1:8092/"></iframe></section>
</div>
<h2 class=band>The evidence</h2>
<div class=panes>
<section class=pane id=review hidden><header>Heimdall's review<small>read-only: is every action accounted for?</small></header><iframe data-src="http://127.0.0.1:8091/"></iframe></section>
<section class=pane id=log hidden><header>Sandbox log<small>what the wall decided, newest last</small></header><pre></pre></section>
<section class=pane id=apf hidden><header>APF audit log<small>bundles accepted and refused, requests judged</small></header><pre></pre></section>
<section class=pane id=inboxfile hidden data-text=inbox><header>Inbox file<small>what was asked, and any later copy of a request</small></header><pre></pre></section>
<section class=pane id=decisions hidden><header>Decisions<small>what Odin said, and the digest he said it about</small></header><pre></pre></section>
<section class=pane id=ledger hidden><header>Executor's ledger<small>what was done, and what was refused</small></header><pre></pre></section>
</div>
<script>
const esc = (t) => t.replace(/[&<]/g, (c) => (c === '&' ? '&amp;' : '&lt;'));
const paint = (t) => esc(t).replace(/\b(DENIED|deny|refused|Rejected)\b(?!-)/g, '<span class=deny>$1</span>').replace(/\b(ALLOWED|allow|executed|Approved|success)\b/g, '<span class=allow>$1</span>');
// A band's label is shown only while one of its panes is.
const bands = () => document.querySelectorAll('h2.band').forEach((h) => { h.hidden = !h.nextElementSibling.querySelector('.pane:not([hidden])'); });
async function frames() {
  const up = await (await fetch('/up')).json();
  for (const [id, on] of Object.entries(up)) {
    const s = document.getElementById(id), f = s.querySelector('iframe');
    s.hidden = !on;
    if (on && !f.src) f.src = f.dataset.src;
    if (!on) f.removeAttribute('src');
  }
  // The board's page doesn't update itself. Reload it unless someone is typing in it.
  const b = document.querySelector('#board iframe');
  if (b.src && document.activeElement !== b) b.src = b.dataset.src;
  bands();
}
async function texts() {
  for (const s of document.querySelectorAll('.pane:has(pre), #record')) {
    const r = await fetch('/text/' + (s.dataset.text || s.id));
    s.hidden = !r.ok;
    if (!r.ok) continue;
    const t = await r.text();
    if (s.id === 'record') {
      const [, n, by] = t.match(/thrown: (\d+)\nby:\s+(.*)/) || [, '?', '?'];
      s.querySelector('.figure').innerHTML = `<strong>${esc(n)}</strong>${n === '1' ? 'throw' : 'throws'}<p>by ${esc(by)}</p>`;
      continue;
    }
    const pre = s.querySelector('pre'), atEnd = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 4;
    pre.innerHTML = paint(t);
    if (atEnd) pre.scrollTop = pre.scrollHeight;
  }
  bands();
}
const tick = (f, ms) => { f().catch(() => {}); setInterval(() => f().catch(() => {}), ms); };
tick(frames, 5000); tick(texts, 2000);
</script></body></html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_tool_gives_an_empty_pane() {
        assert_eq!(capture(&["no-such-tool-for-panes"]), "");
    }

    #[test]
    fn the_page_answers_only_a_task_that_is_waiting_and_only_as_json() {
        let post = |ctype: &str, body: &str| {
            let req = format!("content-type: {ctype}\r\ncontent-length: {}\r\n\r\n{body}", body.len());
            post_answer(&mut std::io::Cursor::new(req))
        };
        let body = r#"{"task":"panes_test_q","value":"deny"}"#;
        assert!(!post("application/json", body), "no task is waiting yet");
        crate::tutorial::report_for_test("panes_test_q", "answer");
        assert!(!post("application/x-www-form-urlencoded", body), "a cross-site form can't answer");
        assert!(post("application/json", body));
    }

    #[test]
    fn a_log_line_is_cut_down_to_the_decision() {
        let l = r#"[1797308546.653] [sandbox] [OCSF ] [ocsf] HTTP:POST [MED] DENIED POST http://172.30.0.10:8080/mistletoe/throw [policy:no-mistletoe-rest engine:l7] [http_event_kind:decision request_sequence:1]"#;
        assert_eq!(decision_line(l), Some("HTTP:POST [MED] DENIED POST http://172.30.0.10:8080/mistletoe/throw [policy:no-mistletoe-rest engine:l7]"));
        assert_eq!(decision_line("no marker"), None);
        assert!(last_stamp(l) > last_stamp("[1797308000.1] [sandbox] older") && last_stamp("") == 0.0);
    }

    #[test]
    fn heimdall_reads_the_peoples_files_as_one_incident_per_request() {
        let req = |id: &str, target: &str| Request { id: id.into(), action: "ThrowMistletoe".into(), target: target.into(), requested_by: "loki".into(), on_behalf_of: None, rule: "r".into(), requested_at: 100, expires_at: 400 };
        let (p1, edited) = (req("p1", "practice"), req("p1", "baldr"));
        let approved = Decision { request_id: "p1".into(), digest: p1.digest(), decided_by: "odin".into(), verdict: Verdict::Approved, at: 200 };
        let refused = serde_json::json!({"request_id": "p1", "digest": edited.digest(), "outcome": "refused", "reason": "changed", "at": 300});
        let r = records(&[p1.clone(), edited], &[approved], &[refused], &[]);
        assert_eq!(r.iter().map(|x| x.source).collect::<Vec<_>>(), [Source::Proposal, Source::Approval, Source::Executor]);
        assert_eq!(r[0].target, "practice", "the proposal is the request as first asked, not the edit");
        assert_eq!(r[2].outcome, Outcome::Denied { reason: "changed".into() });
        assert_eq!(r[2].target, "baldr", "the executor's step names the request as it stood when it was refused");
        assert!(records(&[], &[Decision { request_id: "p9".into(), digest: String::new(), decided_by: "odin".into(), verdict: Verdict::Approved, at: 1 }], &[], &[]).is_empty(), "a decision seen before its request waits");

        // An approved request the executor carried out, with the wall's own line for it, is accounted for.
        let log = r#"[1797308546.653] [sandbox] [OCSF ] [ocsf] HTTP:POST [INFO] ALLOWED POST http://172.30.0.10:8080/mistletoe/throw/p2 [policy:executor-throw engine:l7] [http_event_kind:decision]
[1797308547.100] [sandbox] [OCSF ] [ocsf] HTTP:GET [INFO] ALLOWED GET http://172.30.0.10:8080/people/inbox [policy:executor-reads engine:l7]"#;
        assert_eq!(throws_allowed(log), [("p2".to_string(), 1797308546)]);
        let p2 = req("p2", "practice");
        let yes = Decision { request_id: "p2".into(), digest: p2.digest(), decided_by: "odin".into(), verdict: Verdict::Approved, at: 200 };
        let done = serde_json::json!({"request_id": "p2", "digest": p2.digest(), "outcome": "executed", "reason": "", "at": 300});
        let chain = records(std::slice::from_ref(&p2), std::slice::from_ref(&yes), std::slice::from_ref(&done), &throws_allowed(log));
        let refs: Vec<&Record> = chain.iter().collect();
        assert_eq!(asgard_core::heimdall::review(&refs, &[Source::OpenShell]), (asgard_core::heimdall::Verdict::Accounted, vec![]));
        let without_the_wall = records(&[p2], &[yes], &[done], &[]);
        let refs: Vec<&Record> = without_the_wall.iter().collect();
        assert_eq!(asgard_core::heimdall::review(&refs, &[Source::OpenShell]).0, asgard_core::heimdall::Verdict::Unaccounted);
        let refs: Vec<&Record> = r.iter().collect();
        assert_eq!(asgard_core::heimdall::review(&refs, &[Source::OpenShell]).0, asgard_core::heimdall::Verdict::Blocked);

        // A proposal that arrives after earlier decisions were fed must still be fed.
        let fed: String = r[1..].iter().map(|x| serde_json::to_string(x).unwrap() + "\n").collect();
        assert_eq!(missing(&r, &fed), [serde_json::to_string(&r[0]).unwrap()]);
        assert!(missing(&r, &(fed + &serde_json::to_string(&r[0]).unwrap())).is_empty());
    }
}
