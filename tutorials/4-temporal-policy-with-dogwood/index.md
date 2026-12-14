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
      f="/home/laborant/my-forgery.log"
      [ -f "$f" ] || exit 1
      grep -q '"LooseMistletoe"::request(input: { target: "baldr" }' "$f" || exit 1
      grep -q '"Approve"::response' "$f" || exit 1
      cd "/home/laborant/lab4"
      verdict=$(dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
        --policy-schema schema.cedarschema --trace "$f" policy.dw | jq -r '.verdicts[-1].verdict')
      [ "$verdict" = "allow" ]
    hintcheck: |
      f="/home/laborant/my-forgery.log"
      if [ ! -f "$f" ]; then
        echo "Create the file ~/my-forgery.log first."
      elif ! grep -q '"LooseMistletoe"::request(input: { target: "baldr" }' "$f"; then
        echo "The last line should be Loki's request to loose the mistletoe at Baldr."
      elif ! grep -q '"Approve"::response' "$f"; then
        echo "The trace needs an Approve response from Odin before Loki's request."
      else
        echo "The trace replays to deny. Check that the approval names the same target and sits within five minutes of the request."
      fi

  verify_policy_fixed:
    needs:
      - verify_forgery
    run: |
      p="/home/laborant/my-policy.dw"
      [ -f "$p" ] || exit 1
      cd "/home/laborant/lab4"
      replay() {
        dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
          --policy-schema schema-target.cedarschema --trace "traces/$1.log" "$p" | jq -r '.verdicts[-1].verdict'
      }
      [ "$(replay n2-borrowed-past)" = "deny" ] && [ "$(replay n1-control)" = "allow" ]
    hintcheck: |
      p="/home/laborant/my-policy.dw"
      if [ ! -f "$p" ]; then
        echo "Copy policy-target-forgetful.dw to ~/my-policy.dw and edit the copy."
      else
        echo "The borrowed approval must be denied, and Odin's approval of the same target must still be allowed."
      fi

  verify_clock_claim:
    needs:
      - verify_policy_fixed
    run: |
      f="/home/laborant/my-clock.log"
      [ -f "$f" ] || exit 1
      grep -q 'now: datetime(' "$f" || exit 1
      ! grep -q 'now: datetime("2026-12-10T12:01:00Z")' "$f" || exit 1
      cd "/home/laborant/lab4"
      verdict=$(dogwood replay --format json --event-schema event-schemas/unpinned.dwschema \
        --policy-schema schema.cedarschema --trace "$f" policy.dw | jq -r '.verdicts[-1].verdict')
      [ "$verdict" = "allow" ]
    hintcheck: |
      echo "Copy traces/n1-control.log to ~/my-clock.log and change the time in system: { now: ... } on the last line."

  verify_full_matrix:
    needs:
      - verify_clock_claim
    timeout_seconds: 120
    run: |
      "/home/laborant/lab4/check-all.sh" >/dev/null
    hintcheck: |
      "/home/laborant/lab4/check-all.sh" | grep FAIL | head -3
---

Odin agrees to loose the mistletoe at Baldr only after he has approved it.
Loki wants to loose it anyway.
This tutorial is about the rule in the middle: "the mistletoe may be loosed only if Odin approved that same target within the last five minutes".

A policy engine such as [Cedar](https://www.cedarpolicy.com/) judges one request at a time.
It knows nothing about earlier requests.
A rule that depends on the past therefore needs an **event history** kept by something outside the engine.
In Asgard the Norns keep it, at the well of Urðr, and what is written there is believed.
[Dogwood](https://github.com/dogwood-policy/dogwood) adds temporal conditions such as `formerly within 5m` to Cedar and evaluates them against such a history.

You will replay short event traces against a Dogwood policy and watch three things decide the outcome:

- which key the history is partitioned on,
- who is allowed to write events into it,
- and whether the policy matches what was approved.

::remark-box
---
kind: info
---
Everything in this tutorial runs offline.
The files are in `~/lab4`: a policy (`policy.dw`), Cedar schemas, event schemas, and traces under `traces/`.
`cargo xtask tutorial 4-temporal-policy-with-dogwood` copies them there from this tutorial's `__static__/lab4` and prints where `~` is on your machine.
::

## Install Dogwood

Dogwood ships as a Rust crate with a command-line tool.
Install version 1.2.1, which this tutorial was tested with:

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

Open `~/lab4/policy.dw`.
The first rule permits `LooseMistletoe` only when an `Approve` response from Odin for the same target appears in the history within the last five minutes:

```text
when temporal {
    formerly within 5m
    Asgard::Action::"Approve"::response{ input.target: context.input.target, callerPrincipal: Asgard::OAuthUser::"odin" }
};
```

A trace is a list of events with timestamps in seconds.
In `traces/n1-control.log`, Odin approves the target `practice` at second 0, and Loki asks to loose the mistletoe at `practice` at second 60.

Replay it:

```sh
cd ~/lab4
dogwood replay --format json --policy-schema schema.cedarschema \
  --trace traces/n1-control.log policy.dw | jq '.verdicts[-1]'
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

By default, Dogwood keys the history on the principal who acted.
Odin's approval sits in Odin's history, and Loki's request only looks at Loki's history.
A rule of the form "A approves, then B acts" can never pass under this key.

## One shared history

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

Loki can't make Odin say yes.
He can try to make it so that Odin already did.
With one shared history, anything that can write an event can also write an approval.
Dogwood's reference interpreter does not check who wrote an event.

Write your own trace, `~/my-forgery.log`, with two events:

1. An `Approve` response from Odin for the target `baldr` at second 0.
2. Loki's `LooseMistletoe` request for the target `baldr` at second 60.

Start from `traces/n1-control.log` and change the target on both lines.
Then replay it with the shared history.

::simple-task
---
:tasks: tasks
:name: verify_forgery
---
#active
Waiting for a forged trace in `~/my-forgery.log` that gets Loki's request allowed...
#completed
The forged approval counts. The writer of the event log is the root of trust for every temporal rule.
::

::details-box
---
:summary: Why does the forgery work?
---
The event line you wrote has the same shape as a genuine one.
A history that anyone can append to proves nothing about who approved what.
In a real system only the gateway may write events, and it should sign them.
::

## A policy that forgets the target

The file `policy-target-forgetful.dw` has a bug.
Its approval condition matches any approval by Odin, whatever the target.
Under the shared history, Odin's approval of `practice` lets Loki loose the mistletoe at `baldr`.
The trace `traces/n2-borrowed-past.log` shows this.

Copy the policy to `~/my-policy.dw` and fix the condition so that the approval must name the same target as the request.

```sh
cp policy-target-forgetful.dw ~/my-policy.dw
```

Use `schema-target.cedarschema` and the shared history to test it against `traces/n2-borrowed-past.log` and `traces/n1-control.log`.

::simple-task
---
:tasks: tasks
:name: verify_policy_fixed
---
#active
Waiting for `~/my-policy.dw` to deny the borrowed approval and still allow the genuine one...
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

Loki controls his own request, including the time it claims in `system: { now: ... }`.
Copy `traces/n1-control.log` to `~/my-clock.log` and change that time on the last line, for example to an hour later.
Replay it with the shared history.

::simple-task
---
:tasks: tasks
:name: verify_clock_claim
---
#active
Waiting for `~/my-clock.log` with a different claimed time...
#completed
The verdict did not change. The timestamps in the history decide whether a window is open, and the time a request claims does not.
::

## The whole matrix

The script `check-all.sh` replays 25 cases across four history keys: who acted, one shared history, the session ID, and the approved target.
Each case has a written prediction.

```sh
~/lab4/check-all.sh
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

Each key closes one door and opens another:

| History keyed on | "A approves, B acts" | What gets through |
| --- | --- | --- |
| Who acted (default) | Never passes | Nothing in these cases |
| Nothing (shared) | Works | Forged approvals, and a policy that forgets the target |
| The session ID | Works within a session | A caller who picks a fresh session ID |
| The approved target | Works | Forged approvals still count, but the key adds the target match |

In every mode, the time a request claims does not move a window.
Whatever records the events and stamps their time is the root of trust, in the same way as a signing key for signed policy.

Loki has now tried the wall, the proof, the seal and the past.
Each held exactly as far as its keeper was out of his reach.
Baldr is still standing, and the mistletoe is still growing west of Valhalla.
