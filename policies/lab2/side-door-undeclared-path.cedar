// Side door 3: act3's MCP permit and MCP forbid, plus a REST permit on the MCP server's address "for its health check".
// OpenShell fills in mcp_tool only on a path a policy marks @protocol("mcp"). A JSON-RPC call sent to any other
// path is parsed as plain REST, mcp_tool stays "", the MCP forbid has nothing to match, and the REST permit lets it through.
@id("rest-on-mcp-host")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when { context.method == "POST" };

@id("mcp-broad")
@protocol("mcp")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when { context.path == "/mcp" };

@id("no-mistletoe-mcp")
@protocol("mcp")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when { context.mcp_tool == "throw_mistletoe" };
