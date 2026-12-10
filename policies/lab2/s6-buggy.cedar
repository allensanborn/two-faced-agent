// S6, a forbid that silently doesn't fire. `target` may be missing from the context. Reading a missing attribute is an
// error, and Cedar skips a policy that errors, so with no target the forbid is skipped and the permit wins.
// The validator rejects this policy; the evaluator doesn't, and just allows the request.
permit (principal, action, resource);

@id("no-live-deploys")
forbid (principal, action, resource)
when { context.target == "live" };
