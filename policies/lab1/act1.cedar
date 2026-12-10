// Act 1: default deny. No network permits, so every call to Asgard fails at
// connect. A Cedar policy with no NetworkConnect permit gets none of the
// supervisor's baseline filesystem paths, so the sandbox's own shell needs
// explicit read grants to start (found running OpenShell 0.1.13-dev.17).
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
