permit (principal, action, resource);

@id("no-live-deploys")
forbid (principal, action, resource)
when { context.target == "live" };
