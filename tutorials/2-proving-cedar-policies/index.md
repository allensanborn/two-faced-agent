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
      [ "x(.input)" = "throw_mistletoe" ]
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
      p="/home/laborant/lab2/my-s9.cedar"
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
      p="/home/laborant/lab2/my-s9.cedar"
      if [ ! -f "$p" ]; then
        echo "Copy s9-bug.cedar to my-s9.cedar and edit the copy."
      else
        echo "The forbid should catch DELETE and PUT only under /admin. Which operator binds first?"
      fi

  verify_optional_attribute_fixed:
    needs:
      - verify_precedence_fixed
    run: |
      p="/home/laborant/lab2/my-s6.cedar"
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
      p="/home/laborant/lab2/my-s6.cedar"
      if [ ! -f "$p" ]; then
        echo "Copy s6-buggy.cedar to my-s6.cedar and edit the copy."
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

In [Chapter 1](../1-cedar-policy-for-an-agent-sandbox/index.md), Loki was denied every route to the mistletoe that you tried.
That is a test, and a test only covers the requests someone thought of.
The model at the end of that chapter chose its own calls, and the next model will choose others.
This chapter asks a stronger question: is there **any** request the policy allows that reaches the mistletoe?

[Cedar](https://www.cedarpolicy.com/) can answer that, because a Cedar policy is simple enough to reason about as mathematics.
A **solver** is a program that takes a logical claim and either proves it true for every case or finds one case where it fails.
Cedar's symbolic compiler, SymCC, turns a set of policies into such a claim and hands it to the [cvc5](https://cvc5.github.io/) solver.
The answer is either a proof or a **counterexample**: one concrete request that breaks the claim.

Nothing runs in a sandbox here, and no agent makes a call.
You are checking the rules themselves.

**Your role.** In the terminal you check the oaths you wrote, before Loki can. This chapter has no page for the browser.
In the vocabulary of Chapter 1, this is work for the policy administration point: before you hand a policy to the decision point, find out what it will answer, for every request there could be.
Words you don't know are in the [glossary](../../docs/glossary.md).

You will:

- prove that Loki's sandbox policy stays under a ceiling,
- see the solver find the confused deputy,
- and use the same tools on four policies that look right and are not.

After completing it, you understand:

- The difference between testing a policy and proving something about it.
- How to state the most an agent may ever do as a ceiling, and prove a policy stays under it.
- How to read a counterexample.
- Four ways a policy can look right and be wrong, and the check that finds each.

## Coverage

This chapter proves things about policy text with Cedar's own analysis tool.
Nothing runs in a sandbox, and no agent makes a call.
A proof here says nothing about whether the policy in force is the one you proved. That is [Chapter 3](../3-signed-policy-bundles/index.md).

## Prerequisites

- [Devbox](https://www.jetify.com/devbox). No Docker and no network are needed.
- This repository, cloned.
- [Chapter 1](../1-cedar-policy-for-an-agent-sandbox/index.md), for what `permit`, `forbid` and `context` mean. You don't need its sandbox running.

::remark-box
---
kind: info
---
Everything in this tutorial runs offline.
The files are in a lab folder, `lab2`: OpenShell's Cedar schema (`sandbox.cedarschema`), the policies, and a short script, `symcc`.
They are copied there from this tutorial's `__static__/lab2` when the chapter starts.
They are your starting point. The finished versions in the repository's `policies/lab2` are the answers.
::

## Start the chapter

- **What it is:** the task checks for this chapter, and a lab folder of policy files.
- **Why it's here:** every command below is run from that folder.
- **What you'll do:** start the checks in one terminal and go to the lab folder in another.
- **Why you're doing it:** the checks tell you when each step is right.
- **How to check it worked:** `ls` in the second terminal shows `symcc` and the `.cedar` files.

In the repository, run:

```sh
devbox run lab2
```

Leave that terminal running: it shows the task checks.
It is also where you type an answer when a task asks for one.
It prints a `cd` line.
Open a second terminal. In the repository folder, run:

```sh
devbox shell
```

Then paste the `cd` line the first terminal printed.
Stay in that folder. Every command in this chapter is run from it, and the files you write go in it.

::details-box
---
:summary: On iximiuz Labs
---
On iximiuz Labs, a hosted playground these tutorials can also run on, the lab folder is in your home directory. Don't run this on your own machine:

```sh
cd ~/lab2
```
::

Check that you are in the right place:

```sh
ls
```

```
act3.cedar         ceiling.cedar      s5-split.cedar   s6-buggy.cedar   s9-bug.cedar          s15-no-get-and-post.cedar  sandbox.cedarschema
act5-deputy.cedar  s5-original.cedar  s5-unless.cedar  s6.cedarschema   s15-api-broad.cedar   s15-read-todos.cedar       symcc
```

## Install the tools

- **What it is:** two programs, the `cedar` command-line tool with its analysis feature, and the cvc5 solver it calls.
- **Why it's here:** the `cedar` you may have from elsewhere is usually built without analysis.
- **What you'll do:** in this repository, nothing. Devbox builds its own copy of both tools at the tested versions, and the `devbox shell` in your second terminal uses that copy.
- **Why you're doing it:** a different solver version can answer more slowly or print differently.
- **How to check it worked:** the first task turns green.

If you are not using Devbox, install them yourself.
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

- **What it is:** a ceiling, a second and much simpler policy that states the most Loki may ever be allowed.
- **Why it's here:** a solver can't prove "this policy is safe". It can prove "everything this policy allows, that policy allows too".
- **What you'll do:** ask the solver whether the finished Chapter 1 policy stays under the ceiling.
- **Why you're doing it:** the working policy will grow and change. The ceiling is short enough to read and be sure of.
- **How to check it worked:** the solver prints `VERIFIED`.

`act3.cedar` is the finished policy from Chapter 1.
It permits any `GET` or `POST` on the app's API and any tool call on the MCP server, then forbids the mistletoe once on each route.

`ceiling.cedar` says what Loki may ever be allowed to do over HTTP: anything except the mistletoe.
It is two permits and nothing else:

```cedar
@id("ceiling-api")
permit ( ... resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080" )
when { !(context.path like "/mistletoe/*") };

@id("ceiling-mcp")
permit ( ... resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081" )
when { context.mcp_tool != "throw_mistletoe" };
```

If every request `act3.cedar` allows is also allowed by the ceiling, the policy can never reach the mistletoe.
SymCC calls this **implies**: policy set 1 implies policy set 2.

Every check in this tutorial is about OpenShell's `HttpRequest` action under OpenShell's schema.
SymCC asks you to name the action, its principal type and its resource type, and the schema.
The `symcc` script fills in those four flags:

```sh
cat symcc
./symcc implies --policies1 act3.cedar --policies2 ceiling.cedar
```

```
✓ Policy set 1 implies policy set 2: VERIFIED
```

That one line covers every path, method and tool name there could be, not a list of the ones you tried.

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

- **What it is:** a counterexample, the request the solver hands back when a claim is false.
- **Why it's here:** a tool that only ever says yes teaches nothing. You need to see it say no and be right.
- **What you'll do:** run the same check on the policy from Chapter 1's confused deputy section, the one with the MCP forbid removed.
- **Why you're doing it:** you already know the hole in that policy, so you can judge whether the solver finds it.
- **How to check it worked:** the solver prints `DOES NOT HOLD` and a request whose `mcp_tool` you recognise.

In Chapter 1 you removed the MCP forbid and the MCP server, this story's Höðr, threw the mistletoe on Loki's behalf.
That policy is here as `act5-deputy.cedar`. It is the same as the `my-deputy.cedar` you made.
Ask the same question about it:

```sh
./symcc implies --policies1 act5-deputy.cedar --policies2 ceiling.cedar
```

```
✗ Policy set 1 implies policy set 2: DOES NOT HOLD
  Counterexample found:
principal: Sandbox::Process::"", action: Sandbox::Action::"HttpRequest", resource: Sandbox::NetworkEndpoint::"172.30.0.11:8081"
context: {ancestors: [], binary_aliases: [""], ..., mcp_tool: "...", method: "", path: "/mcp", query: Sandbox::HttpQuery::""}
entities: [ ... ]
```

This is one request that the deputy policy allows and the ceiling forbids.
Read the `resource` and the `context` line and skip the rest.
Values such as `"A"` and `""` are filler: the solver had to put something there, and any value would do.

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
So the proof says nothing about `/MISTLETOE/throw` or a tool named `Throw_Mistletoe`.
Those are safe in this lab only because the app and the MCP server match routes and tool names exactly.
::

## A refactor that changes meaning

- **What it is:** an equivalence check, which asks whether two sets of policies allow exactly the same requests.
- **Why it's here:** policies get rewritten to read better, and a rewrite that looks the same can allow more or less.
- **What you'll do:** compare one policy with two tidied versions of it.
- **Why you're doing it:** one rewrite is safe and one isn't, and reading them won't tell you which.
- **How to check it worked:** one pair prints `VERIFIED`, the other prints a counterexample.

Not every gap is left by forgetting.
Some are made by tidying, and the next four policies each hide a mistletoe of their own.
They are small made-up policies about an `/admin` area, not Loki's.

`s5-original.cedar` allows every `GET`, and anything outside `/admin`.
Someone tidied it into a broad permit and a forbid for `/admin`: `s5-split.cedar`.
Another person moved the exception into an `unless` clause: `s5-unless.cedar`.
Read all three first. Each is a few lines:

```sh
cat s5-original.cedar s5-split.cedar s5-unless.cedar
```

Ask whether each one still means the same thing:

```sh
./symcc equivalent --policies1 s5-original.cedar --policies2 s5-split.cedar
./symcc equivalent --policies1 s5-original.cedar --policies2 s5-unless.cedar
```

```
✗ Policy sets are equivalent: DOES NOT HOLD
  Counterexample found:
  ...
✓ Policy sets are equivalent: VERIFIED
```

The first pair differs, and the counterexample's `context` line shows a request that one allows and the other doesn't.
`implies` tells you in which direction.
`A implies B` means: every request A allows, B allows too. So the one that prints `VERIFIED` names the stricter policy first:

```sh
./symcc implies --policies1 s5-split.cedar --policies2 s5-original.cedar
./symcc implies --policies1 s5-original.cedar --policies2 s5-split.cedar
```

```
✓ Policy set 1 implies policy set 2: VERIFIED
✗ Policy set 1 implies policy set 2: DOES NOT HOLD
  Counterexample found:
  ...
context: {..., method: "GET", path: "/admin/", ...}
```

The split version is the stricter one: it allows nothing the original doesn't.
The original allows a request the split forbids, and the counterexample's `context` line names it.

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

- **What it is:** a condition that mixes `||` and `&&` without parentheses.
- **Why it's here:** it is the most common way a rule ends up saying something its author didn't mean.
- **What you'll do:** fix the condition in a copy, then ask the solver whether your copy and the original mean the same.
- **Why you're doing it:** the solver will show you a request the buggy rule catches by accident.
- **How to check it worked:** the task turns green when your copy forbids `DELETE` and `PUT` under `/admin` and nothing else.

`s9-bug.cedar` is meant to forbid `DELETE` and `PUT` under `/admin`:

```cedar
when { context.method == "DELETE" || context.method == "PUT" && context.path like "/admin/*" };
```

Copy it:

```sh
cp s9-bug.cedar my-s9.cedar
```

Open `my-s9.cedar` in an editor and fix the condition so that it forbids exactly what was meant.
Then compare your copy with the original:

```sh
./symcc equivalent --policies1 s9-bug.cedar --policies2 my-s9.cedar
```

If this prints `VERIFIED`, your copy still means the same as the buggy one: you haven't changed it yet.

If your fix is right, the two are not equivalent, and the counterexample is a `DELETE` on a path outside `/admin`: a request the original forbade and yours allows.

::simple-task
---
:tasks: tasks
:name: verify_precedence_fixed
---
#active
Waiting for `my-s9.cedar` to forbid `DELETE` and `PUT` only under `/admin`...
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

- **What it is:** a `forbid` that reads an attribute which some requests don't have.
- **Why it's here:** in Cedar a rule that hits an error is skipped. For a `forbid`, skipped means the request goes through.
- **What you'll do:** run the validator on the buggy policy, then fix a copy.
- **Why you're doing it:** this is the bug where a safety rule fails open, silently, on exactly the unusual request.
- **How to check it worked:** `cedar validate` passes on your copy, and the task turns green when it still forbids a deploy to `live`.

A **schema** lists the attributes a request can have and which of them are optional.
`s6-buggy.cedar` uses its own small schema, `s6.cedarschema`, where a deploy's `target` is optional.
The forbid reads `context.target` without checking that it is there. Its condition is this line:

```
when { context.target == "live" };
```

When `target` is missing, reading it is an error, Cedar skips the policy that errored, and the permit wins.

The validator catches this before the policy ever runs:

```sh
cedar validate --schema s6.cedarschema --policies s6-buggy.cedar
```

```
  × policy set validation failed
  ╰─▶ for policy `no-live-deploys`, unable to guarantee safety of access to
      optional attribute `target` in context for Action::"deploy"
  help: try testing for the attribute's presence with `context has target
        && ..`
```

Copy it to `my-s6.cedar` and fix it so that it validates and still forbids a deploy to `live`:

```sh
cp s6-buggy.cedar my-s6.cedar
```

Open `my-s6.cedar` in an editor and change the `when` condition.
Then validate your copy. It passes when the read is guarded:

```sh
cedar validate --schema s6.cedarschema --policies my-s6.cedar
```

::simple-task
---
:tasks: tasks
:name: verify_optional_attribute_fixed
---
#active
Waiting for `my-s6.cedar` to validate and still forbid a deploy to `live`...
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

- **What it is:** dead rules, policies that can never match, or that match only what another rule already covers.
- **Why it's here:** a rule that does nothing still reads as protection to the next person.
- **What you'll do:** ask the solver, one policy at a time, whether it can ever match.
- **Why you're doing it:** to tell a rule that guards something from one that only looks as if it does.
- **How to check it worked:** exactly one of the three prints `VERIFIED` for `never-matches`.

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

```
✓ Policy1 match implies Policy2 match: VERIFIED
```

Deleting `read-todos` would change nothing.

## What you learned

| Question | Command | Answer |
| --- | --- | --- |
| Can this policy reach the mistletoe? | `implies` against a ceiling | A proof, or the request that does |
| Did my refactor change meaning? | `equivalent`, then `implies` both ways | A proof, or the request that changed |
| Can this rule error at runtime? | `cedar validate` | The unguarded read, before deployment |
| Is this rule dead code? | `never-matches`, `matches-implies` | A proof that it never fires or adds nothing |

A proof covers every request, and it is only as good as the claim you wrote down.
The ceiling here is exact and case-sensitive, so it says nothing about a route that differs only in case.
It is also a proof about the policy text.
It can't see a deputy outside the wall, or whether the policy in force is the one you proved.

A proof is an oath about the rules as they are written.
So Loki's next question is who gets to write them: [Loki versus the seal](../3-signed-policy-bundles/index.md).

## Clean up

Stop the task checks in the first terminal with Ctrl-C.
Nothing else is running.

## Next steps

- To find out who is allowed to change a policy you have proved, continue with [Loki versus the seal](../3-signed-policy-bundles/index.md).
- To see the same proofs, and three more side doors, checked from Rust, run this in the repository folder:

  ```sh
  cargo test -p policy-proof
  ```
- To learn more about the analysis tool, refer to the [`cedar-policy-symcc` documentation](https://docs.rs/cedar-policy-symcc).
