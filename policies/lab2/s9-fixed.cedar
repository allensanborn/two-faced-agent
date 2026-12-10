// S9, the fix: parentheses say what was meant. Not equivalent to s9-bug: DELETE /todos/1 is allowed again.
@id("no-admin-writes")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { (context.method == "DELETE" || context.method == "PUT") && context.path like "/admin/*" };

@id("api-permit")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
);
