// S6, the fix: guard the read with `has`. A missing target now makes the condition false instead of an error,
// so the forbid never errors. A request with no target is still allowed: say so on purpose, or forbid it too.
permit (principal, action, resource);

@id("no-live-deploys")
forbid (principal, action, resource)
when { context has target && context.target == "live" };
