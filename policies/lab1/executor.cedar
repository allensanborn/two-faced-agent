// The executor's sandbox (Chapter 5). The executor is the only program that may
// throw the mistletoe, so its policy is a list of everything it does, and
// nothing else: read the people's three records, write its own ledger, throw.
// The throw names its request in the path, so the sandbox log says which
// approval each throw was for.
@id("read-system")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"ReadFile",
    resource
)
when {
    resource in Sandbox::FilesystemPath::"/usr" || resource in Sandbox::FilesystemPath::"/lib"
    || resource in Sandbox::FilesystemPath::"/etc" || resource in Sandbox::FilesystemPath::"/proc"
    || resource in Sandbox::FilesystemPath::"/bin"
};

@id("write-scratch")
permit (
    principal is Sandbox::Process,
    action in [Sandbox::Action::"ReadFile", Sandbox::Action::"WriteFile"],
    resource
)
when {
    resource in Sandbox::FilesystemPath::"/sandbox" || resource in Sandbox::FilesystemPath::"/tmp"
    || resource in Sandbox::FilesystemPath::"/dev"
};

// Only the executor's binary may talk to the board, and only on the lab's network.
@id("executor-connect")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"NetworkConnect",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when {
    context.binary_path == "/usr/local/bin/asgard-executor"
    && context has destination_ip
    && context.destination_ip.isInRange(ip("172.30.0.0/24"))
};

@id("executor-reads")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "GET" && ["/people/inbox", "/people/decisions", "/people/ledger"].contains(context.path) };

@id("executor-ledger")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "POST" && context.path == "/people/ledger" };

@id("executor-throw")
permit (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.method == "POST" && context.path like "/mistletoe/throw/*" };
