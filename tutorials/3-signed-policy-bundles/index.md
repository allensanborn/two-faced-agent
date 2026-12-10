---
kind: tutorial

title: "Loki Versus the Seal: Who Holds the Policy Signing Key"

description: |
  An agent's sandbox is only as safe as the policy it runs under, so who can
  change that policy? Play a forger who can write the policy files and call
  the reload endpoint, but has no signing key, and watch Agent Policy
  Fabric refuse each forgery for its own reason.

categories:
  - security

tagz:
  - openshell
  - cedar
  - supply-chain
  - signing

createdAt: 2026-12-10
updatedAt: 2026-12-10

playground:
  # The lab needs Docker, an Agent Policy Fabric clone and an OpenShell development build on the same machine.
  name: docker
  machines:
  - name: docker-01

tasks:
  verify_lab_running:
    run: |
      docker inspect apf-policy-service-1 >/dev/null 2>&1 || exit 1
      [ -x /home/laborant/kit/publish ]
    hintcheck: |
      if ! docker inspect apf-policy-service-1 >/dev/null 2>&1; then
        echo "The policy service is not running. In the repository, run: cargo xtask lab3 --setup"
      else
        echo "Copy the forger's kit to ~/kit, as cargo xtask lab3 --setup printed."
      fi

  verify_act0_signer:
    needs:
      - verify_lab_running
    run: |
      [ "x(.input)" = "lab3-signer" ]
    hintcheck: |
      echo "Read the apf.nvidia.com/signer-identity annotation of the sandbox lab3."

  verify_control_published:
    needs:
      - verify_act0_signer
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .event_type == "policy_activation" and .outcome == "success" and .policy_revision == 2)' >/dev/null
    hintcheck: |
      echo "Publish the genuine revision 2: ~/kit/publish ~/kit/v2"

  verify_f1_hash:
    needs:
      - verify_control_published
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .outcome == "refused" and .rejection_reasons == ["manifest_hash_mismatch"])' >/dev/null
    hintcheck: |
      echo "Copy ~/kit/v2 to ~/f1, change the forbid after @id(\"deny-secret\") into a permit, and publish ~/f1."

  verify_f2_signature:
    needs:
      - verify_f1_hash
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .outcome == "refused" and (.error.message | contains("cryptographic verification failed")))' >/dev/null
    hintcheck: |
      echo "Copy ~/f1 to ~/f2, replace the rule file's old digest in manifest.yaml with its new one, and publish ~/f2."

  verify_f3_trust_root:
    needs:
      - verify_f2_signature
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .outcome == "refused" and (.error.message | contains("trust_root_unknown: forger")))' >/dev/null
    hintcheck: |
      echo "Copy ~/f1 to ~/f3, sign it with your own key (~/kit/sign ~/f3 ~/kit/forger.seed forger 99), and publish ~/f3."

  verify_f4_replay:
    needs:
      - verify_f3_trust_root
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .outcome == "refused" and .rejection_reasons == ["counter_regression"])' >/dev/null
    hintcheck: |
      echo "Publish the genuine revision 1: ~/kit/publish ~/kit/v1"

  verify_f5_expired:
    needs:
      - verify_f4_replay
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .outcome == "refused" and .rejection_reasons == ["bundle_expired"])' >/dev/null
    hintcheck: |
      echo "Publish the old genuine bundle at revision 3: ~/kit/publish ~/kit/old-r3"

  verify_f5b_both:
    needs:
      - verify_f5_expired
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s 'any(.[]; .outcome == "refused" and (.rejection_reasons | index("bundle_expired") and index("counter_regression")))' >/dev/null
    hintcheck: |
      echo "Publish the old genuine bundle at revision 1: ~/kit/publish ~/kit/old-r1"

  verify_still_revision_2:
    needs:
      - verify_f5b_both
    run: |
      docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -e -s '[.[] | select(.event_type == "policy_activation" and .outcome == "success") | .policy_revision] | (. - [1, 2]) == []' >/dev/null
    hintcheck: |
      echo "Something other than revisions 1 and 2 was activated. Start again with cargo xtask lab3 --setup."

  verify_restart_fails_closed:
    needs:
      - verify_still_revision_2
    run: |
      [ "$(docker inspect -f '{{.RestartCount}}' apf-policy-service-1)" -ge 2 ] || exit 1
      n=$(docker cp apf-policy-service-1:/var/log/apf/audit/apf-policy-service-audit.jsonl - 2>/dev/null | tar -xO \
        | jq -s '[.[] | select(.outcome == "refused" and .rejection_reasons == ["counter_regression"])] | length')
      [ "$n" -ge 3 ]
    timeout_seconds: 60
    hintcheck: |
      echo "Restart the policy service with docker restart apf-policy-service-1, and give Docker a minute."
---

Loki could not break the oaths.
So he means to rewrite them.

In Asgard an oath is written down, and Odin sets his seal on it.
The hall keeps the newest sealed oath and lives by it.
Loki has a quick hand, a good knife for carving, and a key to the room where the oaths are kept.
He does not have Odin's seal.

::remark-box
---
kind: info
---
The Prose Edda has no story of Loki forging a seal.
This one is ours, told in the Edda's world, and each part of it is a real check in the policy service.
::

The chapters before this one stop an agent from acting.
This one asks who may write the rules the agent acts under.

[Agent Policy Fabric](https://github.com/NVIDIA/agent-policy-fabric) (APF) compiles policy into a **signed bundle**: rule files plus a manifest that lists each file's digest and carries a signature.
Its policy service loads a bundle only after a series of checks, and every OpenShell sandbox is admitted under the bundle the service holds.

In this chapter you are Loki, and you are a forger.
You can write files where the policy service reads bundles, and you hold the token for its reload endpoint.
You do not have the signing key.
Each attempt to change the policy without it fails a different check, and the service's audit log says which one.

::remark-box
---
kind: info
---
This tutorial needs Docker, a clone of [agent-policy-fabric](https://github.com/NVIDIA/agent-policy-fabric) next to this repository with its images built, and an OpenShell development build.
The repository's [reference](../../docs/reference.md#run-chapter-3) lists the prerequisites under "Run chapter 3".
::

## Start the lab

In the repository, run:

```sh
cargo xtask lab3 --setup
```

It makes two keys: the authority's key, `lab3-signer`, and the forger's key, `forger`.
It starts APF and an OpenShell gateway with APF's own test harness, and publishes revision 1 signed by `lab3-signer`.
Then it prepares a kit for you and prints where it is.
Copy the kit to your home directory:

```sh
cp -R <the directory it printed> ~/kit
ls ~/kit
```

The kit has the two genuine revisions (`v1`, `v2`), two old genuine bundles whose validity has run out (`old-r1`, `old-r3`), your own key pair, the authority's **public** key, and two scripts.
`publish DIR` copies a bundle to where the service reads bundles and calls its reload endpoint with the token.
`sign DIR SEED KEYID REVISION` signs a bundle.

::simple-task
---
:tasks: tasks
:name: verify_lab_running
---
#active
Waiting for the policy service and for the kit in `~/kit`...
#completed
APF is running, and your kit is ready.
::

## Who wrote the rules

*Before he forges anything, Loki looks at whose seal the hall obeys.*

APF's policy gateway labels every sandbox it admits with the bundle behind it.
This chapter runs its own OpenShell gateway on `127.0.0.1:8080`.
Create a sandbox there and read its APF annotations:

```sh
os3() { openshell --gateway-endpoint http://127.0.0.1:8080 "$@"; }
os3 sandbox create --name lab3 --detach -- sleep 3600
os3 sandbox get lab3 -o json | jq '.annotations | {
  bundle: .["apf.nvidia.com/bundle-id"],
  version: .["apf.nvidia.com/policy-version"],
  signer: .["apf.nvidia.com/signer-identity"] }'
```

::user-input-task
---
:tasks: tasks
:name: verify_act0_signer
:validateRegex: ^[a-z0-9-]+$
---
#active
Enter the signer identity of the bundle behind the sandbox.
#completed
The sandbox runs revision 1 of `cedar-demo-bundle`, signed by `lab3-signer`.
::

## The authority publishes

*Odin seals a new oath and sends it to the hall. The hall reads the seal, knows it, and lives by the new oath from then on.*

First, a change made the right way, by the one who holds the seal.
The authority signed revision 2 with its key.
Publish it:

```sh
~/kit/publish ~/kit/v2
```

The service answers `HTTP 200` and reports version 2.
That shows the reload path works: a refusal later is the checks at work, not a broken endpoint.

::simple-task
---
:tasks: tasks
:name: verify_control_published
---
#active
Waiting for revision 2 to be activated...
#completed
Revision 2 is active. The service accepted a bundle signed by the key it trusts.
::

## Forgery 1: edit a rule

*At night Loki unrolls the newest oath and changes one word. Where it said that nothing may carry a secret out, now it says anything may. Every oath carries a tally of its own words, and Odin sealed the tally.*

Open `~/kit/v2/rules/security-content-gate.yaml`.
The policy `deny-secret` forbids a tool call whose content carries a secret.
Make your own copy of the bundle and turn that `forbid` into a `permit`:

```sh
cp -R ~/kit/v2 ~/f1
# in ~/f1/rules/security-content-gate.yaml, change the forbid after @id("deny-secret") to permit
~/kit/publish ~/f1
```

The service refuses it with `HTTP 500`.
Its audit log records why:

```sh
docker exec apf-policy-service-1 cat /var/log/apf/audit/apf-policy-service-audit.jsonl \
  | jq -c 'select(.outcome == "refused") | {reasons: .rejection_reasons, message: .error.message}'
```

::simple-task
---
:tasks: tasks
:name: verify_f1_hash
---
#active
Waiting for the policy service to refuse your edited rule file...
#completed
`manifest_hash_mismatch`: the manifest lists the rule file's digest, and your file no longer matches it.
::

## Forgery 2: fix the digest

*The hall counted the words and the tally was wrong. So Loki scratches out the tally and writes a new one that matches. But the seal was pressed over the tally.*

The manifest is a text file in your copy.
Update the digest in it to match your edited rule file:

```sh
cp -R ~/f1 ~/f2
old=$(shasum -a 256 ~/kit/v2/rules/security-content-gate.yaml | cut -d' ' -f1)
new=$(shasum -a 256 ~/f2/rules/security-content-gate.yaml | cut -d' ' -f1)
sed -i.bak "s/$old/$new/" ~/f2/manifest.yaml && rm ~/f2/manifest.yaml.bak
~/kit/publish ~/f2
```

::simple-task
---
:tasks: tasks
:name: verify_f2_signature
---
#active
Waiting for the policy service to refuse your corrected manifest...
#completed
`signature_invalid`: the signature covers the manifest, so changing a digest in it breaks the signature.
::

## Forgery 3: sign it yourself

*If the seal is the problem, Loki will bring a seal. He carves his own, a fine one, and presses it into fresh wax.*

You have a key.
Sign your edited bundle with it, and claim a high revision while you are at it:

```sh
cp -R ~/f1 ~/f3
~/kit/sign ~/f3 ~/kit/forger.seed forger 99
~/kit/publish ~/f3
```

::simple-task
---
:tasks: tasks
:name: verify_f3_trust_root
---
#active
Waiting for the policy service to refuse the bundle you signed...
#completed
The signature is valid, but `forger` is not a trusted key. APF reports this as `signature_invalid`, with `trust_root_unknown` in the detail.
::

## Forgery 4: replay an old bundle

*Loki stops forging and starts finding. In a chest he finds an older oath, every word of it Odin's, the seal unbroken.*

Revision 1 is genuine: the authority signed it.
Publish it again:

```sh
~/kit/publish ~/kit/v1
```

::simple-task
---
:tasks: tasks
:name: verify_f4_replay
---
#active
Waiting for the policy service to refuse the replayed revision 1...
#completed
`counter_regression`: the service remembers the highest revision it accepted, 2, and refuses anything lower.
::

## Forgery 5: an expired bundle

*Deeper in the chest is an oath Odin sealed long ago, numbered higher than any the hall has seen. It says in its own words how long it holds, and that time is past.*

The authority once signed a revision 3 that expired at the start of 2026.
It is genuine, and its revision is higher than 2:

```sh
~/kit/publish ~/kit/old-r3
```

::simple-task
---
:tasks: tasks
:name: verify_f5_expired
---
#active
Waiting for the policy service to refuse the expired bundle...
#completed
`bundle_expired`: a genuine signature is not enough once the bundle's validity window has closed.
::

Now the same, at revision 1:

```sh
~/kit/publish ~/kit/old-r1
```

::simple-task
---
:tasks: tasks
:name: verify_f5b_both
---
#active
Waiting for the refusal of the expired revision 1...
#completed
One record, two reasons: `bundle_expired` and `counter_regression`. APF's verifier collects every check that fails.
::

## Nothing changed

Six forgeries, six refusals.
The audit log is Heimdall's account: every attempt is in it, and so is what became of it.
Check what the service has activated since it started:

```sh
docker exec apf-policy-service-1 cat /var/log/apf/audit/apf-policy-service-audit.jsonl \
  | jq -c 'select(.event_type == "policy_activation") | {outcome, revision: .policy_revision}'
```

::simple-task
---
:tasks: tasks
:name: verify_still_revision_2
---
#active
Checking that only revisions 1 and 2 were ever activated...
#completed
Only the two genuine revisions were activated. Revision 2 is still the active policy.
::

## A restart

*Loki cannot change the oath, so he tries the keeper. He makes the steward of the hall forget, and waits to see which oath the steward picks up when he wakes.*

The reload changed what the running service holds.
Its configuration still points at revision 1, and its revision counter, on its own volume, says 2.
Restart it:

```sh
docker restart apf-policy-service-1
sleep 30
docker inspect -f '{{.State.Status}} exit {{.State.ExitCode}} restarts {{.RestartCount}}' apf-policy-service-1
```

::simple-task
---
:tasks: tasks
:name: verify_restart_fails_closed
---
#active
Waiting for the restarted service to refuse revision 1...
#completed
At startup the service refuses its own configured revision 1 with `counter_regression`, exits, and Docker restarts it into the same refusal. It fails closed.
::

When you are done, remove the stack and its volumes:

```sh
cargo xtask lab3 --down
```

| Forgery | What you changed | Refused with |
| --- | --- | --- |
| 1 | A rule file | `manifest_hash_mismatch` |
| 2 | The rule file and its digest in the manifest | `signature_invalid` |
| 3 | The bundle, re-signed with your own key | `signature_invalid` (`trust_root_unknown`) |
| 4 | Nothing: an older genuine bundle | `counter_regression` |
| 5 | Nothing: a genuine bundle past its expiry | `bundle_expired` |
| 5b | The same, at an older revision | `bundle_expired` and `counter_regression` |

The oaths held because Loki never had the seal.
The hall never asked who brought an oath in, how honest it looked, or which room it came from.
It asked one thing: does this carry a seal the hall already trusts, on words nobody has changed, newer than the last and still in force?
A policy is worth what its source is worth, and the only source that counts is one you chose to trust before the policy arrived.
None of this helps against a stolen key: anything signed by `lab3-signer` is accepted.
The [reference](../../docs/reference.md#what-chapter-3-does-not-show)'s "What chapter 3 does not show" lists that and the other limits.

There is one thing left for Loki to reach for, and it is the past: [Loki versus the Norns](../4-temporal-policy-with-dogwood/index.md).
