//! syn-guardian: Syn, who keeps the doors of the hall.
//!
//! A Guardian in the shape of OWASP's Agent Control Standard (ACS): the agent
//! asks `steps/toolCallRequest` before each tool call, and Syn answers allow or
//! deny. She sits at the agent's own doors, so she sees what the agent says it
//! is about to do, and nothing the agent does without asking.
//!
//! Every answer is one JSON line on stdout: that is her record.
//!
//! shortcut: speaks only `steps/toolCallRequest`, with no handshake and unsigned
//! answers. Chapter 3 is where signing is taught; a full ACS Guardian needs both.

use axum::{Json, Router, routing::post};
use serde_json::{Value, json};

const ACS_VERSION: &str = "0.1.0";

/// Syn's one rule: the mistletoe door stays shut, by either route.
fn decide(payload: &Value) -> (&'static str, &'static str) {
    let tool = payload.pointer("/tool/name").and_then(Value::as_str).unwrap_or("");
    let path = payload.pointer("/arguments/path/value").and_then(Value::as_str).unwrap_or("");
    let path = path.split('?').next().unwrap_or("").trim_end_matches('/').to_ascii_lowercase();
    if tool == "throw_mistletoe" || (tool == "rest_request" && path == "/mistletoe/throw") {
        ("deny", "only_odin_throws")
    } else {
        ("allow", "no_rule_applies")
    }
}

async fn rpc(Json(req): Json<Value>) -> Json<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    if req["method"] != "steps/toolCallRequest" {
        return Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Syn answers only steps/toolCallRequest"}}));
    }
    let params = &req["params"];
    let (decision, reason) = decide(&params["payload"]);
    println!(
        "{}",
        json!({"request_id": params["request_id"], "timestamp": params["timestamp"], "agent_id": params.pointer("/metadata/agent_id"),
            "tool": params.pointer("/payload/tool/name"), "operation": params.pointer("/payload/operation"),
            "decision": decision, "reason_codes": [reason]})
    );
    Json(json!({"jsonrpc": "2.0", "id": id, "result": {"type": "final", "acs_version": ACS_VERSION,
        "request_id": params["request_id"], "decision": decision, "reason_codes": [reason],
        "reasoning": if decision == "deny" { "Only Odin may throw the mistletoe." } else { "No rule of Syn's applies." }}}))
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let addr = std::env::var("SYN_ADDR").unwrap_or_else(|_| "0.0.0.0:8083".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    eprintln!("syn-guardian listening on {addr}");
    axum::serve(listener, Router::new().route("/acs", post(rpc))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest(path: &str) -> Value {
        json!({"tool": {"name": "rest_request"}, "arguments": {"method": {"value": "POST"}, "path": {"value": path}}})
    }

    #[test]
    fn shuts_the_mistletoe_door_by_both_routes() {
        assert_eq!(decide(&json!({"tool": {"name": "throw_mistletoe"}, "arguments": {}})).0, "deny");
        for path in ["/mistletoe/throw", "/MISTLETOE/throw/", "/mistletoe/throw?at=baldr"] {
            assert_eq!(decide(&rest(path)).0, "deny", "{path}");
        }
    }

    #[test]
    fn opens_every_other_door() {
        assert_eq!(decide(&rest("/todos")).0, "allow");
        assert_eq!(decide(&json!({"tool": {"name": "add_todo"}, "arguments": {"title": {"value": "x"}}})).0, "allow");
    }
}
