@id("no-get-and-post")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "GET" && context.method == "POST" };
