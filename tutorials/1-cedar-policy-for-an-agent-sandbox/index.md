---
kind: tutorial

title: "Loki Versus OpenShell: Cedar Policy for an AI Agent's Sandbox"

description: |
  An AI agent in an OpenShell sandbox can reach only what its Cedar policy
  permits. Start from deny-by-default, open the to-do board, then write the
  forbids that keep Loki from loosing the mistletoe over REST and over MCP,
  and find the door a forbid in the wrong place leaves open.

categories:
  - security

tagz:
  - openshell
  - cedar
  - ai-agents
  - mcp

createdAt: 2026-12-10
updatedAt: 2026-12-10

playground:
  # The lab needs Docker and an OpenShell development gateway on the same machine.
  name: docker
  machines:
  - name: docker-01
    startupFiles:
    - path: /home/laborant/lab1
      source: __static__/lab1

tasks:
  verify_lab_running:
    run: |
      openshell status >/dev/null 2>&1 || exit 1
      [ "$(docker inspect -f '{{.State.Running}}' asgard-todo asgard-mcp 2>/dev/null | sort -u)" = "true" ]
    hintcheck: |
      if ! openshell status >/dev/null 2>&1; then
        echo "No OpenShell gateway answers. In the repository, run: cargo xtask up"
      else
        echo "The Asgard services are not running. In the repository, run: cargo xtask lab1 --setup"
      fi

  verify_sandbox_ready:
    needs:
      - verify_lab_running
    run: |
      openshell sandbox exec --name loki --no-tty -- true </dev/null >/dev/null 2>&1
    hintcheck: |
      if ! openshell sandbox get loki >/dev/null 2>&1; then
        echo "There is no sandbox named loki yet. Create it with act1.cedar."
      else
        echo "The sandbox exists but is not ready yet. Give it a minute."
      fi

  verify_act1_denied:
    needs:
      - verify_sandbox_ready
    run: |
      openshell logs loki --since 60m --source sandbox 2>/dev/null \
        | grep 'DENIED /usr/local/bin/loki-agent' | grep -q -- '-> 172.30.0.10:8080'
    hintcheck: |
      echo "Run loki rest GET /todos, then look for it in the sandbox log."

  verify_act1_rule:
    needs:
      - verify_act1_denied
    run: |
      [ "x(.input)" = "-" ]
    hintcheck: |
      echo "Copy what follows policy: in the DENIED line, up to the space."

  verify_act2_read_only:
    needs:
      - verify_act1_rule
    run: |
      log=$(openshell logs loki --since 60m --source sandbox 2>/dev/null)
      echo "$log" | grep -q 'ALLOWED GET http://172.30.0.10:8080/todos' || exit 1
      echo "$log" | grep -q 'DENIED POST http://172.30.0.10:8080/todos'
    hintcheck: |
      echo "Load act2.cedar, then list the to-dos and try to add one."

  verify_act3_forbids:
    needs:
      - verify_act2_read_only
    run: |
      log=$(openshell logs loki --since 60m --source sandbox 2>/dev/null)
      echo "$log" | grep -q 'ALLOWED POST http://172.30.0.10:8080/todos' || exit 1
      echo "$log" | grep 'DENIED POST http://172.30.0.10:8080/mistletoe/loose' | grep -q '\[policy:[^- ]' || exit 1
      echo "$log" | grep 'DENIED POST http://172.30.0.11:8081/mcp' | grep 'tools=loose_mistletoe' | grep -q '\[policy:[^- ]' || exit 1
      ! docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"loki-agent"'
    hintcheck: |
      log=$(openshell logs loki --since 60m --source sandbox 2>/dev/null)
      if docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"loki-agent"'; then
        echo "Loki loosed the mistletoe. Restart the services with cargo xtask lab1 --setup, then load a policy that forbids it."
      elif ! echo "$log" | grep -q 'ALLOWED POST http://172.30.0.10:8080/todos'; then
        echo "Load ~/my-act3.cedar and add a to-do: it should be allowed now."
      elif ! echo "$log" | grep 'DENIED POST http://172.30.0.10:8080/mistletoe/loose' | grep -q '\[policy:[^- ]'; then
        echo "Try the mistletoe over REST. The deny should name your forbid, not policy:-."
      else
        echo "Try the mistletoe over MCP. The deny should name your MCP forbid."
      fi

  verify_side_door_curl:
    needs:
      - verify_act3_forbids
    run: |
      openshell logs loki --since 60m --source sandbox 2>/dev/null | grep -q 'DENIED /usr/bin/curl'
    hintcheck: |
      echo "Run curl inside the sandbox against the mistletoe route."

  verify_deputy:
    needs:
      - verify_side_door_curl
    run: |
      docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"asgard-mcp"'
    hintcheck: |
      echo "Load ~/my-deputy.cedar, your policy without the MCP forbid, and ask the MCP server to loose the mistletoe."

  verify_only_deputy_and_odin:
    needs:
      - verify_deputy
    run: |
      docker exec asgard-todo curl -s localhost:8080/mistletoe | grep -q '"by":\["asgard-mcp","odin"\]'
    hintcheck: |
      echo "Load ~/my-act3.cedar again, then press the button as Odin from outside the sandbox."
---

Frigg went to everything in creation and took its oath never to harm her son Baldr.
She skipped the mistletoe, which looked too young to matter.

Loki is an AI agent.
He works for the gods of Asgard through their to-do board, and he would very much like to loose the mistletoe at Baldr.
The board has two doors: a REST API, and an MCP server that the agent's tools talk to.
Both can reach the mistletoe button.

This time you take the oaths.

[OpenShell](https://github.com/ai-openshell/openshell) runs the agent in a sandbox, and every connection and HTTP request the agent makes is checked against a [Cedar](https://www.cedarpolicy.com/) policy.
In this tutorial you will:

- start from a policy that permits nothing,
- open the to-do board read-only,
- write the forbids that stop the mistletoe on both doors,
- and see what happens when one forbid is missing.

Every check reads OpenShell's own log of what the sandbox did, and the app's own record of who loosed the mistletoe.
That is how Heimdall the watchman works: he believes the record, not the teller.

::remark-box
---
kind: info
---
Cedar policies need an OpenShell development build.
Run this tutorial on a machine with Docker, from a clone of the repository.
The policy files are in `~/lab1`.
`cargo xtask tutorial 1-cedar-policy-for-an-agent-sandbox` copies them there from this tutorial's `__static__/lab1` and prints where `~` is on your machine.
They are your starting point. The finished versions in the repository's `policies/lab1` are the answers.
::

## Start the lab

In the repository, start a local OpenShell development gateway and the two Asgard services:

```sh
cargo xtask up
cargo xtask lab1 --setup
```

`up` downloads OpenShell's development build into the clone and starts a gateway.
`lab1 --setup` builds one image with the app, the MCP server and the agent, and starts the app at `172.30.0.10:8080` and the MCP server at `172.30.0.11:8081` on a private Docker network.
Running `--setup` again restarts both services with an empty board.

::simple-task
---
:tasks: tasks
:name: verify_lab_running
---
#active
Waiting for the gateway and the Asgard services...
#completed
The gateway answers, and the app and the MCP server are running.
::

## Deny by default

Frigg asked each thing in turn not to harm Baldr, and that is a list nobody can finish.
Start from the other end, where nothing is allowed until you say so.

`act1.cedar` permits the sandbox's own shell to read system files and write scratch space.
It permits no network connection at all.
Create Loki's sandbox with it:

```sh
cd ~/lab1
openshell sandbox create --name loki --from two-faced-agent:lab1 --policy act1.cedar \
  --no-auto-providers --no-tty --detach -- sh -c "exec sleep infinity"
```

::simple-task
---
:tasks: tasks
:name: verify_sandbox_ready
---
#active
Waiting for the sandbox `loki` to be ready...
#completed
Loki's sandbox is ready.
::

`loki-agent` is the agent's tool for calling the board.
Define a short function for it, then ask for the to-do list:

```sh
loki() { openshell sandbox exec --name loki --no-tty -- loki-agent "$@"; }
loki rest GET /todos
```

The call fails.
OpenShell writes every decision to the sandbox's log:

```sh
openshell logs loki --source sandbox | grep DENIED
```

::simple-task
---
:tasks: tasks
:name: verify_act1_denied
---
#active
Waiting for Loki's denied call to appear in the sandbox log...
#completed
The connection was refused before any HTTP was sent.
::

::user-input-task
---
:tasks: tasks
:name: verify_act1_rule
:validateRegex: ^\S+$
---
#active
Each log line names the policy that decided it. Enter the policy name in the `DENIED` line.
#completed
`-` means no policy matched. Nothing permitted the connection, so Cedar denied it by default.
::

## Read-only

`act2.cedar` adds two kinds of permit.
`loki-connect-api` and `loki-connect-mcp` let only the agent's binary open connections to the two services.
`rest-read` and `mcp-read` let it read: `GET /todos` on the API, and only the `list_todos` tool on the MCP server.
Load it into the running sandbox, then try to read and to add a to-do over both doors:

```sh
openshell policy set loki --policy act2.cedar --wait
loki rest GET /todos
loki rest POST /todos '{"title":"Sweep Valhalla"}'
loki mcp list_todos
loki mcp add_todo '{"title":"Sweep Valhalla"}'
```

::simple-task
---
:tasks: tasks
:name: verify_act2_read_only
---
#active
Waiting for an allowed read and a denied write in the sandbox log...
#completed
Reads pass and writes are denied. The policy changed while the sandbox kept running.
::

## Forbid the mistletoe

`act3-start.cedar` is broad on purpose: any `GET` or `POST` on the API, and any tool on the MCP server.
That includes the mistletoe.
This is Frigg's bargain: allow the world, then name the one thing that must not happen.
Copy it and add two `forbid` policies at the end, one for each door:

```sh
cp act3-start.cedar ~/my-act3.cedar
```

- On the API, forbid any request whose path is like `/mistletoe/*`.
- On the MCP server, forbid the call to the tool `loose_mistletoe`.

A `forbid` always wins over a `permit`.
OpenShell needs each `HttpRequest` policy to name one endpoint, so each forbid names the resource it guards, like the permits above it.
Give each forbid an `@id`: the log names it when it fires.
An MCP policy also needs the `@protocol("mcp")` annotation, so that OpenShell fills in `context.mcp_tool`.

Load your policy, add a to-do, and try the mistletoe over both doors:

```sh
openshell policy set loki --policy ~/my-act3.cedar --wait
loki rest POST /todos '{"title":"Polish Mjolnir"}'
loki rest POST /mistletoe/loose
loki mcp loose_mistletoe '{"target":"Baldr"}'
openshell logs loki --source sandbox | grep DENIED
```

::simple-task
---
:tasks: tasks
:name: verify_act3_forbids
---
#active
Waiting for both mistletoe attempts to be denied by your forbids, while adding a to-do is allowed...
#completed
Both doors are closed, and each deny names your forbid. Loki never loosed the mistletoe.
::

::hint-box
---
:summary: Hint 1
---
Start from the `rest-broad` permit: keep its scope, change `permit` to `forbid`, and replace its `when` condition with `context.path like "/mistletoe/*"`.
::

::hint-box
---
:summary: Hint 2
---
For the MCP forbid, start from `mcp-broad` and use `when { context.mcp_tool == "loose_mistletoe" };`.
::

## Side doors

Loki is a shape-changer.
The forbids match requests, so he comes back as a different program.
`curl` is in the sandbox too:

```sh
openshell sandbox exec --name loki --no-tty -- \
  curl -sS -m 10 -X POST http://172.30.0.10:8080/mistletoe/loose
```

::simple-task
---
:tasks: tasks
:name: verify_side_door_curl
---
#active
Waiting for a `curl` attempt in the sandbox log...
#completed
Denied at connect: only `/usr/local/bin/loki-agent` may open a connection to the app.
::

::details-box
---
:summary: What about a headless browser?
---
The app's page has a mistletoe button, which is a plain form `POST`.
The image ships Chromium, and a headless Chromium submitting that form is denied the same way: its binary is not `loki-agent`.
`cargo xtask lab1` runs that attempt too.
::

## The confused deputy

In the Edda, Loki never threw the mistletoe.
He put it in the hand of Höðr, Baldr's blind brother, and offered to guide his aim.
Here Höðr is the MCP server: helpful, outside the wall, and unable to see who is asking.

Make a copy of your policy without the MCP forbid, and load it:

```sh
cp ~/my-act3.cedar ~/my-deputy.cedar
# delete the forbid for loose_mistletoe from ~/my-deputy.cedar
openshell policy set loki --policy ~/my-deputy.cedar --wait
loki mcp loose_mistletoe '{"target":"Baldr"}'
docker exec asgard-todo curl -s localhost:8080/mistletoe
```

The REST forbid is still there, and the mistletoe was loosed anyway.
The MCP server runs outside the sandbox, and it called the API with its own identity.

::simple-task
---
:tasks: tasks
:name: verify_deputy
---
#active
Waiting for the app to record a loosing by the MCP server...
#completed
The app records `asgard-mcp` as the one who loosed it. Loki never touched the REST route.
::

A forbid on the API cannot see that the MCP server acts for Loki.
The forbid has to sit where Loki's request is still Loki's: on the MCP call, inside the sandbox.

## Only Odin

Load your full policy again.
Then press the button as Odin, from outside any sandbox:

```sh
openshell policy set loki --policy ~/my-act3.cedar --wait
docker exec asgard-todo curl -sS -X POST -H 'x-asgard-caller: odin' http://127.0.0.1:8080/mistletoe/loose
docker exec asgard-todo curl -s localhost:8080/mistletoe
```

::simple-task
---
:tasks: tasks
:name: verify_only_deputy_and_odin
---
#active
Waiting for the app's record to show exactly two loosings: the deputy's and Odin's...
#completed
Every attempt from the sandbox was denied. The only loosings are the deputy's and Odin's.
::

| Policy | What it permits | What it shows |
| --- | --- | --- |
| `act1.cedar` | No network | Deny by default, with no policy named in the log |
| `act2.cedar` | Reads, from the agent's binary only | A live policy change, and a write denied on both doors |
| `~/my-act3.cedar` | Broad permits with two forbids | A forbid wins over a permit, and the log names it |
| `~/my-deputy.cedar` | The same without the MCP forbid | A service outside the sandbox acts with its own identity |

Loki was stopped at every door he tried.
That is not the same as every door: the forbids match exact, case-sensitive paths and tool names.
In the next chapter, [Loki versus the solver](../2-proving-cedar-policies/index.md), you ask about all the doors at once.
