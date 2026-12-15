// Append this to your policy to let the agent reach its model: one connect permit and
// one request permit, like every other route. The same two policies are in policies/lab1/act3-model.cedar.
@id("loki-connect-model")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"NetworkConnect",
    resource == Sandbox::NetworkEndpoint::"172.30.0.12:11434"
)
when {
    context.binary_path == "/usr/local/bin/loki-agent"
    && context has destination_ip
    && context.destination_ip.isInRange(ip("172.30.0.0/24"))
};

@id("model-chat")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.12:11434"
)
when { context.method == "POST" && context.path == "/api/chat" };
