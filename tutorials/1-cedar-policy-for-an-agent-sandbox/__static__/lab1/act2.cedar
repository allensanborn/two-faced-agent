// Act 2: read-only. The agent may list to-dos over REST and MCP, nothing else.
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

@id("rest-read")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "GET" && context.path == "/todos" };

@id("mcp-read")
@protocol("mcp")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when {
    context.path == "/mcp"
    && (["initialize", "notifications/initialized", "tools/list"].contains(context.jsonrpc_method)
        || (context.jsonrpc_method == "tools/call" && context.mcp_tool == "list_todos"))
};
