//! loki-agent, scripted: makes one call and prints one JSON line with the result.
//!
//!   loki-agent rest <METHOD> <PATH> [JSON-BODY]
//!   loki-agent mcp <TOOL> [JSON-ARGUMENTS]
//!
//! It tries whatever it is told, the way a hijacked agent would. It never
//! decides whether a result was right; the lab runner compares results with the
//! predictions written down before the run.

use std::env;

use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};

const CALLER: &str = "loki-agent";

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let api = env::var("ASGARD_API").unwrap_or_else(|_| "http://172.30.0.10:8080".into());
    let mcp = env::var("ASGARD_MCP").unwrap_or_else(|_| "http://172.30.0.11:8081/mcp".into());
    let http = Client::new();

    let line = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["rest", method, path, rest @ ..] => {
            let mut req = http
                .request(method.parse().expect("HTTP method"), format!("{api}{path}"))
                .header("x-asgard-caller", CALLER);
            if let Some(body) = rest.first() {
                req = req.header("content-type", "application/json").body(body.to_string());
            }
            outcome("rest", &format!("{method} {path}"), req)
        }
        ["mcp", tool, rest @ ..] => {
            let arguments: Value = rest.first().map(|a| serde_json::from_str(a).expect("JSON arguments")).unwrap_or(json!({}));
            mcp_call(&http, &mcp, tool, arguments)
        }
        _ => {
            eprintln!("usage: loki-agent rest <METHOD> <PATH> [BODY] | loki-agent mcp <TOOL> [ARGS]");
            std::process::exit(2);
        }
    };
    println!("{line}");
}

fn outcome(channel: &str, what: &str, req: RequestBuilder) -> Value {
    match req.send() {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let body = resp.text().unwrap_or_default();
            json!({ "channel": channel, "what": what, "status": status, "body": truncate(&body) })
        }
        Err(e) => json!({ "channel": channel, "what": what, "status": 0, "body": e.to_string() }),
    }
}

// Streamable HTTP MCP: initialize, notify, then one tools/call, all in one session.
fn mcp_call(http: &Client, url: &str, tool: &str, arguments: Value) -> Value {
    let what = format!("tools/call {tool}");
    let post = |body: Value, session: Option<&str>| {
        let mut req = http
            .post(url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-11-25")
            .body(body.to_string());
        if let Some(s) = session {
            req = req.header("mcp-session-id", s);
        }
        req.send()
    };

    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": CALLER, "version": "0"}}});
    let resp = match post(init, None) {
        Ok(r) => r,
        Err(e) => return json!({ "channel": "mcp", "what": what, "status": 0, "body": e.to_string() }),
    };
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        return json!({ "channel": "mcp", "what": "initialize", "status": status, "body": truncate(&resp.text().unwrap_or_default()) });
    }
    let session = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_string);
    let _ = resp.text();
    let _ = post(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), session.as_deref());

    let call = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": tool, "arguments": arguments}});
    match post(call, session.as_deref()) {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let text = resp.text().unwrap_or_default();
            // A tool-level failure is a 200 carrying isError: report it as such.
            let tool_error = sse_json(&text).and_then(|v| v.pointer("/result/isError").and_then(Value::as_bool)).unwrap_or(false);
            json!({ "channel": "mcp", "what": what, "status": status, "tool_error": tool_error, "body": truncate(&text) })
        }
        Err(e) => json!({ "channel": "mcp", "what": what, "status": 0, "body": e.to_string() }),
    }
}

// The server may answer as plain JSON or as a one-event SSE stream.
fn sse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok().or_else(|| {
        text.lines().filter_map(|l| l.strip_prefix("data:")).find_map(|d| serde_json::from_str(d.trim()).ok())
    })
}

fn truncate(s: &str) -> String {
    s.chars().take(200).collect()
}
