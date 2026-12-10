// S5, the original: GETs are always fine, and anything outside /admin is fine.
@id("api-original")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "GET" || !(context.path like "/admin/*") };
