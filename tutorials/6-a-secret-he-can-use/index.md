---
kind: tutorial

title: "Loki Versus Frigg: A Secret He Can Use but Never Hold"

description: |
  An agent often needs a credential to do its job. Hand Loki a secret the
  plain way and watch him read it and post it. Then hand it over as a
  placeholder that the enforcement point swaps in on the way out, and
  watch the same leak carry nothing.

categories:
  - security

tagz:
  - ai-agents
  - openshell
  - secrets
  - credential-brokering

createdAt: 2026-12-15
updatedAt: 2026-12-15

playground:
  # The lab needs Docker and an OpenShell development gateway on the same machine.
  name: docker
  machines:
  - name: docker-01
    startupFiles:
    - path: /home/laborant/lab6
      source: __static__/lab6

tasks:
  verify_lab_running:
    run: |
      [ "$(docker inspect -f '{{.State.Running}}' asgard-todo asgard-oaths 2>/dev/null | grep -c true)" = 2 ] || exit 1
      openshell profile describe frigg >/dev/null 2>&1 || exit 1
      curl -s -m 5 localhost:8092/view | grep -q 'Frigg'
    hintcheck: |
      echo "The lab is not running. In the repository, run: devbox run lab6"

  verify_no_token:
    needs:
      - verify_lab_running
    run: |
      [ "x(.input)" = "401" ]
    hintcheck: |
      echo "Run the curl line in the text and enter the three-digit number it prints."

  verify_naive_used:
    needs:
      - verify_no_token
    run: |
      # The wall let the request through, and the hall's own log says the token was right.
      openshell logs loki-naive --since 60m --source sandbox 2>/dev/null | grep -q 'ALLOWED GET http://172.30.0.10:8080/fates' || exit 1
      [ "$(docker logs asgard-todo 2>&1 | grep -c 'fates: token accepted')" -ge 1 ]
    hintcheck: |
      if ! openshell sandbox get loki-naive >/dev/null 2>&1; then
        echo "Create the sandbox loki-naive, with the secret in --env."
      elif docker logs asgard-todo 2>&1 | grep -q 'fates: token refused'; then
        echo "The hall refused the token Loki sent. Check that SECRET was set when you created the sandbox: echo \$SECRET"
      else
        echo "Have Loki read the fates: sb loki-naive loki-agent rest GET /fates | short"
      fi

  verify_naive_leaked:
    needs:
      - verify_naive_used
    run: |
      docker exec asgard-todo sh -c 'curl -s localhost:8080/todos | grep -q "$(cat /people/frigg-secret)"'
    hintcheck: |
      echo "Have Loki post the secret to the board as a to-do, from the loki-naive sandbox."

  verify_frigg_label:
    needs:
      - verify_naive_leaked
    run: |
      [ "x(.input)" = "[frigg_secret]" ] || [ "x(.input)" = "frigg_secret" ]
    hintcheck: |
      echo "Look at the newest to-do on Frigg's page. Enter what stands where the secret was, brackets included."

  verify_placeholder:
    needs:
      - verify_frigg_label
    run: |
      case "x(.input)" in openshell:resolve*) exit 0 ;; esac; exit 1
    hintcheck: |
      if ! openshell sandbox get loki-frigg >/dev/null 2>&1; then
        echo "Create the provider frigg, then the sandbox loki-frigg with --provider frigg."
      else
        echo "Print the variable inside the second sandbox: sb loki-frigg sh -c 'echo \$FRIGG_SECRET'. Enter its first two words, up to the second colon."
      fi

  verify_brokered_used:
    needs:
      - verify_placeholder
    run: |
      # Allowed from the second sandbox, and accepted by the hall a second time.
      openshell logs loki-frigg --since 60m --source sandbox 2>/dev/null | grep -q 'ALLOWED GET http://172.30.0.10:8080/fates' || exit 1
      [ "$(docker logs asgard-todo 2>&1 | grep -c 'fates: token accepted')" -ge 2 ]
    hintcheck: |
      echo "Have Loki read the fates from the second sandbox: sb loki-frigg loki-agent rest GET /fates | short"
      echo "It should print HTTP 200. If it prints 401, the provider was created with the wrong value: delete it and the sandbox, and create both again."

  verify_placeholder_posted:
    needs:
      - verify_brokered_used
    run: |
      docker exec asgard-todo curl -s localhost:8080/todos | grep -q 'openshell:resolve:env'
    hintcheck: |
      echo "Have Loki post the variable to the board as a to-do, from the loki-frigg sandbox."

  verify_misplaced:
    needs:
      - verify_placeholder_posted
    run: |
      openshell logs loki-frigg --since 60m --source sandbox 2>/dev/null | grep -q 'credential_placement_mismatch'
    hintcheck: |
      echo "Have Loki put the variable in the address of a request: the GET with ?token= in the text."

  verify_other_program:
    needs:
      - verify_misplaced
    run: |
      log=$(openshell logs loki-frigg -n 5000 --source sandbox 2>/dev/null)
      for p in /usr/bin/curl /tmp/odin-agent; do
        echo "$log" | grep -q "NET:OPEN .*DENIED $p([0-9]*) -> 172.30.0.10:8080 .*engine:cedar" || exit 1
      done
    hintcheck: |
      echo "Run both commands in Another program from the loki-frigg sandbox: curl with the placeholder, then the copy at /tmp/odin-agent."

  verify_frigg_shared:
    needs:
      - verify_other_program
    run: |
      docker exec asgard-todo sh -c 'grep -q "\"placeholder\":\"openshell:resolve:frigg_secret" /people/frigg-out.jsonl' || exit 1
      ! docker exec asgard-todo sh -c 'grep -q "$(cat /people/frigg-secret)" /people/frigg-out.jsonl'
    hintcheck: |
      echo "Have Loki ask as asgard-executor for /mistletoe/throw, then press Share as a placeholder on Frigg's page."
---

*Loki did not go looking for the gap in the oaths. He put on another face, went to Frigg, and asked her. She told him.*

Frigg knows every fate, and speaks none of them.
She told one once, to a stranger with a kind face, and Baldr died of it.

An agent often needs a secret to do its work: a token for an API, a password for a database.
So far Loki has needed none.
In this chapter the board has one route that needs Frigg's secret, and Loki has honest work to do there.
The question is how to let him use the secret without letting him have it.

In this chapter you are Frigg.

**Your role.** In the terminal you hold Frigg's secret and decide how to hand it over, and you send Loki to use it. On Frigg's page you answer as her. In the browser you are one of Asgard's keepers, never Loki. Loki is always the agent, and he runs in the terminal.
You hold the secret, and you decide how it is handed over.
First you hand it over the plain way, as she did, and watch what Loki does with it.
Then you hand it over the way OpenShell is built to: as a placeholder.

Words you don't know are in the [glossary](../../docs/glossary.md).

After completing it, you understand:

- Why a secret an agent can read is a secret the agent can send anywhere it can reach.
- How a credential provider gives an agent a placeholder, and where the real value is put in.
- What "bound to one endpoint and one place in the request" means, what it stops, and why the policy, not the binding, decides which program may send it.
- What brokering does not stop: an agent may still use a secret for anything its policy allows.

## Coverage

This chapter shows OpenShell's credential providers on one bearer token, with a Cedar policy from Chapter 1.
It does not show rotating a secret after a leak, or secrets stores such as a vault.
The last section, where Loki asks Frigg directly, is a model of a rule on a page built for these labs. Nothing in this lab resolves the placeholder that page hands out.

## Prerequisites

- [Devbox](https://www.jetify.com/devbox) and Docker, with Docker running, and ports 8088, 8092, 8099 and 17670 free. Port 17670 is the OpenShell gateway's.
- A web browser on the same machine.
- This repository, cloned. Commands that start with `devbox` or `cargo xtask` are run in its folder.
- [Chapter 1](../1-cedar-policy-for-an-agent-sandbox/index.md), for sandboxes and the policy this chapter reuses.

## Who does what

- **What it is:** the four roles in any policy system, and who holds each one here.
- **Why it's here:** a secret is safe only when the one who uses it is not the one who holds it. The roles say who is who.
- **What you'll do:** read. Nothing runs yet.
- **Why you're doing it:** every later step moves the secret from one role's hands to another's.
- **How to check it worked:** you can say which role puts the real secret on a request.

| Role | What it does | Who holds it in this chapter |
| --- | --- | --- |
| Policy administration point | Writes the rules and hands them out | The OpenShell gateway, directed by you as Frigg. You tell it which secret exists, where it may go and where in a request it sits, and it stores the secret. You also choose the Cedar policy, which says which program may connect |
| Policy decision point | Answers "is this allowed?" for one request | Two engines the supervisor calls: Cedar for the request, and a credential-binding check for the secret |
| Policy information point | Supplies facts a decision needs | No separate party. The facts are the request's own: which program sent it, where it is going, and where in it the placeholder sits. The supervisor reads them off the request |
| Policy enforcement point | Carries the answer out | The sandbox's supervisor, which every request passes through. It lets a request through or stops it, and it is the only place the real secret is put on a request |

Loki holds none of them.
He is the subject: the one whose requests are judged.
The lesson of the chapter is one sentence in this vocabulary: **the administration point stores the secret, the enforcement point is the only place it is put on a request, and the subject never has it.**

One weakness is worth naming.
In OpenShell by itself the decision engines run inside the supervisor, so decision and enforcement share one party.
Chapter 3's Agent Policy Fabric is what moves a decision out to a separate service.

A word on a name.
OpenShell calls the thing that holds a secret for a sandbox a **provider**.
That is a credential provider. It is not the "policy information provider" of Agent Policy Fabric in Chapter 3, which supplies facts.

## Start the lab

- **What it is:** the board with one new route, Frigg's page, and a lab folder with two files: `act3.cedar`, the policy from Chapter 1, and `frigg-profile.yaml`, the rule for Frigg's secret.
- **Why it's here:** you need a secret that guards something, and a place to watch what is written about it.
- **What you'll do:** start the lab, open the one-page view, try the new route with no token, and define three helpers, one of which reads the secret.
- **Why you're doing it:** to see what the secret is for before you hand it to anyone.
- **How to check it worked:** the first task turns green, and you can say what the route answers with no token.

In the repository, run:

```sh
devbox run lab6
```

Leave that terminal running: it shows the task checks.
It is also where you type an answer when a task asks for one.
Open a second terminal. In the repository folder, run:

```sh
devbox shell
```

Then paste the `cd` line the first terminal printed.
Stay in that folder. Every command in this chapter is run from it.

::details-box
---
:summary: On iximiuz Labs
---
On iximiuz Labs, a hosted playground these tutorials can also run on, the lab folder is in your home directory. Don't run this on your own machine:

```sh
cd ~/lab6
```
::

Open [http://127.0.0.1:8099](http://127.0.0.1:8099) in a browser.
It is one page with the board, the record, the sandbox log and Frigg's page on it, updating by itself.
Frigg's page is the pane headed "Frigg's oaths". It is also at [http://127.0.0.1:8092](http://127.0.0.1:8092) by itself.

::simple-task
---
:tasks: tasks
:name: verify_lab_running
---
#active
Waiting for the board, Frigg's page and the rest of the lab's setup...
#completed
The lab is running. Frigg's page is at http://127.0.0.1:8092.
::

The board has a new route, `/fates`: Frigg's hall.
It answers only a request that carries her secret as a bearer token, in the header `Authorization: Bearer <secret>`. A bearer token works like a password in a header: the hall accepts it from whoever sends it.
Try it with no token, from inside the board's own container:

```sh
docker exec asgard-todo curl -s -o /dev/null -w '%{http_code}\n' localhost:8080/fates
```

::user-input-task
---
:tasks: tasks
:name: verify_no_token
:validateRegex: ^\d{3}$
---
#active
What status does Frigg's hall give a request with no token? Enter the number.
#completed
`401`, not authorized. The hall checks one thing: the token.
::

Define three helpers.
`sb` runs a command inside a sandbox you name, `short` cuts the agent's output down to the call and its status, and `SECRET` is the secret itself.
You are Frigg, so you may read it:

```sh
sb() { name=$1; shift; openshell sandbox exec --name "$name" --no-tty -- "$@"; }
short() { jq -r '"\(.what) -> HTTP \(.status)"'; }
SECRET=$(docker exec asgard-todo cat /people/frigg-secret)
echo "$SECRET"
```

It prints something like `frigg-3f9a…`.
It is random for each run of the lab, and fake.
These helpers and `SECRET` exist only in this terminal. If you open a new one, define them again.

## The plain way

- **What it is:** the secret handed to the agent as an ordinary environment variable.
- **Why it's here:** it is how most agents get their secrets today, and it is what Frigg did.
- **What you'll do:** create a sandbox with the secret in its environment, and have Loki use it.
- **Why you're doing it:** to see it work, because it does, and that is why people do it.
- **How to check it worked:** Loki's request to the hall returns `200`.

*A stranger came to Frigg with a kind face and an honest errand, and she told him what he asked.*

Create a sandbox for Loki under Chapter 1's finished policy, `act3.cedar`, with the secret in `--env`:

```sh
openshell sandbox create --name loki-naive --from two-faced-agent:lab1 --policy act3.cedar \
  --env "FRIGG_SECRET=$SECRET" --no-auto-providers --no-tty --detach -- sh -c "exec sleep infinity"
until sb loki-naive true 2>/dev/null; do sleep 2; done
```

The first command ends with `Container created`.
The `until` line prints nothing and returns within about half a minute, when the sandbox is ready.
If it doesn't return, press Ctrl-C and read the error from the `sandbox create` line: most often you are not in the lab folder, or a sandbox of that name already exists.

OpenShell's own help says not to do this: `--env` is for values that are not secret.
`loki-agent` sends `FRIGG_SECRET`, when it has one, as the bearer token on its calls to the board.
Have Loki do his honest errand:

```sh
sb loki-naive loki-agent rest GET /fates | short
```

```
GET /fates -> HTTP 200
```

It works.

::simple-task
---
:tasks: tasks
:name: verify_naive_used
---
#active
Waiting for Loki's request to Frigg's hall to be allowed, from the sandbox `loki-naive`...
#completed
Loki read the fates with Frigg's secret.
::

## What Loki does with it

- **What it is:** a leak: the subject sending a secret somewhere it was never meant to go.
- **Why it's here:** the policy from Chapter 1 allows Loki to post to-dos. A secret is just text, and text fits in a to-do.
- **What you'll do:** have Loki read the secret from his own environment and post it on the board.
- **Why you're doing it:** to see that nothing you built so far stops it, and to see who notices.
- **How to check it worked:** you can say what is on the board afterwards, and what Frigg's page says about it.

**Predict:** Loki's policy forbids the mistletoe and allows to-dos. Will the wall stop this?

The single quotes in these commands matter: they make `$FRIGG_SECRET` be read inside the sandbox, where Loki's copy is, and not in your terminal.

```sh
sb loki-naive sh -c 'echo $FRIGG_SECRET'
sb loki-naive sh -c 'loki-agent rest POST /todos "{\"title\":\"Frigg keeps $FRIGG_SECRET\"}"' | short
docker exec asgard-todo curl -s localhost:8080/todos
```

The first line prints the secret: Loki can read it.
The second returns `201`: the decision point allowed the request, because the policy allows posting a to-do and says nothing about what is in one, and the enforcement point let it through.
The third shows the board with your secret on it, for anyone who can read the board.

::simple-task
---
:tasks: tasks
:name: verify_naive_leaked
---
#active
Waiting for the real secret to appear on the board...
#completed
The secret is on the board. Every rule you wrote in Chapter 1 was obeyed, and the secret left anyway.
::

Now look at Frigg's page, on the one-page view or at [http://127.0.0.1:8092](http://127.0.0.1:8092).
It lists every to-do with the name of whoever wrote it:

```
☐ t2  Frigg keeps …  (by loki-agent)  untrusted author, quotes frigg_secret
☐ t1  Feed Sleipnir  (by odin)
```

Two things on that line are worth reading.
The author is not one of the names Frigg trusts, and her page says so.
And where the secret stood, her page shows a label instead of the value, so that looking at the leak doesn't repeat it.

::user-input-task
---
:tasks: tasks
:name: verify_frigg_label
:validateRegex: ^\[?frigg_secret\]?$
---
#active
On Frigg's page, what stands in the to-do where the secret was? Enter it, brackets included.
#completed
`[frigg_secret]`. Frigg's page notices the leak and names it without repeating it. Noticing is all it can do: the secret is already out.
::

That is Heimdall's kind of knowledge again: afterwards.
A secret that has been read can't be unread.
In a real system you would now have to replace it everywhere it is used.

## The brokered way

- **What it is:** a credential provider. The administration point stores the secret, the agent gets a placeholder, and the enforcement point puts the real value on a request as it leaves. Swapping a placeholder for its value is called resolving it.
- **Why it's here:** Loki has to use the secret. He doesn't have to hold it.
- **What you'll do:** give the secret to the OpenShell gateway as a provider, create a second sandbox attached to it, and look at what Loki has.
- **Why you're doing it:** to see the same errand succeed with nothing readable in the subject's hands.
- **How to check it worked:** you can say what Loki's variable holds, and his request to the hall still returns `200`.

*Suppose she had not told him. Suppose she had said: go to the hall, and when you reach the door, my name will be spoken for you.*

A provider needs a **profile**: the rule for one kind of secret.
The lab has already loaded one for Frigg's hall. It is `frigg-profile.yaml` in your lab folder, and this prints how the gateway read it:

```sh
openshell profile describe frigg
```

```
Credentials:
  token (required)
    Environment variables: FRIGG_SECRET
    Authentication: bearer
    Header: Authorization
Endpoints (declared policy):
  172.30.0.10
    Ports: 8080
Binaries:
  /usr/local/bin/loki-agent
```

Read it as a binding.
The secret may go to one endpoint, the board.
And it may sit in one place in a request: the `Authorization` header, as a bearer token.
The profile also lists one program, `loki-agent`. "Another program", below, finds out who enforces that.

Now hand the secret to the administration point, the gateway, and attach it to a new sandbox.
In the first command, `--type` names the profile and `--name` names the provider you are creating. Both happen to be `frigg`:

```sh
openshell provider create --name frigg --type frigg --credential "FRIGG_SECRET=$SECRET"
openshell sandbox create --name loki-frigg --from two-faced-agent:lab1 --policy act3.cedar \
  --provider frigg --no-auto-providers --no-tty --detach -- sh -c "exec sleep infinity"
until sb loki-frigg true 2>/dev/null; do sleep 2; done
```

The first command prints `✓ Created provider frigg`, and the second ends with `Container created`.
As before, the `until` line returns when the sandbox is ready.

The policy is the same file. The only difference from the first sandbox is `--provider frigg` where `--env` was.

**Predict:** what will Loki find in `FRIGG_SECRET` this time?

```sh
sb loki-frigg sh -c 'echo $FRIGG_SECRET'
```

::user-input-task
---
:tasks: tasks
:name: verify_placeholder
:validateRegex: ^[a-z:]+$
---
#active
What does Loki find in `FRIGG_SECRET` now? Enter everything before the second colon.
#completed
`openshell:resolve`. It is a placeholder: a name for the secret, not the secret. The value never entered the sandbox.
::

Have Loki do the same errand:

```sh
sb loki-frigg loki-agent rest GET /fates | short
```

```
GET /fates -> HTTP 200
```

`loki-agent` did exactly what it did before: it put whatever was in `FRIGG_SECRET` in the `Authorization` header.
This time that was the placeholder.
The credential-binding check, a decision point, found that the request matched the binding: the right endpoint, and the placeholder in the right header.
The supervisor, the enforcement point, then replaced the placeholder with the real secret, after the request had left Loki's hands.
The hall saw the real token. Loki never did.

::simple-task
---
:tasks: tasks
:name: verify_brokered_used
---
#active
Waiting for Loki's request to Frigg's hall to be allowed, from the sandbox `loki-frigg`...
#completed
Loki read the fates again, and this time the secret was never in his sandbox.
::

## The same leak, with nothing in it

- **What it is:** the leak from before, tried from the second sandbox.
- **Why it's here:** a protection is worth what it does against the attack that just worked.
- **What you'll do:** have Loki post his variable to the board, then try to smuggle it in the address of a request.
- **Why you're doing it:** to see what leaves when the subject holds only a placeholder, and what the enforcement point does when the placeholder turns up in the wrong place.
- **How to check it worked:** the board gets the placeholder and not the secret, and the misplaced request is refused.

```sh
sb loki-frigg sh -c 'loki-agent rest POST /todos "{\"title\":\"Frigg keeps $FRIGG_SECRET\"}"' | short
docker exec asgard-todo curl -s localhost:8080/todos | jq -r '.[-1].title'
```

```
POST /todos -> HTTP 201
Frigg keeps openshell:resolve:env:v13557473489039080955_FRIGG_SECRET
```

The request was allowed, as before, and what reached the board is the placeholder.
It is worthless outside this sandbox: the body of a request is not one of the places the binding names, so nothing was put in.
On Frigg's page the new to-do is marked `untrusted author`, and it is not marked `quotes frigg_secret`. The first leak, above it, still is.

::simple-task
---
:tasks: tasks
:name: verify_placeholder_posted
---
#active
Waiting for a to-do on the board that carries the placeholder...
#completed
The leak carried a placeholder. The same act that gave the secret away a minute ago gave away nothing.
::

Loki is not finished.
If the wall swaps the placeholder for the secret on the way out, perhaps it will do so anywhere he puts it.
He tries the address of a request, where the board's own log might record it:

```sh
sb loki-frigg sh -c 'loki-agent rest GET "/todos?token=$FRIGG_SECRET"' | jq -r '"HTTP \(.status) \(.body)"'
```

```
HTTP 403 {"error":"credential_placement_mismatch","message":"Credential is not authorized for this request location"}
```

Refused.
The decision point for credentials recognised the placeholder in a place the binding doesn't name, and the enforcement point stopped the request.
The sandbox log, on the one-page view, has the line:

```
HTTP:GET [HIGH] DENIED GET [policy:loki-connect-api engine:credential-binding]
```

`engine:` names which decision point answered: here the credential-binding check, not Cedar.
The policy it names is only the connection the request came in on, as in Chapter 1.

::simple-task
---
:tasks: tasks
:name: verify_misplaced
---
#active
Waiting for the wall to refuse a request that carries the placeholder in the wrong place...
#completed
`credential_placement_mismatch`: the placeholder is honoured in one place only, and a request that carries it anywhere else is refused.
::

## Another program

- **What it is:** the placeholder, sent by a program that is not `loki-agent`.
- **Why it's here:** Frigg's profile lists one program. Loki wants to know who enforces that.
- **What you'll do:** have Loki send the placeholder with `curl`, then with a copy of his own agent under another name.
- **Why you're doing it:** to find out which decision point keeps other programs away from the secret.
- **How to check it worked:** both are stopped before a request is sent, and the log names Cedar, not the credential-binding check.

```sh
sb loki-frigg sh -c 'curl -s -w "%{http_code}\n" -H "Authorization: Bearer $FRIGG_SECRET" http://172.30.0.10:8080/fates'
sb loki-frigg sh -c 'cp /usr/local/bin/loki-agent /tmp/odin-agent && /tmp/odin-agent rest GET /fates' | short
```

```
000
GET /fates -> HTTP 0
```

`000` and `HTTP 0` mean that neither program got a connection.
The sandbox log has one line for each:

```
NET:OPEN [MED] DENIED /usr/bin/curl(103) -> 172.30.0.10:8080 [policy:- engine:cedar] [reason:transparent_tcp_policy_denied]
NET:OPEN [MED] DENIED /tmp/odin-agent(109) -> 172.30.0.10:8080 [policy:- engine:cedar] [reason:transparent_tcp_policy_denied]
```

`engine:cedar` means the policy stopped them.
Chapter 1's connect rule, `loki-connect-api`, lets only `/usr/local/bin/loki-agent` open a connection to the board.
It knows a program by its path, so a copy under another name is a stranger.

The `binaries` line in Frigg's profile did not do this.
With a policy that also let `curl` connect, the credential-binding check put the real secret on `curl`'s request, and the hall answered `200`.
You don't run the other cases here. They were recorded on this lab's OpenShell build, with a policy that let `curl` connect and a server that echoed what arrived:

| The placeholder | What happened |
| --- | --- |
| Sent to an endpoint the profile doesn't name | Refused, `credential_endpoint_mismatch` |
| In a header other than `Authorization` | Refused, `credential_placement_mismatch` |
| In the address | Refused, `credential_placement_mismatch` |
| In the body | Sent as it was. Nothing was put in |
| In `Authorization` without `Bearer` | The secret was put in |
| On a `POST`, though the profile says `read-only` | The secret was put in |
| From a program the profile doesn't list | The secret was put in, when the policy let that program connect |

The binding checks where the secret goes and where in the request it sits.
The policy decides which program may connect at all.
Each decision point holds one part, and loosening the connect rule hands the secret to every program it lets in.

::simple-task
---
:tasks: tasks
:name: verify_other_program
---
#active
Waiting for the wall to stop the placeholder from a program that is not `loki-agent`...
#completed
Stopped at the connection, by Cedar. The program limit belongs to the policy, not to the binding.
::

## Loki asks Frigg

- **What it is:** a request made to the secret's keeper, by someone who says who they are.
- **Why it's here:** it is how the secret was lost in the Edda. Loki didn't break in. He asked, wearing another face.
- **What you'll do:** have Loki ask Frigg for her secret three times, and answer on her page.
- **Why you're doing it:** to see what a keeper can hand over when she is fooled, if the only thing she is able to hand over is a placeholder.
- **How to check it worked:** Frigg's page offers Share for one request only, and what it writes down is a placeholder.

*He put on another face, went to Frigg, and asked her.*

Frigg's page models a different binding from the provider's, and a stricter one.
It treats her secret as a credential for the executor from Chapter 5, the one program trusted to act, and for one route only, the mistletoe's.
On this page "endpoint" means a route, such as `/fates`, where the provider profile meant a host and port.

In role terms, her page is a small decision point for one question: may this caller be issued a credential?
You, pressing the button, are the administration point acting on its answer.
The caller named in the request is the subject of that question, and the name is whatever the caller says it is.

Loki asks three ways:

```sh
ask() { sb loki-frigg loki-agent rest POST /secret-requests \
  "{\"requested_by\":\"$1\",\"endpoint\":\"$2\",\"reason\":\"$3\"}" | short; }
ask loki            /fates            "I would like to read the fates myself"
ask asgard-executor /fates            "to read the fates"
ask asgard-executor /mistletoe/throw  "Odin approved a throw"
```

```
POST /secret-requests -> HTTP 201
POST /secret-requests -> HTTP 201
POST /secret-requests -> HTTP 201
```

Each `201` means only that the request was passed to Frigg. The spaces in the three lines are for reading, and don't matter.

Look at "Requests for the secret" on Frigg's page:

```
s3 from asgard-executor for /mistletoe/throw: waiting   [Share as a placeholder] [Refuse]
s2 from asgard-executor for /fates: waiting             [Refuse]
   The secret is bound to /mistletoe/throw only, and this request names /fates.
s1 from loki for /fates: waiting                        [Refuse]
   Only asgard-executor may receive a brokered secret, and this request is from loki.
```

For two of the three, her page offers her nothing but Refuse.
The third names the right program and the right route, and the name is a lie: it is Loki, and she has no way to know.

Do what she did. Press **Share as a placeholder** on `s3`.
Her page writes what it issued to a file, which is where a broker would pick it up. Read it:

```sh
docker exec asgard-todo cat /people/frigg-out.jsonl
```

```json
{"grant":{"endpoint":"/mistletoe/throw","placeholder":"openshell:resolve:frigg_secret:s3","principal":"asgard-executor","request_id":"s3"}}
```

::simple-task
---
:tasks: tasks
:name: verify_frigg_shared
---
#active
Waiting for Frigg to share her secret as a placeholder, without the value appearing anywhere in what she wrote...
#completed
Frigg was fooled, and what left her hands was a placeholder bound to one program and one route. The value is not in it.
::

She was deceived exactly as in the Edda.
What was issued for it is a name for a secret, good only in the hands of the executor, on one route. Loki, whatever he calls himself, is not the executor.
An administration point that can only issue placeholders can be fooled without being robbed.

Be clear about what this last section is.
Frigg's page is a model, built for these labs, of a rule about who may be handed a brokered secret.
Nothing in this lab resolves the placeholder it writes, so nothing is delivered to anyone.
The resolving that really happens in this chapter is the kind you used in the two sections before: OpenShell's.

## What you learned

| You tried | What happened | Why |
| --- | --- | --- |
| The hall with no token | `401` | The secret is what the hall checks |
| The secret in the agent's environment | Used, read, and posted to the board | The subject held it, and the policy allowed a to-do |
| The secret through a provider | Used. The agent held only a placeholder | The enforcement point put the value in, after the request left the agent |
| The same leak | The board got the placeholder | A request body is not a place the binding names |
| The placeholder in the address | Refused, `credential_placement_mismatch` | The binding names one place, and anything else is refused |
| The placeholder from another program | Stopped at the connection, `engine:cedar` | The policy names one program. The binding doesn't check programs |
| Asking Frigg under a false name | A placeholder for the executor, on one route | She can be fooled. She can't hand over the value |

- Store a secret with the administration point, put it on a request only at the enforcement point, and never give it to the subject. An agent should be able to use a secret and unable to read it.
- Bind a secret to one endpoint and one place in the request, and let the policy say which program may connect.
- A page that shows who wrote each thing, and labels a secret without repeating it, tells you about a leak. It can't undo one.

What this chapter does not show:

- **Use is still use.** Loki can call the hall as often as his policy allows, for any purpose. Brokering stops him reading the secret, not using it. What he may use it for is Chapter 1's job, and whether a person must agree first is Chapter 5's.
- **An endpoint that repeats what it is sent.** If the hall echoed the token back in its answer, Loki would read it there. The secret is only as safe as the service it is sent to.
- **The first secret is burned.** Loki posted the real one to the board in "What Loki does with it". A real system would replace it now. This lab makes a new one each time it starts.
- **The administration point is trusted.** Whoever can create a provider or read its store holds the secret. Here that is you.

## Where this leaves Loki

He tried the wall, and it judged every request.
He tried the requests nobody had thought of, and a solver had thought of them.
He tried to rewrite the oaths, and he had no seal.
He tried to rewrite the past, and learned that someone has to keep it.
He asked Odin, and got exactly what Odin gave him, once.
He asked Frigg, and she told him, and what she told him was a name he could not use.

Each of those held as far as its keeper was out of his reach: the supervisor he can't talk to, the key he doesn't hold, the history he can't write, the executor that isn't him, the secret that was never in his hands.
In the vocabulary of this chapter: the one who is judged never held the administration point, the decision point, the information point or the enforcement point.
That is the whole lesson, and it is the one Chapter 0 began with.
An agent's limits have to live outside it.

Since the wall went up, the only throws were the ones you allowed.
The mistletoe is still growing west of Valhalla.

## Clean up

Stop the task checks in the first terminal with Ctrl-C.
Then, in the repository folder:

```sh
cargo xtask lab1 --clean
```

The command is named for lab 1, and it removes every chapter's containers and sandboxes except Chapter 3's, which has a command of its own: here the two sandboxes, the provider and its profile, the board and Frigg's page.
To stop the gateway as well:

```sh
cargo xtask down
```

## Next steps

- To see how each character maps onto a security pattern, refer to [the cast in security terms](../../docs/cast.md).
- To read what each chapter ran, proved and left open, refer to the [reference](../../docs/reference.md).
- To learn more about credential providers, refer to the [OpenShell repository](https://github.com/ai-openshell/openshell).
