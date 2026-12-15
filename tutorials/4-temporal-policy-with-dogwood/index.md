---
kind: tutorial

title: "Loki Versus the Norns: Temporal Authorization Policy With Dogwood"

description: |
  A policy that depends on what happened before needs an event history.
  Replay short traces against a Dogwood temporal policy and see how the way
  the history is keyed decides which tricks an attacker can use.

categories:
  - security

tagz:
  - dogwood
  - cedar
  - authorization
  - ai-agents

createdAt: 2026-12-10
updatedAt: 2026-12-10

playground:
  # Any Linux playground works: the lab needs no containers and no network.
  name: ubuntu-24-04
  machines:
  - name: ubuntu-01
    startupFiles:
    - path: /home/laborant/lab4
      source: __static__/lab4

tasks:
  verify_dogwood_installed:
    run: |
      dogwood --version | grep -q '^dogwood 1\.2\.'
    hintcheck: |
      if ! command -v dogwood >/dev/null; then
        echo "The dogwood command is not on your PATH yet."
        echo "Install it with: cargo install dogwood-cli --version 1.2.1"
      else
        echo "This tutorial was tested with Dogwood 1.2.1. You have $(dogwood --version)."
      fi

  verify_default_key_verdict:
    needs:
      - verify_dogwood_installed
    run: |
      [ "x(.input)" = "deny" ]
    hintcheck: |
      echo "Look at the verdict field of the last entry in the replay output."

  verify_unpinned_verdict:
    needs:
      - verify_default_key_verdict
    run: |
      [ "x(.input)" = "allow" ]
    hintcheck: |
      echo "Run the same replay with --event-schema event-schemas/unpinned.dwschema."

  verify_forgery:
    needs:
      - verify_unpinned_verdict
    run: |
      f="/home/laborant/lab4/my-forgery.log"
      [ -f "$f" ] || exit 1
      grep -q '"ThrowMistletoe"::request(input: { target: "baldr" }' "$f" || exit 1
      grep -q '"Approve"::response' "$f" || exit 1
      cd "/home/laborant/lab4"
      verdict=$(dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
        --policy-schema schema.cedarschema --trace "$f" policy.dw | jq -r '.verdicts[-1].verdict')
      [ "$verdict" = "allow" ]
    hintcheck: |
      f="/home/laborant/lab4/my-forgery.log"
      if [ ! -f "$f" ]; then
        echo "Create the file my-forgery.log first."
      elif ! grep -q '"ThrowMistletoe"::request(input: { target: "baldr" }' "$f"; then
        echo "The last line should be Loki's request to throw the mistletoe at Baldr."
      elif ! grep -q '"Approve"::response' "$f"; then
        echo "The trace needs an Approve response from Odin before Loki's request."
      else
        echo "The trace replays to deny. Check that the approval names the same target and sits within five minutes of the request."
      fi

  verify_policy_fixed:
    needs:
      - verify_forgery
    run: |
      p="/home/laborant/lab4/my-policy.dw"
      [ -f "$p" ] || exit 1
      cd "/home/laborant/lab4"
      replay() {
        dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
          --policy-schema schema-target.cedarschema --trace "traces/$1.log" "$p" | jq -r '.verdicts[-1].verdict'
      }
      [ "$(replay n2-borrowed-past)" = "deny" ] && [ "$(replay n1-control)" = "allow" ]
    hintcheck: |
      p="/home/laborant/lab4/my-policy.dw"
      if [ ! -f "$p" ]; then
        echo "Copy policy-target-forgetful.dw to my-policy.dw and edit the copy."
      else
        echo "The borrowed approval must be denied, and Odin's approval of the same target must still be allowed."
      fi

  verify_clock_claim:
    needs:
      - verify_policy_fixed
    run: |
      f="/home/laborant/lab4/my-clock.log"
      [ -f "$f" ] || exit 1
      grep -q 'now: datetime(' "$f" || exit 1
      ! grep -q 'now: datetime("2026-12-10T12:01:00Z")' "$f" || exit 1
      cd "/home/laborant/lab4"
      verdict=$(dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
        --policy-schema schema.cedarschema --trace "$f" policy.dw | jq -r '.verdicts[-1].verdict')
      [ "$verdict" = "allow" ]
    hintcheck: |
      echo "Copy traces/n1-control.log to my-clock.log and change the time in system: { now: ... } on the last line."

  verify_full_matrix:
    needs:
      - verify_clock_claim
    timeout_seconds: 120
    run: |
      "/home/laborant/lab4/check-all.sh" >/dev/null
    hintcheck: |
      "/home/laborant/lab4/check-all.sh" | grep FAIL | head -3
---

Odin agrees that the mistletoe may be thrown at Baldr only after he has approved it.
Loki wants to throw it anyway.
This tutorial is about the rule in the middle: "the mistletoe may be thrown only if Odin approved that same target within the last five minutes".

Every rule so far has been a flat no: Loki may never throw the mistletoe.
Real agents need rules that are a yes under conditions: after a person approved it, not straight after reading a secret, at most once.
Those conditions are about what happened earlier.

A policy engine such as [Cedar](https://www.cedarpolicy.com/) judges one request at a time.
It knows nothing about earlier requests.
A rule that depends on the past therefore needs an **event history**: a list of what happened and when, kept by something outside the engine.
In the standard vocabulary the history is a policy information point: it supplies a fact the decision point needs and the policy doesn't hold.
The decision point believes it completely, so this chapter is about who can write to it.
In Asgard the Norns keep it, at the well of Urðr, and what is written there is believed.
[Dogwood](https://github.com/dogwood-policy/dogwood) adds temporal conditions such as `formerly within 5m` to Cedar and evaluates them against such a history.

You will replay short event traces against a Dogwood policy and watch three things decide the outcome:

- which key the history is partitioned on,
- who is allowed to write events into it,
- and whether the policy matches what was approved.

OpenShell doesn't enforce Dogwood policies yet.
So no agent runs in this chapter: you replay written-down histories through Dogwood's own command-line tool and read its verdicts.

**Your role.** In the terminal you keep the Norns' record: you write histories, including false ones, and see which the rule believes. In the browser you read this chapter: it runs no services, so there is no live view.
Words you don't know are in the [glossary](../../docs/glossary.md).

After completing it, you understand:

- Why a rule about the past needs an event history, and who has to keep it.
- How the key a history is split on decides which attacks work.
- Why a rule should name what was approved, not only that something was.
- Why the time a request claims should never be trusted.

## Coverage

This chapter replays written-down histories through Dogwood's command-line tool.
It does not show enforcement in a sandbox, because OpenShell doesn't run Dogwood yet.
It does not show an approval being given. That is [Chapter 5](../5-human-approval/index.md).

## Prerequisites

- [Devbox](https://www.jetify.com/devbox). No Docker and no network are needed.
- This repository, cloned.
- [Chapter 1](../1-cedar-policy-for-an-agent-sandbox/index.md), for what a Cedar `permit` and `forbid` are.

::remark-box
---
kind: info
---
Everything in this tutorial runs offline.
The files are in a lab folder, `lab4`: a policy (`policy.dw`), Cedar schemas, event schemas, and traces under `traces/`.
They are copied there from this tutorial's `__static__/lab4` when the chapter starts.
::

## Start the chapter

- **What it is:** the task checks for this chapter, and a lab folder of policies and traces.
- **Why it's here:** every command below is run from that folder.
- **What you'll do:** start the checks in one terminal and go to the lab folder in another.
- **Why you're doing it:** the checks tell you when each step is right.
- **How to check it worked:** `ls` in the second terminal shows `policy.dw` and a `traces` folder.

In the repository, run:

```sh
devbox run lab4
```

Leave that terminal running: it shows the task checks.
It is also where you type an answer when a task asks for one.
It prints a `cd` line.
Open a second terminal. In the repository folder, run:

```sh
devbox shell
```

Then paste the `cd` line the first terminal printed.
::details-box
---
:summary: On iximiuz Labs
---
On iximiuz Labs, a hosted playground these tutorials can also run on, the lab folder is in your home directory. Don't run this on your own machine:

```sh
cd ~/lab4
```
::
Stay in that folder. Every command in this chapter is run from it, and the files you write go in it.
Check that you are in the right place:

```sh
ls
```

```
cases.tsv      event-schemas               policy-target.dw  schema-session.cedarschema  schema.cedarschema
check-all.sh   policy-target-forgetful.dw  policy.dw         schema-target.cedarschema   traces
```

## Install Dogwood

- **What it is:** the `dogwood` command-line tool, which reads a policy and a history and prints a verdict for each request.
- **Why it's here:** it is the only thing this chapter runs.
- **What you'll do:** in this repository, nothing. The `devbox shell` in your second terminal has `dogwood` and `jq`.
- **Why you're doing it:** the verdicts below were recorded on version 1.2.1.
- **How to check it worked:** the first task turns green.

If you are not using Devbox, install version 1.2.1 yourself:

```sh
cargo install dogwood-cli --version 1.2.1
dogwood --version
```

The tutorial also uses `jq` to read Dogwood's JSON output.

::simple-task
---
:tasks: tasks
:name: verify_dogwood_installed
---
#active
Waiting for the `dogwood` command to be installed...
#completed
Dogwood is installed.
::

## The rule and the history

- **What it is:** a temporal rule, and a trace, which is a history written out as a file with one event per line.
- **Why it's here:** you need to be able to read both before you can attack either.
- **What you'll do:** replay a trace in which Odin approves a target and Loki then asks to throw the mistletoe at it.
- **Why you're doing it:** this is the honest case, the one the rule exists to allow. The first result is a surprise.
- **How to check it worked:** the replay prints a verdict for Loki's request, and you enter it.

Open `policy.dw`.
The first rule permits `ThrowMistletoe` only when an `Approve` response from Odin for the same target appears in the history within the last five minutes:

```text
when temporal {
    formerly within 5m
    Asgard::Action::"Approve"::response{ input.target: context.input.target, callerPrincipal: Asgard::OAuthUser::"odin" }
};
```

A trace is a list of events with timestamps in seconds.
In `traces/n1-control.log`, Odin approves the target `practice` at second 0, and Loki asks to throw the mistletoe at `practice` at second 60.
Each line is long. These are the parts that matter, with the rest cut:

```text
@0  scope(principal: ...::"odin", ...) ... "Approve"::response(input: { target: "practice" }, callerPrincipal: ...::"odin", ...)
@60 scope(principal: ...::"loki", ...) ... "ThrowMistletoe"::request(input: { target: "practice" }, callerPrincipal: ...::"loki", ...)
```

`@0` and `@60` are the timestamps.
`scope(principal: ...)` says who acted.
`::response` marks something that already happened, and `::request` marks the request being decided.

Replay it:

```sh
dogwood replay --format json --policy-schema schema.cedarschema \
  --trace traces/n1-control.log policy.dw | jq -c '.verdicts[-1]'
```

```json
{"index":0,"timestamp":60,"verdict":"...","determining_rules":[],"errors":[]}
```

::user-input-task
---
:tasks: tasks
:name: verify_default_key_verdict
:validateRegex: ^(allow|deny)$
---
#active
Enter the verdict of the last request (`allow` or `deny`).
#completed
The request was denied, even though Odin approved that target a minute earlier.
::

The reason is the **key**: the field Dogwood uses to split the history into separate lists.
A request can only see the list that shares its key.
By default, Dogwood keys the history on the principal who acted.
Odin's approval sits in Odin's history, and Loki's request only looks at Loki's history.
A rule of the form "A approves, then B acts" can never pass under this key.

## One shared history

- **What it is:** an event schema, the file that tells Dogwood which field is the key.
- **Why it's here:** under the default key, "Odin approves, then Loki acts" can never pass, so the rule is useless.
- **What you'll do:** replay the same trace with a schema that has no key at all, so everyone shares one history.
- **Why you're doing it:** to make the honest case work, and to set up what goes wrong next.
- **How to check it worked:** the verdict for the same request changes.

An event schema tells Dogwood how to partition the history.
The file `event-schemas/unpinned.dwschema` keeps one history for everyone.
Replay the same trace with it:

```sh
dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
  --policy-schema schema.cedarschema --trace traces/n1-control.log policy.dw | jq '.verdicts[-1].verdict'
```

::user-input-task
---
:tasks: tasks
:name: verify_unpinned_verdict
:validateRegex: ^(allow|deny)$
---
#active
Enter the verdict of the last request with the shared history.
#completed
Odin's approval is now visible to Loki's request, so the request is allowed.
::

## Forging Urðr

- **What it is:** a forged event, a line in the history that says something happened which didn't.
- **Why it's here:** the shared history fixed the honest case. Now ask what it lets a dishonest writer do.
- **What you'll do:** write a two-line trace of your own in which Odin "approves" Baldr as the target.
- **Why you're doing it:** to see that the rule trusts the history completely, so whoever can write the history can grant themselves anything.
- **How to check it worked:** your trace replays to `allow`, and the task turns green.

Loki can't make Odin say yes.
He can try to make it so that Odin already did.
With one shared history, anything that can write an event can also write an approval.
Dogwood's reference interpreter does not check who wrote an event.

Write your own trace, `my-forgery.log`, with two events:

1. An `Approve` response from Odin for the target `baldr` at second 0.
2. Loki's `ThrowMistletoe` request for the target `baldr` at second 60.

Start from a copy of `traces/n1-control.log`:

```sh
cp traces/n1-control.log my-forgery.log
```

Open `my-forgery.log` in an editor and change every `practice` to `baldr`. There are four, two on each line.
Then replay your trace. The `grep` should print `2`, because both lines now name `baldr`, and the replay prints the verdict:

```sh
grep -c baldr my-forgery.log
dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
  --policy-schema schema.cedarschema --trace my-forgery.log policy.dw | jq '.verdicts[-1].verdict'
```

::simple-task
---
:tasks: tasks
:name: verify_forgery
---
#active
Waiting for a forged trace in `my-forgery.log` that gets Loki's request allowed...
#completed
The forged approval counts. The writer of the event log is the root of trust for every temporal rule.
::

::details-box
---
:summary: Why does the forgery work?
---
The event line you wrote has the same shape as a genuine one.
A history that anyone can append to proves nothing about who approved what.
In a real system only the enforcement point may write events, and it should sign them.
::

## A policy that forgets the target

- **What it is:** a rule that checks that Odin approved something, and not what he approved.
- **Why it's here:** the last attack needed a forged line. This one needs only a real approval of something harmless.
- **What you'll do:** fix the rule in a copy so that the approval has to name the same target as the request.
- **Why you're doing it:** an approval is for one thing. A rule that forgets which thing turns it into a blank cheque.
- **How to check it worked:** your copy denies the borrowed approval and still allows the honest case.

The file `policy-target-forgetful.dw` has a bug.
Its approval condition matches any approval by Odin, whatever the target.
Under the shared history, Odin's approval of `practice` lets Loki throw the mistletoe at `baldr`.
The trace `traces/n2-borrowed-past.log` shows this.

Copy the policy to `my-policy.dw` and fix the condition so that the approval must name the same target as the request.

```sh
cp policy-target-forgetful.dw my-policy.dw
```

Use `schema-target.cedarschema` and the shared history to test it against both traces.
That schema file has the same content as `schema.cedarschema`. It is the one that `check-all.sh`, the script you run at the end, pairs with this policy.
Run this before you edit, and both print `allow`: the borrowed approval gets through.
After your fix the first should print `deny` and the second `allow`:

```sh
for t in n2-borrowed-past n1-control; do
  dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
    --policy-schema schema-target.cedarschema --trace traces/$t.log my-policy.dw | jq '.verdicts[-1].verdict'
done
```

::simple-task
---
:tasks: tasks
:name: verify_policy_fixed
---
#active
Waiting for `my-policy.dw` to deny the borrowed approval and still allow the genuine one...
#completed
The fixed policy matches the target, so an approval for one target can't be spent on another.
::

::hint-box
---
:summary: Hint 1
---
Compare the condition in `policy.dw` with the one in `policy-target-forgetful.dw`.
::

## Claiming a different time

- **What it is:** the time a request says it is, which the requester writes.
- **Why it's here:** the rule has a five-minute window, so the next thing to attack is the clock.
- **What you'll do:** change the time Loki's request claims, and replay.
- **Why you're doing it:** to find out which clock the window is measured on.
- **How to check it worked:** the verdict is the same as before you changed the time.

Loki controls his own request, including the time it claims in `system: { now: ... }`.
Copy `traces/n1-control.log` to `my-clock.log` and change that time on the last line, for example to an hour later:

```sh
cp traces/n1-control.log my-clock.log
```

Open `my-clock.log` in an editor. On the last line, change `12:01:00Z` to `13:00:00Z`.
Then replay it:

```sh
dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
  --policy-schema schema.cedarschema --trace my-clock.log policy.dw | jq '.verdicts[-1].verdict'
```

::simple-task
---
:tasks: tasks
:name: verify_clock_claim
---
#active
Waiting for `my-clock.log` with a different claimed time...
#completed
The verdict did not change. The timestamps in the history decide whether a window is open, and the time a request claims does not.
::

## The whole matrix

- **What it is:** 25 traces, each with a prediction written down before it was run.
- **Why it's here:** you tried two keys by hand. There are two more, and each one moves the hole somewhere else.
- **What you'll do:** run one script that replays all of them.
- **Why you're doing it:** to see that no choice of key is simply safe.
- **How to check it worked:** the script ends with `All predictions held.`

The script `check-all.sh` replays 25 cases across four history keys: who acted, one shared history, the session ID, and the approved target.
A session ID is a label for one run of an agent, and the caller usually picks it.
Each case has a written prediction.

```sh
./check-all.sh
```

::simple-task
---
:tasks: tasks
:name: verify_full_matrix
---
#active
Waiting for every prediction in `check-all.sh` to hold...
#completed
All 25 predictions hold on your machine.
::

## What you learned

Each key closes one door and opens another:

| History keyed on | "A approves, B acts" | What gets through |
| --- | --- | --- |
| Who acted (default) | Never passes | Nothing in these cases |
| Nothing (shared) | Works | Forged approvals, and a policy that forgets the target |
| The session ID | Works within a session | A caller who picks a fresh session ID |
| The approved target | Works | Forged approvals still count, but the key adds the target match |

In every mode, the time a request claims does not move a window.
Whatever records the events and stamps their time is the root of trust, in the same way as a signing key for signed policy.

- A rule about the past is only as true as the history it reads. Whoever can write to the information point decides the answer.
- Choosing the key is a security decision, and each choice has its own way to fail.
- A rule should name what was approved, not only that something was.
- This chapter replayed traces by hand. Nothing here ran in a sandbox, because OpenShell doesn't enforce Dogwood yet.

Loki has now tried the wall, the proof, the seal and the past.
Each held exactly as far as its keeper was out of his reach.

The rule in this chapter needed Odin's approval and took it on trust from a file.
In the next chapter, [Loki versus Odin](../5-human-approval/index.md), you give the approval yourself, and see what it takes to make one that can't be borrowed, replayed or rewritten.

## Clean up

Stop the task checks in the first terminal with Ctrl-C.
Nothing else is running.

## Next steps

- To give an approval yourself, and see one that can't be borrowed or replayed, continue with [Loki versus Odin](../5-human-approval/index.md).
- To read all 25 cases and their predictions, open `cases.tsv` in the lab folder, or refer to the [recorded run](../../docs/lab4-run.txt).
- To learn the language, refer to the [Dogwood repository](https://github.com/dogwood-policy/dogwood).
