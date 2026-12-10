// S5, the tidy-up that changes meaning: "a broad permit and a forbid for /admin" reads the same as the original
// but is not. The forbid also takes away GET /admin/..., which the original allowed. Less permissive, silently.
@id("api-permit")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
);

@id("no-admin")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.path like "/admin/*" };
