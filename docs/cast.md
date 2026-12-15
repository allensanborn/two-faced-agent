# The cast in security terms

Every character in the [story](../README.md) stands for something you will find in a threat model or an authorization design. This page gives each one its name in security documentation, where it lives in this repository, and how Loki goes after it.

The OWASP identifiers are from the OWASP Top 10 for Agentic Applications (ASI01 to ASI10). They are this repository's own reading of which entry fits, not OWASP's.

| Character | Archetype | The pattern, as security documents name it | In this repository | How Loki attacks it |
| --- | --- | --- | --- | --- |
| **Loki** | Untrusted agent | The principal whose requests are judged. In Lampson's confinement problem he is the confined program: something you run on your data without trusting it. | `loki-agent`, inside the sandbox | He is the attack. Rogue Agents (ASI10) |
| **The wall** | Enforcement and decision | A policy enforcement point (PEP) asks on every request, and a policy decision point (PDP) answers. Lampson calls it the supervisor, which has to be trusted because it can't be confined. | OpenShell's supervisor and proxy enforce. Cedar decides. | A request it parses differently from the app behind it: another binary, another letter case, an undeclared MCP path |
| **Frigg** | Policy author, and secret holder | She writes the rules, so her blind spot becomes the policy's. Her secret follows credential brokering: the agent gets a placeholder, never the value. | The Cedar policies you write. `frigg::Oaths` in `asgard-core` | He posts to her to-do feed, which is untrusted input. Agent Goal Hijack (ASI01) and Human-Agent Trust Exploitation (ASI09) |
| **Odin** | Human approver | Retained decision authority: a person outside the agent decides, and can be held to it. The requester can't approve its own request, which is separation of duties. | The `Inbox` in `asgard-core`. `authorizes()` in `asgard-executor` | He asks nicely, with a proposal that reads well. ASI09 |
| **Heimdall** | Audit log | The flight recorder: which action ran, under whose authority, and whether the record is whole. It lives outside the agent, because an agent's account of itself is not evidence. | The sandbox's OCSF log, APF's audit log, `heimdall::Review` | He reports success he didn't have. The record is how you find out |
| **Höðr** | Confused deputy | A service with its own authority that acts for whoever asks. Lampson's transitivity rule says anything a confined program calls must be confined too, or trusted. | `asgard-mcp`, which runs outside the sandbox | He asks Höðr to do what he may not. Tool Misuse (ASI02), Identity & Privilege Abuse (ASI03) |
| **The Norns** | Event history | A policy information point (PIP): it supplies facts the decision needs and can't hold, here the past. Whoever writes the history is trusted by every rule that reads it. | The event traces Dogwood replays | He writes an approval into the past. Memory & Context Poisoning (ASI06) |
| **The seal** | Trust root | The signing key that says who may publish policy. The checks around it are integrity, signature, trusted signer, replay and expiry. | `lab3-signer`, and APF's policy service | Six forgeries without the key. Agentic Supply Chain Vulnerabilities (ASI04) |
| **Baldr** | Protected asset | The thing the policy exists to keep from harm. It takes no part in its own defence. | The app's mistletoe counter | Everything above |
| **The mistletoe** | The unlisted case | The action the rule-writer didn't think to forbid. Lampson warned that no rigorous method finds every channel in a system of any size. | `POST /mistletoe/throw` and the `throw_mistletoe` tool | He looks for the next one, and Chapter 2 asks a solver to look first |

## The four policy roles

Access-control writing names four roles, and the chapters use the names throughout: the policy administration point (PAP) writes the rules and hands them out, the policy decision point (PDP) answers for one request, the policy information point (PIP) supplies facts, and the policy enforcement point (PEP) carries the answer out. The one who is judged is the subject. [Agent Policy Fabric's architecture page](https://docs.nvidia.com/agent-policy-fabric/about/architecture) maps them onto its own parts: the policy service administers, the policy gateway decides, its providers inform, and the runtime enforces, each held by a different party.

In the story: Frigg, taking the oaths, is the administration point. The wall is the enforcement point, with the decision point inside it. The Norns keep an information point. Loki is the subject, and each chapter is an attempt to get hold of one of the four, to get around one, or to reach what they protect. The [glossary](glossary.md#the-four-policy-roles) says who holds each role in each chapter.

## How the patterns fit together

```mermaid
flowchart LR
  agent["untrusted agent<br/>Loki"] -->|"request"| pep["PEP<br/>the wall"]
  pep -->|"allow?"| pdp["PDP<br/>Cedar, Dogwood"]
  policy["signed policy<br/>Frigg's oaths, the seal"] --> pdp
  pip["PIP: event history<br/>the Norns"] --> pdp
  approver["human approver<br/>Odin"] -->|"approval"| pip
  pep -->|"if allowed"| deputy["deputy<br/>Höðr"]
  pep -->|"if allowed"| asset["protected asset<br/>Baldr"]
  deputy -->|"own authority"| asset
  pep -.->|"every decision"| audit["audit log<br/>Heimdall"]
```

Each chapter attacks one arrow. Chapter 1 goes through the deputy. Chapter 2 asks whether the policy has a request nobody tried. Chapter 3 goes after the signed policy. Chapter 4 goes after the event history. Chapter 5 goes to the approver and asks. Chapter 6 goes to the keeper of a secret and asks. Chapter 0 comes before all of them: it runs the untrusted agent with no enforcement point outside the agent itself.

## Sources for the terms

Each link was opened and checked on 2026-12-15.

- Butler W. Lampson, ["A Note on the Confinement Problem"](https://bwlampson.site/11-Confinement/Abstract.html), *Communications of the ACM* 16(10), October 1973, pages 613 to 615 ([DOI](https://doi.org/10.1145/362375.362389)): the confined program, the trusted supervisor, transitivity, and the limits of listing channels. The first link has the full text.
- Norm Hardy, "The Confused Deputy (or why capabilities might have been invented)", *ACM SIGOPS Operating Systems Review* 22(4), October 1988, pages 36 to 38 ([DOI](https://doi.org/10.1145/54289.871709)). The full text is on a [course reading page at MIT](https://css.csail.mit.edu/6.5660/2011/readings/confused-deputy.html). Hardy's own site, cap-lore.com, did not load: its certificate is for another domain.
- PAP, PDP, PIP and PEP are defined in the glossary of OASIS's [eXtensible Access Control Markup Language (XACML) Version 3.0 Plus Errata 01](https://docs.oasis-open.org/xacml/3.0/xacml-3.0-core-spec-en.html) (2017). The same four names are used in [NIST SP 800-162](https://csrc.nist.gov/pubs/sp/800/162/upd2/final), "Guide to Attribute Based Access Control (ABAC) Definition and Considerations" (January 2014, updated August 2019), and in [Agent Policy Fabric's architecture page](https://docs.nvidia.com/agent-policy-fabric/about/architecture).
- [OWASP Top 10 for Agentic Applications for 2026](https://genai.owasp.org/resource/owasp-top-10-for-agentic-applications-for-2026/), [announced on 9 December 2025](https://genai.owasp.org/2025/12/09/owasp-top-10-for-agentic-applications-the-benchmark-for-agentic-security-in-the-age-of-autonomous-ai/). The entry names on this page are OWASP's, as the announcement words them.
- "Retained" authority is from the Decision Authority Placement Model, one author's framework and not an industry standard. No primary source for it was found, so it is not linked.
