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
