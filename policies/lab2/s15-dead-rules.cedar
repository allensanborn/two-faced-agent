// S15, rules that look like they do something. `no-get-and-post` can never fire: a request has one method.
// `read-todos` is shadowed: everything it allows, `api-broad` already allows, so deleting it changes nothing.
@id("no-get-and-post")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "GET" && context.method == "POST" };

@id("api-broad")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { ["GET", "POST"].contains(context.method) };

@id("read-todos")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "GET" && context.path like "/todos/*" };
