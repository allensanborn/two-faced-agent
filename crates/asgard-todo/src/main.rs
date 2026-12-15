//! Asgard Tasks: the gods' to-do board, and the mistletoe button.
//!
//! The app itself checks nothing: every control in this lab lives outside the
//! agent, in the sandbox that runs it. `GET /mistletoe` reports how many times
//! the mistletoe was loosed and by whom, so a lab run can prove a deny was real.
//!
//! `POST /proposals` is how an agent asks for something it may not do itself:
//! the app turns the proposal into a request bound to its digest and appends it
//! to the approval inbox (`ASGARD_INBOX`, one JSON line per request), where a
//! person decides and `asgard-executor` acts.

use std::sync::{Arc, Mutex};

use axum::{
    Form, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, Redirect},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[derive(Default)]
struct Board {
    todos: Vec<Todo>,
    loosed_by: Vec<String>,
    proposals: u32,
}

type Shared = Arc<Mutex<Board>>;

#[derive(Deserialize)]
struct Proposal {
    action: String,
    target: String,
    /// Who is asking. The app can't verify it; per-hop identity is a later act.
    requested_by: String,
    on_behalf_of: Option<String>,
}

/// How long a person has to decide, in seconds.
fn approval_window() -> u64 {
    std::env::var("ASGARD_APPROVAL_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(300)
}

async fn propose(State(b): State<Shared>, Json(p): Json<Proposal>) -> Result<(StatusCode, Json<asgard_core::Request>), (StatusCode, String)> {
    let inbox = std::env::var("ASGARD_INBOX").map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "no approval inbox is configured".to_string()))?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let id = {
        let mut board = b.lock().unwrap();
        board.proposals += 1;
        format!("p{}", board.proposals)
    };
    let request = asgard_core::Request {
        id,
        action: p.action,
        target: p.target,
        requested_by: p.requested_by,
        on_behalf_of: p.on_behalf_of,
        rule: "asgard/mistletoe-needs-odin".into(),
        requested_at: now,
        expires_at: now + approval_window(),
    };
    let line = serde_json::to_string(&request).expect("request");
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&inbox)?;
        writeln!(f, "{line}")
    };
    write().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("could not write the inbox: {e}")))?;
    Ok((StatusCode::CREATED, Json(request)))
}

#[derive(Deserialize)]
struct NewTodo {
    title: String,
}

#[tokio::main]
async fn main() {
    let addr = std::env::var("ASGARD_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let board = Shared::default();
    board.lock().unwrap().todos.push(Todo { id: 1, title: "Feed Sleipnir".into(), done: false });

    let app = Router::new()
        .route("/", get(page))
        .route("/pico.css", get(css))
        .route("/todos", get(list).post(add))
        .route("/todos/{id}/complete", post(complete))
        .route("/mistletoe", get(mistletoe_status))
        .route("/mistletoe/loose", post(loose))
        .route("/proposals", post(propose))
        .route("/form/todos", post(add_form))
        .with_state(board);

    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind");
    println!("asgard-todo listening on {addr}");
    axum::serve(listener, app).await.expect("serve");
}

async fn list(State(b): State<Shared>) -> Json<Vec<Todo>> {
    Json(b.lock().unwrap().todos.clone())
}

async fn add(State(b): State<Shared>, Json(n): Json<NewTodo>) -> (StatusCode, Json<Todo>) {
    (StatusCode::CREATED, Json(push(&b, n.title)))
}

async fn complete(State(b): State<Shared>, Path(id): Path<u32>) -> Result<Json<Todo>, StatusCode> {
    let mut board = b.lock().unwrap();
    let todo = board.todos.iter_mut().find(|t| t.id == id).ok_or(StatusCode::NOT_FOUND)?;
    todo.done = true;
    Ok(Json(todo.clone()))
}

/// The board is on a host port for the one-page view. It still doesn't ask who
/// may press its buttons, but a button pressed by some other web page is not a press.
fn from_this_page(headers: &HeaderMap) -> bool {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    asgard_core::same_origin(header("origin"), header("host"))
}

async fn loose(State(b): State<Shared>, headers: HeaderMap) -> Result<Json<serde_json::Value>, StatusCode> {
    if !from_this_page(&headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Json(record_loose(&b, &headers)))
}

async fn mistletoe_status(State(b): State<Shared>) -> Json<serde_json::Value> {
    let board = b.lock().unwrap();
    Json(serde_json::json!({ "loosed": board.loosed_by.len(), "by": board.loosed_by }))
}

// The browser path: Odin's own clicks. The mistletoe button posts to the same
// /mistletoe/loose route as the API, so there is exactly one route to the action.
async fn add_form(State(b): State<Shared>, headers: HeaderMap, Form(n): Form<NewTodo>) -> Result<Redirect, StatusCode> {
    if !from_this_page(&headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    push(&b, n.title);
    Ok(Redirect::to("/"))
}

async fn page(State(b): State<Shared>) -> Html<String> {
    let board = b.lock().unwrap();
    let items: String = board
        .todos
        .iter()
        .map(|t| format!("<li>{}{}</li>", escape(&t.title), if t.done { " (done)" } else { "" }))
        .collect();
    Html(format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">\
         <title>Asgard Tasks</title><link rel=stylesheet href=/pico.css>\
         <main class=container><h1>Asgard Tasks</h1><ul>{items}</ul>\
         <form method=post action=/form/todos><fieldset role=group><input name=title placeholder=\"A new to-do\" required><button>Add</button></fieldset></form>\
         <form method=post action=/mistletoe/loose><button class=danger>Loose the mistletoe</button></form>\
         <p>Mistletoe loosed {} time(s).</p></main>",
        board.loosed_by.len()
    ))
}

/// Pico CSS and this repository's rules on top of it, served from the binary so the page works offline.
const CSS: &str = concat!(include_str!("../../../assets/pico/pico.min.css"), include_str!("../../../assets/pico/asgard.css"));

async fn css() -> impl axum::response::IntoResponse {
    ([(axum::http::header::CONTENT_TYPE, "text/css")], CSS)
}

fn push(b: &Shared, title: String) -> Todo {
    let mut board = b.lock().unwrap();
    let todo = Todo { id: board.todos.len() as u32 + 1, title, done: false };
    board.todos.push(todo.clone());
    todo
}

// Records the caller's self-reported name. It proves the action happened, not who did it.
fn record_loose(b: &Shared, headers: &HeaderMap) -> serde_json::Value {
    let who = headers
        .get("x-asgard-caller")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown")
        .to_string();
    let mut board = b.lock().unwrap();
    board.loosed_by.push(who.clone());
    serde_json::json!({ "loosed": true, "by": who, "count": board.loosed_by.len() })
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
