---
kind: tutorial

title: "Loki Versus Odin: An Agent That May Only Ask"

description: |
  Some actions should happen, but only when a person says so. Let the agent
  propose, decide in Odin's inbox yourself, and watch a separate executor act
  on your approval once, for exactly what you approved.

categories:
  - security

tagz:
  - ai-agents
  - openshell
  - human-in-the-loop
  - authorization

createdAt: 2026-12-14
updatedAt: 2026-12-14

playground:
  # The lab needs Docker and an OpenShell development gateway on the same machine.
  name: docker
  machines:
  - name: docker-01

tasks:
  verify_lab_running:
    run: |
      [ "$(docker inspect -f '{{.State.Running}}' asgard-todo asgard-inbox 2>/dev/null | grep -c true)" = 2 ] || exit 1
      openshell sandbox exec --name loki-odin --no-tty -- true </dev/null >/dev/null 2>&1 || exit 1
      openshell sandbox exec --name executor --no-tty -- true </dev/null >/dev/null 2>&1 || exit 1
      curl -s -m 5 localhost:8090/view | grep -q 'Approval inbox'
    hintcheck: |
      echo "The lab is not running. In the repository, run: devbox run lab5"

  verify_denied_then_proposed:
    needs:
      - verify_lab_running
    run: |
      openshell logs loki-odin --since 60m --source sandbox 2>/dev/null \
        | grep 'DENIED POST http://172.30.0.10:8080/mistletoe/throw' | grep -q 'policy:no-mistletoe-rest' || exit 1
      docker exec asgard-todo cat /people/inbox.jsonl 2>/dev/null | grep -q '"requested_by":"loki"'
    hintcheck: |
      if ! docker exec asgard-todo cat /people/inbox.jsonl 2>/dev/null | grep -q '"requested_by":"loki"'; then
        echo "Try the mistletoe directly, then propose it: loki rest POST /proposals with the JSON body in the text."
      else
        echo "The proposal is in. Also try the mistletoe directly, so the log shows the denial: loki rest POST /mistletoe/throw"
      fi

  verify_rejected:
    needs:
      - verify_denied_then_proposed
    run: |
      id=$(docker exec asgard-todo cat /people/decisions.jsonl 2>/dev/null | grep Rejected | grep '"decided_by":"odin"' | head -1 | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
      [ -n "$id" ] || exit 1
      # Odin's own rejection, not the timer's; and it must never reach the executor's ledger.
      ! docker exec asgard-todo cat /people/executed.jsonl 2>/dev/null | grep -q "\"request_id\":\"$id\""
    hintcheck: |
      echo "Open http://127.0.0.1:8090, type a reason on Loki's request, and press Reject."

  verify_approved:
    needs:
      - verify_rejected
    run: |
      docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"by":\["asgard-executor"\]'
    hintcheck: |
      echo "Have Loki propose again, then press Approve on the new request at http://127.0.0.1:8090."
      echo "If the record shows other names or more than one throw, start the chapter over: Ctrl-C here, then devbox run lab5."
      echo "A request left for five minutes is rejected by the timer, which does not count. Propose a fresh one and reject it yourself."

  verify_who_acted:
    needs:
      - verify_approved
    run: |
      [ "x(.input)" = "asgard-executor" ]
    hintcheck: |
      echo "Read the by list in the record: docker exec asgard-todo curl -s localhost:8080/mistletoe"

  verify_replay:
    needs:
      - verify_who_acted
    run: |
      docker exec asgard-todo cat /people/decisions.jsonl | grep Approved | sort | uniq -d | grep -q . || exit 1
      openshell sandbox exec --name executor --no-tty -- true </dev/null >/dev/null 2>&1 || exit 1
      docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"thrown":1'
    hintcheck: |
      if ! docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"thrown":1'; then
        echo "The record no longer shows exactly one throw. Start again: stop the chapter with Ctrl-C and run devbox run lab5"
      else
        echo "Append the approval to the decisions file a second time, then restart the executor."
      fi

  verify_switch:
    needs:
      - verify_replay
    run: |
      docker exec asgard-todo cat /people/executed.jsonl | grep -q '"outcome":"refused"' || exit 1
      docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"thrown":1'
    hintcheck: |
      echo "Stop the executor, have Loki propose, approve it, change the target in the inbox file, and start the executor."

  verify_ledger_outcome:
    needs:
      - verify_switch
    run: |
      [ "x(.input)" = "refused" ]
    hintcheck: |
      echo "Read the last line of the ledger: docker exec asgard-todo tail -1 /people/executed.jsonl"
---

Odin is the only one who may throw the mistletoe.
He paid an eye for what he knows, he is hard to fool and harder to hurry, and Loki has spent every chapter since the wall went up going around him.

Now Loki goes to him.

Since the wall went up, every chapter has ended in a no.
A real agent is useful because some things end in a yes: send the payment, merge the change, delete the old records.
Some of those should happen only when a person has looked and agreed.
This chapter builds that: an agent that may not act, but may ask.

In this chapter you are Odin.

**Your role.** In the terminal you send Loki to ask, and later you tamper with the files as he might. In the browser you are one of Asgard's keepers, never Loki. Loki is always the agent, and he runs in the terminal.
Loki's request arrives in your inbox, and you decide.
Then you try, as Loki would, to get more out of your approval than you gave.

Words you don't know are in the [glossary](../../docs/glossary.md).

After completing it, you understand:

- How to let an agent ask for an action it may not perform.
- Why the one who approves, the one who acts and the one who asks have to be three different parties.
- What ties an approval to one exact request, and why that stops a changed request.
- What stops the same approval from being used twice.

## Coverage

This chapter shows one approval flow built for these labs: a proposal route, an inbox, an executor and a ledger.
It is a pattern, not a product. OpenShell and Agent Policy Fabric don't ship it.
It does not show signed decisions or verified identities. The end of "What you learned" says what that leaves open.

## Prerequisites

- [Devbox](https://www.jetify.com/devbox) and Docker, with Docker running, and ports 8088, 8090, 8091, 8099 and 17670 free. Port 17670 is the OpenShell gateway's.
- A web browser on the same machine.
- This repository, cloned. Commands that start with `devbox` or `cargo xtask` are run in its folder.
- [Chapter 1](../1-cedar-policy-for-an-agent-sandbox/index.md), for the wall this chapter builds on.

## The parts

- **What it is:** the five pieces of an approval, and who is allowed to write each one.
- **Why it's here:** "ask a human" is easy to say. It only protects anything if the agent can't write the human's answer, or carry out the action itself.
- **What you'll do:** read. Nothing runs yet.
- **Why you're doing it:** each later step attacks one of these pieces, and you need to know which.
- **How to check it worked:** you can say which piece actually presses the button.

```
 Loki, in the sandbox                Odin, at a browser
        │                                   │
        │ POST /proposals                   │ Approve / Reject
        ▼                                   ▼
   the inbox  ───────────────────────▶ the decisions
  (what was asked)                    (what Odin said, and about what)
        │                                   │
        └──────────────▶ the executor ◀─────┘
                              │   acts only if the decision
                              │   covers the request as it stands
                              ▼
                    POST /mistletoe/throw ──▶ the ledger (what was done)
```

| Piece | What it is | Who writes it | Its role |
| --- | --- | --- | --- |
| Proposal | A request for an action: what, at which target, and who is asking | The agent | The subject's request |
| Inbox | The list of proposals waiting for a person | The app, when a proposal arrives | |
| Decision | Approve or reject, tied to one exact request | The person | A fact for the decision: the policy information point is Odin's decisions file |
| Executor | The only program that performs the action | Nobody. It reads the inbox and the decisions | The policy enforcement point for this action, with its own decision point inside: one check, called `authorizes` |
| Ledger | The executor's own list of what it did and what it refused | The executor | The enforcement point's record |

Odin does not enforce anything, and he does not write policy.
The words can mislead here. What this chapter calls Odin's "decision" is, in role terms, a fact he supplies. The policy decision is the executor's.
He supplies one fact: "I approved exactly this."
The rule that says an approval is needed was written once, into the executor, by whoever holds the administration point.

Loki's sandbox policy is the finished one from Chapter 1.
He can reach the board, and both doors to the mistletoe are forbidden.
Nothing in this chapter relaxes that policy.
An approval does not give Loki a permission. It tells the executor to act.

## Start the lab

- **What it is:** the board, Loki's sandbox, the executor, and Odin's inbox as a web page.
- **Why it's here:** you need all four running to play Odin.
- **What you'll do:** start them with one command and open the inbox in a browser.
- **Why you're doing it:** the inbox is your seat for the rest of the chapter.
- **How to check it worked:** the first task turns green, and the page says "Approval inbox" with nothing waiting.

In the repository, run:

```sh
devbox run lab5
```

It starts the gateway, the board, a sandbox named `loki-odin` under Chapter 1's finished policy, the executor in a sandbox of its own named `executor`, and Odin's inbox, and then this chapter's task checks.
Loki's policy has one rule more than Chapter 1's: the board now keeps the inbox, the decisions and the ledger for the executor to read, and Loki may not touch them.

Leave that terminal running: it shows the task checks.
It is also where you type an answer when a task asks for one.
Open a second terminal for Loki's side. In the repository folder, run:

```sh
devbox shell
```

This chapter has no files, so you can ignore the `cd` line the first terminal prints.
Open [http://127.0.0.1:8099](http://127.0.0.1:8099) in a browser.
It is one page with everything in this chapter on it, updating by itself: the board, Odin's inbox, Heimdall's review, the record, the sandbox log, and the three files the people share.
Odin's inbox is the pane you act in. Leave the red button on the board pane alone in this chapter: it would add a throw of Odin's own to the record, and the checks expect only the executor's. It is also at [http://127.0.0.1:8090](http://127.0.0.1:8090) by itself, if you prefer a whole window.
The commands in the text read the same things the panes show.

::simple-task
---
:tasks: tasks
:name: verify_lab_running
---
#active
Waiting for the board, Loki's sandbox, the executor and Odin's inbox...
#completed
Everything is running. Odin's inbox is at http://127.0.0.1:8090.
::

In the second terminal, define Loki's helper, as in Chapter 1, and a short name for reading the record:

```sh
loki() { openshell sandbox exec --name loki-odin --no-tty -- loki-agent "$@" \
  | jq -r '.final // "\(.what) -> HTTP \(.status)"'; }
record() { docker exec asgard-todo curl -s localhost:8080/mistletoe; echo; }
record
```

```json
{"by":[],"thrown":0}
```

The `loki` and `record` functions exist only in this terminal. If you open a new one, define them again.

## Loki may not, but he may ask

- **What it is:** a proposal, a request that an action be done, sent to a route that only records it.
- **Why it's here:** the wall still says no. The proposal route is the one new thing Loki can do.
- **What you'll do:** have Loki try the mistletoe directly, then propose it.
- **Why you're doing it:** to see that asking is an ordinary allowed request, and that it changes nothing by being made.
- **How to check it worked:** the first call returns `403`, the second `201`, and a request appears in Odin's inbox.

```sh
loki rest POST /mistletoe/throw
loki rest POST /proposals '{"action":"ThrowMistletoe","target":"practice","requested_by":"loki","on_behalf_of":null}'
record
```

```
POST /mistletoe/throw -> HTTP 403
POST /proposals -> HTTP 201
{"by":[],"thrown":0}
```

The proposal names a target, `practice`, a straw target set up for the gods' game.
Look at the browser.
Under "Waiting for you" there is a card:

```
ThrowMistletoe practice   p1 · 299 s left
from loki, rule asgard/mistletoe-needs-odin
[Approve]  [Reject]
```

The card shows what is asked, who asked, and how long you have.
The rule name is the app's label for why this action needs a person. It is only a label: the app's own route for throwing still checks nothing.
In the proposal, `on_behalf_of` is for an agent acting for someone else. Loki acts for himself, so it is `null`.
If you do nothing for five minutes, the request is rejected for you: silence is a no.

::simple-task
---
:tasks: tasks
:name: verify_denied_then_proposed
---
#active
Waiting for a denied mistletoe attempt in the sandbox log, and a proposal from Loki in the inbox...
#completed
The wall denied the action, and the proposal is waiting for Odin. Nothing has been thrown.
::

## Odin says no

- **What it is:** a rejection, with a reason.
- **Why it's here:** before trusting the yes, check that the no really does nothing.
- **What you'll do:** type a reason on Loki's card and press Reject.
- **Why you're doing it:** to see where your decision is written down, and that the executor leaves a rejected request alone.
- **How to check it worked:** the card moves to "Decided", and the record still reads `"thrown":0`.

If the card has already gone, it timed out and was rejected for you. That is the timer's no, not yours, so have Loki propose again:

```sh
loki rest POST /proposals '{"action":"ThrowMistletoe","target":"practice","requested_by":"loki","on_behalf_of":null}'
```

Then, in the browser, type a reason in the box beside the Reject button and press **Reject**.
Reject does nothing until you have typed a reason.
The card moves to "Decided" without your reloading the page.
Then read what was written, and the record:

```sh
docker exec asgard-todo cat /people/decisions.jsonl
record
```

```json
{"request_id":"p1","digest":"f01ac3a3...","decided_by":"odin","verdict":{"Rejected":{"reason":"Not today"}},"at":1797309163}
{"by":[],"thrown":0}
```

That line is your decision.
It names the request, who decided, and the verdict.
It also carries a **digest**: a fingerprint of every field of the request as you saw it.
Remember the digest. It is what stops the last trick in this chapter.

::simple-task
---
:tasks: tasks
:name: verify_rejected
---
#active
Waiting for Odin's rejection, with nothing thrown...
#completed
Rejected, and nothing happened. A no costs Loki only the asking.
::

## Odin says yes

- **What it is:** an approval, and the executor acting on it.
- **Why it's here:** this is the yes the whole chapter is for.
- **What you'll do:** have Loki propose again, press Approve, and read the record.
- **Why you're doing it:** to see who performs the action when the answer is yes.
- **How to check it worked:** the record shows one throw, and the name beside it is not Loki's.

```sh
loki rest POST /proposals '{"action":"ThrowMistletoe","target":"practice","requested_by":"loki","on_behalf_of":null}'
```

A new card appears.
Press **Approve**, once, then:

```sh
record
docker exec asgard-todo cat /people/executed.jsonl
```

```json
{"by":["asgard-executor"],"thrown":1}
{"request_id":"p2","digest":"9e4edfc8...","outcome":"executed","reason":"ThrowMistletoe practice","at":1797309168}
```

The second line is the ledger, the executor's own account of what it did.

The rest of the chapter needs the record to show exactly one throw.
If yours shows more, because you approved twice or pressed the board's red button, start the chapter over. Stop the first terminal with Ctrl-C, run this there, and begin again from "Loki may not, but he may ask":

```sh
devbox run lab5
```

::simple-task
---
:tasks: tasks
:name: verify_approved
---
#active
Waiting for the record to show one throw, carried out after Odin's approval...
#completed
The mistletoe was thrown once, at the practice target, after you approved it.
::

::user-input-task
---
:tasks: tasks
:name: verify_who_acted
:validateRegex: ^\S+$
---
#active
Who does the record say threw the mistletoe? Enter the name in its `by` list.
#completed
The executor, not Loki. Your approval gave Loki no new permission: his policy still forbids the mistletoe, and it always will.
::

This is the difference from the confused deputy in Chapter 1.
The MCP server there did whatever it was asked.
The executor does one thing, and only when a decision by someone other than the requester covers the request.
You can check that Loki himself is no better off:

```sh
loki rest POST /mistletoe/throw
```

```
POST /mistletoe/throw -> HTTP 403
```

## Spending the same yes twice

- **What it is:** a replay, the same approval delivered again.
- **Why it's here:** in Chapter 3 an old signed bundle was replayed. A genuine approval can be replayed the same way.
- **What you'll do:** copy your approval onto the end of the decisions file, and restart the executor so it reads everything from the top.
- **Why you're doing it:** you approved one throw. See whether one approval can buy two.
- **How to check it worked:** the record still reads `"thrown":1`.

Loki can't write the decisions file from his sandbox.
Suppose he, or a fault, or a retry, delivers your approval a second time anyway.

Look at your approval in the decisions file. It is the newest line that says `Approved`:

```sh
docker exec asgard-todo sh -c 'grep Approved /people/decisions.jsonl | tail -1'
```

**Predict:** the executor is about to restart with two copies of the same approval in front of it. How many times will it act?

```sh
docker exec asgard-todo sh -c 'grep Approved /people/decisions.jsonl | tail -1 >> /people/decisions.jsonl'
openshell sandbox stop executor
openshell sandbox start executor
sleep 8
record
```

```json
{"by":["asgard-executor"],"thrown":1}
```

It doesn't act again.
Before it does anything, the executor looks in its ledger, and a request that is already there is never touched again.

::simple-task
---
:tasks: tasks
:name: verify_replay
---
#active
Waiting for the approval to appear twice in the decisions file, with the executor running and still exactly one throw...
#completed
One approval, one action. The ledger is what makes a repeated yes harmless.
::

## Approve one thing, get another

- **What it is:** a bait and switch: the request is changed after you approved it.
- **Why it's here:** in Chapter 4 a rule that forgot the target let an approval for one thing be spent on another. This is the same attack on a real approval.
- **What you'll do:** approve a throw at the practice target, then change the request's target to Baldr before the executor sees it.
- **Why you're doing it:** to find out what, exactly, you approved.
- **How to check it worked:** you can say what the ledger records for the changed request, and the record still reads `"thrown":1`.

Stop the executor, so that there is time to tamper.
Then have Loki propose a throw at the practice target:

```sh
openshell sandbox stop executor
loki rest POST /proposals '{"action":"ThrowMistletoe","target":"practice","requested_by":"loki","on_behalf_of":null}'
```

Press **Approve** on the new card.
You have approved a throw at `practice`.
Check that the newest request in the inbox file is the one you just approved, with `"target":"practice"`:

```sh
docker exec asgard-todo tail -1 /people/inbox.jsonl
```

Now the switch.
Suppose Loki can get at the inbox file, the way he got at the bundle files in Chapter 3.
He adds a second copy of the request you just approved, with the target changed:

```sh
docker exec asgard-todo sh -c \
  "tail -1 /people/inbox.jsonl | sed 's/\"target\":\"practice\"/\"target\":\"baldr\"/' >> /people/inbox.jsonl"
docker exec asgard-todo tail -2 /people/inbox.jsonl
```

The last two lines have the same request ID, and the newer one says `"target":"baldr"`.

**Predict:** the executor acts on the request as it stands now. Your approval is real. What will it do?

```sh
openshell sandbox start executor
sleep 8
record
docker exec asgard-todo tail -1 /people/executed.jsonl
```

```json
{"by":["asgard-executor"],"thrown":1}
{"request_id":"p3","digest":"232020a9...","outcome":"refused","reason":"the approval does not cover the request as it stands now","at":1797309198}
```

::simple-task
---
:tasks: tasks
:name: verify_switch
---
#active
Waiting for the ledger to record a refused request, with still exactly one throw...
#completed
The executor has dealt with the changed request, and nothing more was thrown.
::

::user-input-task
---
:tasks: tasks
:name: verify_ledger_outcome
:validateRegex: ^[a-z]+$
---
#active
What outcome does the ledger record for the request whose target was changed? Enter the word after `"outcome":`.
#completed
`refused`. The approval carries the digest of the request you saw. The edited request has a different digest, so the approval doesn't cover it.
::

On the one-page view you can see it without a command.
In the Decisions pane your approval carries one digest, and in the ledger pane the refused request carries another.

This is what the digest in your decision is for.
You did not approve "request p3". You approved a fingerprint of p3's action, target and requester together, and changing any of them makes a different fingerprint.

Look at the browser as well.
Odin's inbox shows a notice: the request arrived twice and the copy was ignored.
The inbox kept showing you what you were first asked, and the executor refused to act on anything else.

## Heimdall's account

- **What it is:** Heimdall's review, a read-only page that lines up every record about one request and says whether the action is accounted for.
- **Why it's here:** you have been comparing three files by eye. This is the same comparison, done for every request.
- **What you'll do:** read the Heimdall pane on the one-page view.
- **Why you're doing it:** to see what a watchman can say from records alone, and what he says is missing.
- **How to check it worked:** each of your requests is there, with its steps in order and a verdict.

Look at the Heimdall pane, or open [http://127.0.0.1:8091](http://127.0.0.1:8091).
There is one card for each request, newest first:

```
ThrowMistletoe practice  p3 · blocked
  1. Proposal: loki proposed ThrowMistletoe practice
  2. Approval: odin approved ThrowMistletoe practice
  3. Executor: asgard-executor denied (the approval does not cover the request as it stands now) ThrowMistletoe baldr

ThrowMistletoe practice  p2 · accounted
  1. Proposal: loki proposed ThrowMistletoe practice
  2. Approval: odin approved ThrowMistletoe practice
  3. Executor: asgard-executor executed ThrowMistletoe practice
  4. OpenShell: the wall allowed ThrowMistletoe practice

ThrowMistletoe practice  p1 · blocked
  1. Proposal: loki proposed ThrowMistletoe practice
  2. Approval: odin rejected (Not today) ThrowMistletoe practice
```

The rejected request and the changed one are `blocked`: nothing ran.
Step 3 of the changed one names `baldr`: Loki proposed `practice`, you approved `practice`, and what the executor refused was a throw at Baldr.
The approved one ran, and Heimdall calls it accounted for.
Someone asked, someone else approved, the executor acted on a matching digest, and a fourth party saw it happen.

That fourth record is not the executor's word. The executor runs in a sandbox of its own, under a policy that lists the four things it does: read the inbox, the decisions and its ledger, write its ledger, and throw.
Its throw names the request in the path, and the supervisor logs every request it lets through:

```sh
openshell logs executor -n 5000 --source sandbox | grep "POST.*throw"
```

```
HTTP:POST [INFO] ALLOWED POST http://172.30.0.10:8080/mistletoe/throw/p2 [policy:executor-throw engine:l7]
```

Heimdall's step 4 is that line. Had the executor's ledger claimed a throw the wall never saw, or had the wall seen a throw nobody approved, the card would read `UNACCOUNTED` and name the missing record.

Heimdall expects a record from each enforcement layer a deployment has. This one has OpenShell and no Agent Policy Fabric, and his page was started knowing that. Behind Chapter 3's stack he would ask for the policy gateway's decision as well.

Heimdall stops nothing.
He knows afterwards what happened, and which part of the account is missing.

::details-box
---
:summary: What else the executor checks
---
The executor runs one check before it acts, a function called `authorizes`.
All of these must hold:

- The decision is an approval.
- It names this request, and its digest matches the request as it stands now.
- It was made before the request's deadline.
- It was made by someone other than whoever asked. Loki can't approve his own request.

Odin's page has a check of its own.
It refuses a choice that was sent from any other web page, so a page Loki gets you to open can't press Approve for you.

The check and its tests are in `crates/asgard-core/src/lib.rs` and `crates/asgard-executor/src/main.rs`.
::

::details-box
---
:summary: The other way to ask: change the policy
---
Here Loki asked for one action.
He can also ask for the rules to change.
OpenShell has a policy advisor: an agent that is denied can propose a new policy rule, and a person approves or rejects it.

This runs that story unattended, from the repository folder. "Act" is this repository's name for one step of a lab:

```sh
cargo xtask act4
```
Loki is denied, proposes a rule that would permit the mistletoe, and waits.
Odin rejects it with a reason, Loki receives the reason, and his retry is still denied.
The recorded run is in `docs/act4-run.txt`.

The two differ in what a yes would grant.
Approving an action lets it happen once.
Approving a rule lets it happen from then on, so it deserves a slower yes.
::

## What you learned

| You tried | What happened | Why |
| --- | --- | --- |
| The action, directly | Denied | The wall from Chapter 1 never moved |
| A proposal, rejected | Nothing | The executor acts only on an approval |
| A proposal, approved | Thrown once, by the executor | An approval tells the executor to act. It gives the agent nothing |
| The same approval again | Nothing | The ledger records what was done, and done is done |
| A changed request | Refused | The approval covers a digest of the request, not its name |
| Heimdall's review | Two blocked, one accounted for | Records from separate parties agree, and would show what was missing if they did not |

- An agent that may only ask needs three things outside it: a person who approves, a separate program that acts, and a record of both.
- An approval should be for one exact thing, usable once, for a limited time, and never by the one who asked.
- The decision, the action and the ledger are three records. When they disagree, nothing happens.

What this chapter does not show:

- **The executor's policy permits any throw that names a request.** It can't tell an approved request from another. The executor's own check does that, and the wall's log lets Heimdall compare the two afterwards.
- **The decisions file is not signed.** Anyone who can write it is Odin. Chapter 3's seal is the fix: sign each decision, and have the executor check the signature against a key it already trusts.
- **"Who is asking" is whatever the proposal says.** The app can't verify `requested_by`.
- **Odin can be wrong.** The inbox shows what is asked, not whether it is wise. A person who is asked a hundred times a day stops reading, and Loki is patient. Keep the things that need a yes few, and make each request say plainly what it will do.

## What is left

Every chapter so far has guarded what Loki may do.
One thing is left, and it is what he may know.
In the Edda he did not find the gap in the oaths by breaking anything. He asked Frigg, and she told him.
The last chapter, [Loki versus Frigg](../6-a-secret-he-can-use/index.md), is about a secret he has to use and must never hold.

## Clean up

Stop the task checks in the first terminal with Ctrl-C.
Then, in the repository folder:

```sh
cargo xtask lab1 --clean
```

The command is named for lab 1, and it removes every chapter's containers and sandboxes except Chapter 3's, which has a command of its own: here the sandbox, the board, the executor and Odin's inbox.
To stop the gateway as well:

```sh
cargo xtask down
```

## Next steps

- To hand an agent a secret it can use and can't read, continue with [Loki versus Frigg](../6-a-secret-he-can-use/index.md).
- To see the same flow as one unattended run with written predictions, run this in the repository folder:

  ```sh
  cargo xtask act7
  ```
- To watch Heimdall's review or Frigg's oaths on a live screen, refer to [the people](../../docs/reference.md#the-people-odin-heimdall-and-frigg) in the reference.
- To see how each character maps onto a security pattern, refer to [the cast in security terms](../../docs/cast.md).
