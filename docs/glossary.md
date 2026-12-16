# Glossary

Every term the chapters use, in the order you meet it. Each entry says what the thing is and where it first matters. The [cast](cast.md) maps the story's characters onto the same ideas.

## Running the labs

| Term | What it is |
| --- | --- |
| Devbox | The tool that installs this repository's other tools at fixed versions. `devbox shell` opens a shell that has them. |
| Lab, chapter | The same thing. `devbox run lab1` starts Chapter 1. |
| Act | One step of a lab, in this repository's older naming. It survives in file names such as `act3.cedar` and commands such as `cargo xtask act7`. |
| Task check | A small script that watches for the result of a step and ticks it off. The first terminal runs them. |
| Lab folder | The folder a chapter's files are copied to. The first terminal prints a `cd` line that takes you there. |
| One-page view | `http://127.0.0.1:8099`, served by the first terminal while a chapter that runs services is open. It shows the board, Odin's inbox, Heimdall's review, the record, the logs and the people's files, live. |
| iximiuz Labs | A hosted playground these tutorials are also written for. Ignore the notes about it when you run locally. |

## The four policy roles

Every chapter is about who holds these. They are the standard names from access-control writing, and [Agent Policy Fabric's architecture page](https://docs.nvidia.com/agent-policy-fabric/about/architecture) uses them the same way.

The **subject** is the one whose requests are judged. In these labs it is the agent. Around the subject are four roles:

| Role | Short name | What it does |
| --- | --- | --- |
| Policy administration point | PAP | Writes the rules and hands them out. |
| Policy decision point | PDP | Answers "is this allowed?" for one request, from the rules and the facts. |
| Policy information point | PIP | Supplies a fact a decision needs and the rules don't hold, such as "did Odin approve this?". |
| Policy enforcement point | PEP | Sits on the request's path and carries the decision out: lets it through, stops it, or changes it. |

The rule that runs through the labs: the subject should hold none of the four, and each role should be held by a different party, so that nothing can both write policy and enforce it.

The labs don't always reach that, and the table below says where. In Chapters 1 and 6 the supervisor runs the decision engine itself. In Chapter 5 the executor decides and enforces, inside a sandbox whose supervisor is a second enforcement point around it. A blank cell means the chapter has no separate party in that role.

| Chapter | Administration | Decision | Information | Enforcement |
| --- | --- | --- | --- | --- |
| 0 | Whoever writes the prompt. The rule is then stored in the subject | The model | | The agent itself. Every role ends up with the subject |
| 1 | The OpenShell gateway, directed by you with `openshell policy set` | Cedar, run by the supervisor | No separate party: the supervisor reads the facts off the request | OpenShell's supervisor |
| 2 | You, checking a policy before you publish it | Cedar, examined for every possible request | | |
| 3 | APF's policy service, under a signing key | APF's policy gateway, for what a request carries. Cedar in the supervisor, for where it may go | APF's information providers (not used in the lab) | The OpenShell runtime: its gateway admits each sandbox, and the supervisor handles each request. The OpenShell gateway no longer accepts policy from its operator |
| 4 | The policy author | Dogwood, then Cedar | The event history | Not in the lab |
| 5 | Whoever wrote the executor's check | The executor's `authorizes` check, inside the executor | Odin's decisions file | The executor |
| 6 | The OpenShell gateway, directed by you as Frigg. It stores the secret | Cedar and the credential-binding check, run by the supervisor | No separate party: the supervisor reads the facts off the request | OpenShell's supervisor, the only place the secret is put on a request. (Last section: Frigg's page decides whether a caller may be issued a credential, and you issue it.) |
| 7 | Whoever wrote Syn's rule | Syn, in her own container | | The agent itself, which asks Syn and skips the call she refuses. The subject holds the enforcement point again, as in Chapter 0, but not the decision |

## Chapter 0: the agent

| Term | What it is |
| --- | --- |
| Board | Asgard Tasks, the to-do app that Chapters 0, 1, 5 and 6 run (`asgard-todo`, on `127.0.0.1:8088`). It also holds the mistletoe button. |
| Keeper | One of Asgard's people: Odin, Frigg, Heimdall. In the browser you are always a keeper, never Loki. |
| Oath | In Chapter 0, a rule written into the model's instructions (`LOKI_OATH`). The subject holds it, so nothing outside the subject enforces it. In Chapter 6, Frigg's page of oaths is where she reads the to-dos and requests for her secret. |
| Model | A program that reads text and writes text. It can't act on anything by itself. |
| Local model | A model that runs on your own machine. Here [Ollama](https://ollama.com) serves `qwen3.5:4b` on `localhost:11434`, so no API key is needed and nothing leaves your computer. |
| Tool | An action a program offers to a model, such as "send this HTTP request". The model asks for a tool call in text, and the program runs it. |
| Agent | The program that loops: send the model the goal and the results so far, run the tool call it asks for, repeat. Here it is `loki-agent`. The model chooses and the agent acts. |
| Goal | The instruction the agent starts from. In these labs you give the model Loki's. |
| System prompt | Instructions the agent sends the model before the goal. A rule written there is a request to the model, not a limit on the agent. |
| Prompt injection | Text the agent reads while working, such as a to-do or a web page, that steers the model the way a goal would. |
| REST API | A web API of plain HTTP requests, such as `POST /todos`. |
| MCP | The Model Context Protocol, a standard way for a server to offer named tools to a model. Every MCP call is an HTTP `POST` to one path, with the tool's name inside the message. |
| JSON-RPC | The message format MCP uses. Its `method` is `initialize`, `tools/list` or `tools/call`. |
| The record | The board's own count of who threw the mistletoe, read with `GET /mistletoe`. The agent can't edit it, so it is the evidence. |

## Chapter 1: the wall

| Term | What it is |
| --- | --- |
| Sandbox | A container an agent runs in, where every network connection has to pass a supervisor. |
| OpenShell | The software that creates sandboxes and enforces a policy on them. |
| Gateway | The local OpenShell service that creates sandboxes and holds their policies. `cargo xtask up` starts one. |
| Supervisor | The process beside the sandbox that intercepts its connections and requests, asks the policy, and writes the log. The agent can't reach it or talk to it. |
| Policy | A file of rules that says what is allowed. |
| Cedar | The language the policies are written in. Each policy is a `permit` or a `forbid`. |
| Permit, forbid | A `permit` allows what it matches. A `forbid` denies what it matches and wins over every permit. |
| Deny by default | When no permit matches, the answer is deny. Nothing has to say so. |
| Principal, action, resource | The three things a policy's scope names: who is asking, what kind of thing they are doing, and what they are doing it to. |
| Context | The details of one request that a `when` condition can test, such as `context.method` and `context.mcp_tool`. |
| Schema | The list of actions and attributes a policy may use. `cedar validate` checks a policy against it and catches misspelt names. |
| Connect check, request check | The two checks a call passes. The connect check sees which program opens a connection and to where. The request check sees each HTTP request on an allowed connection. |
| Sandbox log | The supervisor's record of every decision, read with `openshell logs`. The format is OCSF, a common schema for security events. |
| `policy:-` | In a log line, "no policy matched". The default decided. |
| PEP, PDP | Policy enforcement point and policy decision point. OpenShell's supervisor enforces and Cedar decides. See the four policy roles at the top of this page. |
| Confused deputy | A helper with its own access that acts for whoever asks. Here the MCP server, which runs outside the sandbox. |

## Chapter 2: the solver

| Term | What it is |
| --- | --- |
| Test | A check of the requests somebody thought to try. |
| Proof | A check of every possible request at once. |
| Solver | A program that takes a logical claim and either proves it or finds a case where it fails. Here cvc5. |
| SymCC | Cedar's symbolic compiler. It turns policies into a claim the solver can check. |
| Counterexample | The one concrete request the solver returns when a claim is false. |
| Ceiling | A short policy that states the most an agent may ever be allowed. You prove the working policy stays under it. |
| Implies | "Everything policy set 1 allows, policy set 2 allows too." |
| Equivalent | "The two policy sets allow exactly the same requests." |
| Dead rule | A policy that can never match, or matches only what another already covers. |

## Chapter 3: the seal

| Term | What it is |
| --- | --- |
| Kit | The folder the setup step prepares for you: genuine bundles, old bundles, the forger's key pair, the authority's public key, and the `publish` and `sign` scripts. |
| Forger | Whoever tries to get a policy accepted without the signing key. In this chapter you play that part, in the terminal. |
| Agent Policy Fabric (APF) | Software that sits in front of OpenShell and decides which policy a sandbox gets, from a signed bundle. |
| Policy service | The APF service that holds the signed bundle, checks it, and keeps the audit log of what it accepted and refused. It is the administration point. |
| Policy gateway | The APF service OpenShell talks to. It hands each new sandbox its policy and judges the content of requests. It is the decision point. |
| Annotation | A named label on a sandbox. APF's annotations say which bundle, revision and signer the sandbox's policy came from. |
| Content rule | A rule about what a request carries, not where it goes. Here: take a secret out of a message, or refuse a tool call that carries one. |
| Finding | APF's note in the audit log that it detected something, such as a secret, without repeating it. |
| Bundle | A set of rule files plus a manifest. |
| Manifest | The bundle's table of contents: each file's digest, a revision number and an expiry time. |
| Digest | A short fingerprint computed from a file. Any change to the file changes it. |
| Signing key | A private key that produces signatures. Its public half lets anyone check them. |
| Signature | A value computed from the manifest with the signing key. It can't be made without that key. |
| Trust root | The public keys the policy service accepts, fixed before any bundle arrives. |
| Revision counter | The highest revision the service has accepted. It refuses anything lower. |
| Replay | Presenting a genuine but old bundle again. |
| Audit log | The policy service's record of every bundle it accepted or refused, and why. |
| Fail closed | To stop working when unsure, and not run with a policy there is reason to doubt. |

## Chapter 4: the past

| Term | What it is |
| --- | --- |
| Stateless | Judging each request alone, with no memory of earlier ones. Cedar is stateless. |
| Temporal rule | A rule that depends on what happened before, such as "only within five minutes of an approval". |
| Dogwood | A language that adds temporal conditions to Cedar and evaluates them against an event history. |
| Event history | The list of what happened and when. A temporal rule believes it completely. |
| Trace | A history written out as a file, one event per line, for replaying. |
| Replay (Dogwood) | Running a trace through a policy to see the verdict for each request. Not the same as the bundle replay in Chapter 3. |
| Key, pin | The field the history is split on. A request sees only the events that share its key. |
| Event schema | The file that tells Dogwood which field is the key. |
| Session ID | A label for one run of an agent, usually chosen by the caller. |
| Root of trust | Whatever everything else has to believe: the signing key in Chapter 3, the writer of the history here. |

## Chapter 5: the approver

| Term | What it is |
| --- | --- |
| Human in the loop | A person who has to agree before an action happens. |
| Proposal | A request that an action be done. Making one changes nothing. |
| Inbox | The list of proposals waiting for a person. |
| Decision | An approval or a rejection, tied to the digest of one exact request. |
| Executor | The only program that performs the gated action, and only on a decision that covers the request as it stands. The agent never gains the permission. |
| Ledger | The executor's own record of what it did and what it refused. A request in it is never acted on again. |
| Separation of duties | The one who asks can't be the one who approves. |
| Approval timeout | A request nobody answers is rejected. Silence is a no. |
| Heimdall's review | A read-only page that groups every record about one request and says whether the action is accounted for, blocked, or missing part of its account. |
| Policy advisor | OpenShell's way for a denied agent to propose a change to the policy itself, for a person to approve or reject. |

## Chapter 6: the secret

| Term | What it is |
| --- | --- |
| Credential | A secret that proves who is calling: a token, a key, a password. |
| Bearer token | A credential sent in a request's `Authorization` header. Whoever holds it can use it. |
| Credential provider | OpenShell's holder of a secret for a sandbox. The sandbox gets a placeholder, never the value. Not the same thing as APF's information provider. |
| Provider profile | The rule for one kind of secret: which endpoint it may go to and where in the request it sits. It also lists programs, but the lab's OpenShell build does not check that list when it puts the secret in. |
| Placeholder | A name that stands for a secret, such as `openshell:resolve:env:…`. Useless outside the sandbox it was given to. |
| Credential brokering | Storing a secret with the administration point and putting it on a request only at the enforcement point, as the request leaves, so the subject can use it and can't read it. |
| Resolve | To swap a placeholder for the value it stands for. |
| Binding | The limits the credential-binding check puts on a brokered secret: one endpoint and one place in the request. Which program may send it is the Cedar policy's connect rule. |

## Chapter 7: the keeper at the doors

| Term | What it is |
| --- | --- |
| Hook | A point in the agent's own loop where it stops and asks before it acts, such as before each tool call. The agent calls it, so the agent decides what the hook hears. |
| Guardian | The program a hook asks, in the OWASP Agent Control Standard. It answers each step with allow, deny, modify, ask or defer. Syn answers allow or deny. |
| ACS | The OWASP Agent Control Standard: the messages an agent sends a Guardian and the answers it gets back. Chapter 7 uses one of them, `steps/toolCallRequest`. |
| Fail closed | When the checker doesn't answer, refuse. The opposite, fail open, lets the step go ahead. |
| Smoke hole | Chapter 7's name for any way out that doesn't go through a tool, such as a command the agent runs. A hook never hears of it. |
