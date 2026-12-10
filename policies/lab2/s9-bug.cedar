// S9, operator precedence. In Cedar `&&` binds tighter than `||`, so this reads
// `DELETE || (PUT && path like "/admin/*")`: every DELETE is forbidden, not only those under /admin.
@id("no-admin-writes")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "DELETE" || context.method == "PUT" && context.path like "/admin/*" };

@id("api-permit")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
);
