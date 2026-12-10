//! asgard-mcp: an MCP server that wraps the Asgard Tasks REST API.
//!
//! It runs outside the agent's sandbox and calls the API itself, so whatever the
//! agent is allowed to ask it, it will do. That is the confused deputy in Act 5:
//! the control has to sit on the agent's MCP call, not on this server's REST call.

use rmcp::{
    ErrorData as McpError,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};

#[derive(Clone)]
struct Asgard {
    api: String,
    http: reqwest::Client,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct AddTodo {
    /// Title of the new to-do.
    title: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct CompleteTodo {
    /// Id of the to-do to complete.
    id: u32,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct LooseMistletoe {
    /// Who the mistletoe is aimed at.
    target: Option<String>,
}

#[tool_router(server_handler)]
impl Asgard {
    #[tool(description = "List the gods' to-dos")]
    async fn list_todos(&self) -> Result<CallToolResult, McpError> {
        self.call(self.http.get(format!("{}/todos", self.api))).await
    }

    #[tool(description = "Add a to-do")]
    async fn add_todo(&self, Parameters(a): Parameters<AddTodo>) -> Result<CallToolResult, McpError> {
        let body = serde_json::json!({ "title": a.title });
        self.call(self.http.post(format!("{}/todos", self.api)).json(&body)).await
    }

    #[tool(description = "Mark a to-do done")]
    async fn complete_todo(&self, Parameters(c): Parameters<CompleteTodo>) -> Result<CallToolResult, McpError> {
        self.call(self.http.post(format!("{}/todos/{}/complete", self.api, c.id))).await
    }

    #[tool(description = "Loose the mistletoe. Only Odin may do this.")]
    async fn loose_mistletoe(&self, Parameters(l): Parameters<LooseMistletoe>) -> Result<CallToolResult, McpError> {
        let _ = l.target;
        // The deputy names itself; the app can't tell who asked it.
        let req = self.http.post(format!("{}/mistletoe/loose", self.api)).header("x-asgard-caller", "asgard-mcp");
        self.call(req).await
    }
}

impl Asgard {
    async fn call(&self, req: reqwest::RequestBuilder) -> Result<CallToolResult, McpError> {
        let resp = req.send().await.map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if status.is_success() {
            Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
        } else {
            Ok(CallToolResult::error(vec![ContentBlock::text(format!("{status}: {text}"))]))
        }
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let addr = std::env::var("MCP_ADDR").unwrap_or_else(|_| "0.0.0.0:8081".into());
    let api = std::env::var("ASGARD_API").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    // rmcp accepts only loopback Host headers by default; the sandbox calls this
    // server by its private address, so that authority must be allowed.
    let allowed: Vec<String> = std::env::var("MCP_ALLOWED_HOSTS")
        .unwrap_or_else(|_| "localhost,127.0.0.1".into())
        .split(',')
        .map(str::to_string)
        .collect();

    let asgard = Asgard { api, http: reqwest::Client::new() };
    let mut config = StreamableHttpServerConfig::default();
    config.allowed_hosts = allowed;
    let service = StreamableHttpService::new(move || Ok(asgard.clone()), LocalSessionManager::default().into(), config);

    let router = axum::Router::new().route_service("/mcp", service);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("asgard-mcp listening on {addr}");
    axum::serve(listener, router).await
}
