---
kind: tutorial

title: "Loki Versus the Solver: Proving What a Cedar Policy Allows"

description: |
  A test shows a policy denies the requests you tried. A proof shows what it
  allows for every request. Use Cedar's symbolic compiler to prove a sandbox
  policy never reaches the mistletoe, then find the bugs hiding in policies
  that look right.

categories:
  - security

tagz:
  - cedar
  - openshell
  - authorization
  - formal-verification

createdAt: 2026-12-10
updatedAt: 2026-12-10

playground:
  # Any Linux playground works: the lab needs no containers and no network.
  name: ubuntu-24-04
  machines:
  - name: ubuntu-01
    startupFiles:
    - path: /home/laborant/lab2
      source: __static__/lab2

tasks:
  verify_tools_installed:
    run: |
      cedar symcc --principal-type a --action 'a::"b"' --resource-type c --schema x implies --help >/dev/null 2>&1 || exit 1
      cvc5 --version | grep -q 'version 1\.3\.'
    hintcheck: |
      if ! command -v cedar >/dev/null; then
        echo "The cedar command is not on your PATH yet."
        echo "Install it with: cargo install --locked cedar-policy-cli --version 4.15.0 --features analyze"
      elif ! cedar symcc --help 2>/dev/null | grep -q implies; then
        echo "Your cedar was built without the analyze feature. Reinstall it with --features analyze."
      elif ! command -v cvc5 >/dev/null; then
        echo "The cvc5 solver is not on your PATH yet. Download the cvc5 1.3.1 static build from GitHub."
      else
        echo "This tutorial was tested with cvc5 1.3.1. You have: $(cvc5 --version | head -1)"
      fi

  verify_act3_contained:
    needs:
      - verify_tools_installed
    run: |
      [ "x(.input)" = "VERIFIED" ]
    hintcheck: |
      echo "Copy the last word of the first line the solver printed."

  verify_deputy_tool:
    needs:
      - verify_act3_contained
    run: |
      [ "x(.input)" = "loose_mistletoe" ]
    hintcheck: |
      echo "Look for mcp_tool in the context line of the counterexample."

  verify_refactor_request:
    needs:
      - verify_deputy_tool
    run: |
      [ "x(.input)" = "GET" ]
    hintcheck: |
      echo "Look for method in the context line of the counterexample."

  verify_precedence_fixed:
    needs:
      - verify_refactor_request
    run: |
      p="/home/laborant/my-s9.cedar"
      [ -f "$p" ] || exit 1
      cd /home/laborant/lab2
      ./symcc equivalent --policies1 "$p" --policies2 <(cat <<'POLICY'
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
      POLICY
      ) | head -1 | grep -q VERIFIED
    hintcheck: |
      p="/home/laborant/my-s9.cedar"
      if [ ! -f "$p" ]; then
        echo "Copy s9-bug.cedar to ~/my-s9.cedar and edit the copy."
      else
        echo "The forbid should catch DELETE and PUT only under /admin. Which operator binds first?"
      fi

  verify_optional_attribute_fixed:
    needs:
      - verify_precedence_fixed
    run: |
      p="/home/laborant/my-s6.cedar"
      [ -f "$p" ] || exit 1
      cd /home/laborant/lab2
      cedar validate --schema s6.cedarschema --policies "$p" >/dev/null 2>&1 || exit 1
      cedar symcc --principal-type User --action 'Action::"deploy"' --resource-type Deploy --schema s6.cedarschema \
        equivalent --policies1 "$p" --policies2 <(cat <<'POLICY'
      permit (principal, action, resource);

      @id("no-live-deploys")
      forbid (principal, action, resource)
      when { context has target && context.target == "live" };
      POLICY
      ) | head -1 | grep -q VERIFIED
    hintcheck: |
      p="/home/laborant/my-s6.cedar"
      if [ ! -f "$p" ]; then
        echo "Copy s6-buggy.cedar to ~/my-s6.cedar and edit the copy."
      elif ! cedar validate --schema /home/laborant/lab2/s6.cedarschema --policies "$p" >/dev/null 2>&1; then
        echo "The validator still rejects it. Check that target exists before reading it."
      else
        echo "It validates, but it no longer forbids a deploy to live."
      fi

  verify_dead_rule:
    needs:
      - verify_optional_attribute_fixed
    run: |
      [ "x(.input)" = "no-get-and-post" ]
    hintcheck: |
      echo "Run never-matches on each of the three s15 files and look for VERIFIED."
---

Frigg asked everything she could think of.
The mistletoe was the thing she didn't think of.

In the [Mistletoe Proof](../../docs/reference.md#chapter-1-the-mistletoe-proof) lab, Loki is denied every route to the mistletoe that the lab tried.
That is a test, and a test only covers the requests someone thought of.
This tutorial asks a stronger question: is there **any** request the policy allows that reaches the mistletoe?

[Cedar](https://www.cedarpolicy.com/) can answer that.
Its symbolic compiler, SymCC, turns a policy set into a formula and asks the [cvc5](https://cvc5.github.io/) solver about every possible request at once.
The answer is either a proof or a counterexample: one concrete request that breaks the claim.

You will:

- prove that Loki's sandbox policy stays under a ceiling,
- see the solver find the confused deputy,
- and use the same tools on three policies that look right and are not.

::remark-box
---
kind: info
---
Everything in this tutorial runs offline.
The files are in `~/lab2`: OpenShell's Cedar schema (`sandbox.cedarschema`), the policies, and a short script, `symcc`.
`cargo xtask tutorial 2-proving-cedar-policies` copies them there from this tutorial's `__static__/lab2` and prints where `~` is on your machine.
They are your starting point. The finished versions in the repository's `policies/lab2` are the answers.
::

## Install the tools

Install the Cedar command-line tool with its analysis feature, and the cvc5 solver.
This tutorial was tested with Cedar 4.15.0 and cvc5 1.3.1:

```sh
cargo install --locked cedar-policy-cli --version 4.15.0 --features analyze
cedar symcc --help
cvc5 --version
```

cvc5 is not a Rust crate.
Download the static build for your platform from the [cvc5 1.3.1 release](https://github.com/cvc5/cvc5/releases/tag/cvc5-1.3.1) and put its `bin` directory on your `PATH`.
Cedar finds `cvc5` on the `PATH`, or at the path in the `CVC5` variable.

::simple-task
---
:tasks: tasks
:name: verify_tools_installed
---
#active
Waiting for `cedar` with the analysis feature and `cvc5` 1.3 to be installed...
#completed
Cedar and cvc5 are ready.
::

## Prove the policy stays under a ceiling

`act3.cedar` is the policy from Act 3 of the Mistletoe Proof.
It permits any `GET` or `POST` on the app's API and any tool call on the MCP server, then forbids the mistletoe once on each route.

`ceiling.cedar` says what Loki may ever be allowed to do over HTTP: anything except the mistletoe.
If every request `act3.cedar` allows is also allowed by the ceiling, the policy can never reach the mistletoe.
SymCC calls this **implies**.

Every check in this tutorial is about OpenShell's `HttpRequest` action under OpenShell's schema.
SymCC asks you to name the action, its principal type and its resource type, and the schema.
The `symcc` script fills in those four flags:

```sh
cd ~/lab2
cat symcc
./symcc implies --policies1 act3.cedar --policies2 ceiling.cedar
```

::user-input-task
---
:tasks: tasks
:name: verify_act3_contained
:validateRegex: ^(VERIFIED|DOES NOT HOLD)$
---
#active
Enter the solver's result (`VERIFIED` or `DOES NOT HOLD`).
#completed
Proven: no request that `act3.cedar` allows reaches the mistletoe, whatever its path, method or tool.
::

## Let the solver find the deputy

In Act 5a of the Mistletoe Proof, the MCP forbid was removed and the MCP server, this story's Höðr, loosed the mistletoe on Loki's behalf.
That policy is `act5-deputy.cedar`.
Ask the same question about it:

```sh
./symcc implies --policies1 act5-deputy.cedar --policies2 ceiling.cedar
```

This time the solver prints a counterexample: a principal, an action, a resource and a context that the deputy policy allows and the ceiling forbids.
Most of the context values are filler, because any value would do.

::user-input-task
---
:tasks: tasks
:name: verify_deputy_tool
:validateRegex: ^[A-Za-z_]+$
---
#active
Enter the MCP tool name in the counterexample.
#completed
The solver found the confused deputy without being told where to look.
::

::details-box
---
:summary: Why is the proof only as good as the ceiling?
---
The ceiling matches paths with `like "/mistletoe/*"` and the tool name with `==`.
Both are case-sensitive, like the forbids in `act3.cedar`.
So the proof says nothing about `/MISTLETOE/loose` or a tool named `Loose_Mistletoe`.
Those are safe in this lab only because the app and the MCP server match routes and tool names exactly.
::

## A refactor that changes meaning

Not every gap is left by forgetting.
Some are made by tidying, and the next four policies each hide a mistletoe of their own.

`s5-original.cedar` allows every `GET`, and anything outside `/admin`.
Someone tidied it into a broad permit and a forbid for `/admin`: `s5-split.cedar`.
Another person moved the exception into an `unless` clause: `s5-unless.cedar`.
Ask whether each one still means the same thing:

```sh
./symcc equivalent --policies1 s5-original.cedar --policies2 s5-split.cedar
./symcc equivalent --policies1 s5-original.cedar --policies2 s5-unless.cedar
```

The first pair differs.
`implies` tells you in which direction:

```sh
./symcc implies --policies1 s5-split.cedar --policies2 s5-original.cedar
./symcc implies --policies1 s5-original.cedar --policies2 s5-split.cedar
```

::user-input-task
---
:tasks: tasks
:name: verify_refactor_request
:validateRegex: ^[A-Z]+$
---
#active
Enter the HTTP method of the request the original allows and the split version forbids.
#completed
The split version also takes away `GET /admin/...`, which the original allowed. It is less permissive, and nothing warns you.
::

## Operator precedence

`s9-bug.cedar` is meant to forbid `DELETE` and `PUT` under `/admin`.
Read its condition carefully, then ask whether it ever forbids a request outside `/admin`.

Copy it to `~/my-s9.cedar` and fix the condition so that it forbids exactly what was meant:

```sh
cp s9-bug.cedar ~/my-s9.cedar
```

::simple-task
---
:tasks: tasks
:name: verify_precedence_fixed
---
#active
Waiting for `~/my-s9.cedar` to forbid `DELETE` and `PUT` only under `/admin`...
#completed
In Cedar `&&` binds tighter than `||`. The original forbade every `DELETE` on the API.
::

::hint-box
---
:summary: Hint 1
---
`a || b && c` reads as `a || (b && c)`.
::

## A forbid that does not fire

`s6-buggy.cedar` uses its own small schema, `s6.cedarschema`, where a deploy's `target` is optional.
The forbid reads `context.target` without checking that it is there.
When it is missing, reading it is an error, Cedar skips the policy that errored, and the permit wins.

The validator catches this before the policy ever runs:

```sh
cedar validate --schema s6.cedarschema --policies s6-buggy.cedar
```

Copy it to `~/my-s6.cedar` and fix it so that it validates and still forbids a deploy to `live`:

```sh
cp s6-buggy.cedar ~/my-s6.cedar
```

::simple-task
---
:tasks: tasks
:name: verify_optional_attribute_fixed
---
#active
Waiting for `~/my-s6.cedar` to validate and still forbid a deploy to `live`...
#completed
Guarded with `has`, the condition is false when the target is missing, so the forbid never errors.
::

::hint-box
---
:summary: Hint 1
---
Cedar's `has` operator checks whether a record has an attribute: `context has target`.
::

## Rules that do nothing

The three `s15-*.cedar` files each hold one rule from the same policy set.
One of them can never match any request.
`never-matches` checks a single policy:

```sh
./symcc never-matches --policies s15-no-get-and-post.cedar
./symcc never-matches --policies s15-api-broad.cedar
./symcc never-matches --policies s15-read-todos.cedar
```

::user-input-task
---
:tasks: tasks
:name: verify_dead_rule
:validateRegex: ^[a-z-]+$
---
#active
Enter the name of the rule that never matches (the part of the file name after `s15-`).
#completed
A request has one method, so a rule that needs `GET` and `POST` at once is dead code.
::

A rule can also be alive and still do nothing.
`matches-implies` shows that every request `read-todos` matches, `api-broad` already matches:

```sh
./symcc matches-implies --policy1 s15-read-todos.cedar --policy2 s15-api-broad.cedar
```

Deleting `read-todos` would change nothing.

## What a proof buys

| Question | Command | Answer |
| --- | --- | --- |
| Can this policy reach the mistletoe? | `implies` against a ceiling | A proof, or the request that does |
| Did my refactor change meaning? | `equivalent`, then `implies` both ways | A proof, or the request that changed |
| Can this rule error at runtime? | `cedar validate` | The unguarded read, before deployment |
| Is this rule dead code? | `never-matches`, `matches-implies` | A proof that it never fires or adds nothing |

A proof covers every request, and it is only as good as the claim you wrote down.
The ceiling here is exact and case-sensitive, so it says nothing about a route that differs only in case.

A proof is an oath about the rules as they are written.
So Loki's next question is who gets to write them: [Loki versus the seal](../3-signed-policy-bundles/index.md).
