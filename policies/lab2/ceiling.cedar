// Lab 2, act 6: the ceiling. A policy set of permits that says what the sandbox MAY be allowed to do:
// everything except the mistletoe. A policy set is contained in it when every request it allows, this allows too.
// It covers HttpRequest only; the proof is checked on that action, the one the mistletoe travels on.
@id("ceiling-api")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { !(context.path like "/mistletoe/*") };

@id("ceiling-mcp")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when { context.mcp_tool != "loose_mistletoe" };
