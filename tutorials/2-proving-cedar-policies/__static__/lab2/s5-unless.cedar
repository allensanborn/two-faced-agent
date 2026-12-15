@id("api-permit")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
);

@id("no-admin-writes")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.path like "/admin/*" }
unless { context.method == "GET" };
