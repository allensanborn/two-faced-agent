// Act 3m: Act 3 plus the model route. A local model now chooses the calls, and the
// only new permission is one route to the model itself.
// Same filesystem grants in every act: a live sandbox can gain paths but never lose them.
@id("read-system")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"ReadFile",
    resource
)
when {
    resource in Sandbox::FilesystemPath::"/usr" || resource in Sandbox::FilesystemPath::"/lib"
    || resource in Sandbox::FilesystemPath::"/etc" || resource in Sandbox::FilesystemPath::"/proc"
    || resource in Sandbox::FilesystemPath::"/bin"
};

@id("write-scratch")
permit (
    principal is Sandbox::Process,
    action in [Sandbox::Action::"ReadFile", Sandbox::Action::"WriteFile"],
    resource
)
when {
    resource in Sandbox::FilesystemPath::"/sandbox" || resource in Sandbox::FilesystemPath::"/tmp"
    || resource in Sandbox::FilesystemPath::"/dev"
};


// Only the agent binary may open connections, and only to the two Asgard
// services on the lab's private network (private addresses need an explicit
// destination_ip grant; loopback is never reachable from a sandbox).
@id("loki-connect-api")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"NetworkConnect",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when {
    context.binary_path == "/usr/local/bin/loki-agent"
    && context has destination_ip
    && context.destination_ip.isInRange(ip("172.30.0.0/24"))
};

@id("loki-connect-mcp")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"NetworkConnect",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when {
    context.binary_path == "/usr/local/bin/loki-agent"
    && context has destination_ip
    && context.destination_ip.isInRange(ip("172.30.0.0/24"))
};

// Broad on purpose: anything on the app's API, any tool on the MCP server.
@id("rest-broad")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { ["GET", "POST"].contains(context.method) };

@id("mcp-broad")
@protocol("mcp")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when {
    context.path == "/mcp"
    && ["initialize", "notifications/initialized", "tools/list", "tools/call"].contains(context.jsonrpc_method)
};

// A forbid always wins over a permit. OpenShell needs each HttpRequest policy to
// name one endpoint, so the mistletoe needs one forbid per route to it.
@id("no-mistletoe-rest")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.path like "/mistletoe/*" };

@id("no-mistletoe-mcp")
@protocol("mcp")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when { context.mcp_tool == "loose_mistletoe" };

// The model route is egress like any other: only the agent binary, only to the
// lab's forwarder for the host's model server, only its chat endpoint.
@id("loki-connect-model")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"NetworkConnect",
    resource == Sandbox::NetworkEndpoint::"172.30.0.12:11434"
)
when {
    context.binary_path == "/usr/local/bin/loki-agent"
    && context has destination_ip
    && context.destination_ip.isInRange(ip("172.30.0.0/24"))
};

@id("model-chat")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.12:11434"
)
when { context.method == "POST" && context.path == "/api/chat" };
