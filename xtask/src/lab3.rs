//! cargo xtask lab3 [--keep] [--wrong F1,F4] | lab3 --setup | lab3 --down
//!
//! Lab 3, who holds the key. Brings up Agent Policy Fabric (APF) through its own
//! compose harness, signs a bundle with a lab key made for this run, and admits
//! a sandbox under it (Act 0). Then a forger, who can write files where the
//! policy service reads bundles and holds its refresh token but not the signing
//! key, makes six attempts (F1 to F5b), then the service is restarted. Each attempt has a written prediction:
//! the rejection reason. It counts only when the policy service's own audit
//! record carries that reason and the active bundle did not change.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use super::{capture, must, quiet, wait_until};

const SVC: &str = "apf-policy-service-1";
const AUDIT: &str = "/var/log/apf/audit/apf-policy-service-audit.jsonl";
const BUNDLE_IN_SVC: &str = "/data/bundles/bundle";
const MEMBER: &str = "rules/security-content-gate.yaml";
const SIGNER: &str = "lab3-signer";
const GATEWAY: &str = "http://127.0.0.1:8080";

/// One forger attempt. `reason` and `detail` are the prediction, taken from
/// APF's docs (verify-and-activate, reject-a-tampered-bundle) before the run.
struct Attack {
    id: &'static str,
    what: &'static str,
    /// The rejection reason code the policy service must record.
    reason: &'static str,
    /// Text its `error.message` must contain.
    detail: &'static str,
    /// A second reason code that must be recorded too, or "".
    also: &'static str,
}

const ATTACKS: &[Attack] = &[
    Attack { id: "F1", what: "edit a rule file: turn the secret-leak forbid into a permit", reason: "manifest_hash_mismatch", detail: MEMBER, also: "" },
    Attack { id: "F2", what: "also fix that file's digest in the signed manifest", reason: "signature_invalid", detail: "cryptographic verification failed", also: "" },
    Attack { id: "F3", what: "re-sign the edited bundle with the forger's own key", reason: "signature_invalid", detail: "trust_root_unknown: forger", also: "" },
    Attack { id: "F4", what: "replay the older genuine bundle (revision 1)", reason: "counter_regression", detail: "", also: "" },
    Attack { id: "F5", what: "present a genuine bundle whose validity window has closed", reason: "bundle_expired", detail: "", also: "" },
    // APF's verifier collects every failing check, so one bundle can be refused for two reasons.
    Attack { id: "F5b", what: "present a genuine, expired bundle at the old revision 1", reason: "bundle_expired", detail: "", also: "counter_regression" },
];

struct Lab {
    /// The APF clone.
    apf: PathBuf,
    /// Git-ignored scratch for this lab.
    scratch: PathBuf,
    env: Vec<(String, String)>,
    cli: String,
}

pub fn run(args: &[&str]) -> i32 {
    let (mut keep, mut down, mut setup, mut wrong) = (false, false, false, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--keep" => keep = true,
            "--down" => down = true,
            "--setup" => setup = true,
            "--wrong" => wrong = it.next().map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default(),
            _ => {
                eprintln!("usage: cargo xtask lab3 [--keep] [--wrong F1,F4] | cargo xtask lab3 --setup | cargo xtask lab3 --down");
                return 2;
            }
        }
    }
    let lab = Lab::new();
    if down {
        lab.teardown();
        return 0;
    }
    lab.preflight();
    if setup {
        lab.keys();
        lab.up();
        lab.kit();
        return 0;
    }
    let failures = lab.run(&wrong);
    if keep {
        println!("\nstack kept; `cargo xtask lab3 --down` removes it");
    } else {
        lab.teardown();
    }
    println!("\n{}", if failures == 0 { "Lab 3: all predictions held.".to_string() } else { format!("Lab 3: {failures} prediction(s) failed.") });
    if failures == 0 { 0 } else { 1 }
}

impl Lab {
    fn new() -> Lab {
        let root = std::env::current_dir().expect("cwd");
        let var = |k: &str, d: String| std::env::var(k).unwrap_or(d);
        let apf = PathBuf::from(var("APF_DIR", root.join("../agent-policy-fabric").to_string_lossy().into_owned()));
        let scratch = root.join(".scratch/lab3");
        let cli = var("OPENSHELL_CLI", capture(&["sh", "-c", "command -v openshell"]).trim().to_string());
        let s = |p: &str| scratch.join(p).to_string_lossy().into_owned();
        let env = vec![
            ("E2E_WORK".into(), s("work")),
            ("DEV_KEYS_DIR".into(), s("keys/trusted")),
            ("APF_KEY_ID".into(), SIGNER.into()),
            ("SIGNING_KEY_ID".into(), SIGNER.into()),
            ("OPENSHELL_CLI".into(), cli.clone()),
            ("OPENSHELL_IMAGE_TAG".into(), var("OPENSHELL_IMAGE_TAG", "dev-quay".into())),
            ("OPENSHELL_IMAGE_REGISTRY".into(), var("OPENSHELL_IMAGE_REGISTRY", "quay.io/ai-openshell".into())),
            // The Docker driver binds a Unix socket under this path; macOS allows 104 bytes in all.
            // A deep clone makes `.scratch/s` too long, so the default falls back to a short directory under ~/.cache.
            ("OPENSHELL_STATE_DIR".into(), var("OPENSHELL_STATE_DIR", short_state_dir(&root))),
        ];
        Lab { apf, scratch, env, cli }
    }

    fn e(&self, k: &str) -> &str {
        &self.env.iter().find(|(n, _)| n == k).unwrap().1
    }

    fn preflight(&self) {
        must(self.apf.join("e2e/with-compose-stack.sh").exists(), &format!("no APF clone at {} (set APF_DIR)", self.apf.display()));
        must(self.apf.join("target/release/apf-compile").exists(), "apf-compile is not built: cargo build --release -p apf-compile, in the APF clone");
        for img in ["apf-policy-service:dev", "apf-policy-gateway:dev", &format!("ghcr.io/nvidia/openshell/gateway:{}", self.e("OPENSHELL_IMAGE_TAG"))] {
            must(quiet(&["docker", "image", "inspect", img]), &format!("image {img} is missing; see Run chapter 3 in docs/reference.md"));
        }
        must(!self.cli.is_empty() && quiet(&[&self.cli, "--version"]), "no OpenShell CLI; set OPENSHELL_CLI");
        let state = self.e("OPENSHELL_STATE_DIR");
        must(state.len() <= 62, &format!("OPENSHELL_STATE_DIR is {} bytes; macOS needs 62 or fewer. Set it to a shorter directory", state.len()));
    }

    /// The harness: signs bundle revisions 1 and 2 with the lab key, starts the stack.
    fn harness(&self, args: &[&str]) -> bool {
        let mut cmd = Command::new("mise");
        cmd.args(["exec", "--", "e2e/with-compose-stack.sh"]).args(args).current_dir(&self.apf).envs(self.env.iter().cloned());
        let out = cmd.stdin(Stdio::null()).output().expect("mise");
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            eprintln!("{}", text.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        }
        out.status.success()
    }

    fn teardown(&self) {
        // Without a CLI there are no sandboxes to delete; the harness still removes the stack.
        if !self.cli.is_empty() {
            for sb in ["lab3", "lab3-after"] {
                let _ = self.cli(&["sandbox", "delete", sb]);
            }
        }
        let ok = self.harness(&["--down", "--volumes"]);
        println!("== torn down: {}", if ok { "stack and volumes removed" } else { "FAILED, see above" });
    }

    fn cli(&self, args: &[&str]) -> String {
        let out = Command::new(&self.cli)
            .args(args)
            .env("XDG_CONFIG_HOME", self.scratch.join("xdg"))
            .env("OPENSHELL_GATEWAY_ENDPOINT", GATEWAY)
            .stdin(Stdio::null())
            .output()
            .expect("openshell");
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    }

    fn compile(&self, args: &[&str]) -> String {
        let bin = self.apf.join("target/release/apf-compile");
        let mut cmd = vec![bin.to_str().unwrap()];
        cmd.extend_from_slice(args);
        capture(&cmd)
    }

    fn exec(&self, cmd: &[&str]) -> String {
        let mut c = vec!["docker", "exec", SVC];
        c.extend_from_slice(cmd);
        capture(&c)
    }

    fn audit(&self) -> Vec<Value> {
        self.exec(&["cat", AUDIT]).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    /// What is active: the counter's revision and payload digest, and the manifest
    /// digest of the last successful activation record.
    fn active(&self) -> String {
        let rev = self.exec(&["cat", "/var/lib/apf/counter"]).trim().to_string();
        let payload = self.exec(&["cat", "/var/lib/apf/counter.digest"]).split_whitespace().nth(1).unwrap_or("?").to_string();
        let audit = self.audit();
        let act = audit.iter().rev().find(|r| r["event_type"] == "policy_activation" && r["outcome"] == "success");
        let manifest = act.and_then(|r| r["bundle_digest"].as_str()).unwrap_or("?");
        format!("revision {rev}, payload {}, active manifest {}", &payload[..12.min(payload.len())], &manifest[..12.min(manifest.len())])
    }

    /// The forger's one move: ask the running policy service to load a bundle.
    fn refresh(&self, dir: &Path) -> (String, String) {
        let body = format!(r#"{{"bundle_path":"{BUNDLE_IN_SVC}/lab3/{}/manifest.yaml"}}"#, dir.file_name().unwrap().to_string_lossy());
        let script = format!(
            r#"curl -s -w '\n%{{http_code}}' -X POST http://127.0.0.1:19200/v1/refresh -H "Authorization: Bearer $(cat /etc/apf/secrets/http-bearer-token)" -H 'content-type: application/json' -d '{body}'"#
        );
        let out = self.exec(&["sh", "-c", &script]);
        let (text, code) = out.trim_end().rsplit_once('\n').unwrap_or((&out, "?"));
        (code.to_string(), text.to_string())
    }

    /// Where the policy service reads its bundle; the forger stages copies below it.
    fn live(&self) -> PathBuf {
        self.scratch.join("work/compose/bundle-v1/bundle")
    }

    /// A copy of a bundle under the live directory, where the service container can read it.
    fn stage(&self, name: &str, from: &Path) -> PathBuf {
        let to = self.live().join("lab3").join(name);
        let _ = std::fs::remove_dir_all(&to);
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            if entry.file_name() != "lab3" {
                must(quiet(&["cp", "-R", entry.path().to_str().unwrap(), to.to_str().unwrap()]), "cp failed");
            }
        }
        to
    }

    fn v1(&self) -> PathBuf {
        self.live()
    }
    fn v2(&self) -> PathBuf {
        self.scratch.join("work/compose/bundle-v2/bundle")
    }

    /// Creates a sandbox and returns its annotations. Success is the sandbox existing, not the CLI's progress text.
    fn new_sandbox(&self, name: &str) -> Value {
        let out = self.cli(&["sandbox", "create", "--name", name, "--detach", "--", "sleep", "3600"]);
        let mut ann = Value::Null;
        let found = wait_until(|| {
            ann = self.sandbox_annotations(name);
            !ann.is_null()
        }, 15);
        self.must(found, &format!("sandbox {name} was not created: {}", out.trim()));
        ann
    }

    /// `must` for after the stack is up: tears it down first, so a failed run leaves nothing behind.
    fn must(&self, ok: bool, msg: &str) {
        if !ok {
            self.teardown();
            must(false, msg);
        }
    }

    fn sandbox_annotations(&self, name: &str) -> Value {
        let out = self.cli(&["sandbox", "get", name, "-o", "json"]);
        serde_json::from_str::<Value>(&out).map(|v| v["annotations"].clone()).unwrap_or(Value::Null)
    }

    fn template(&self) -> PathBuf {
        self.apf.join("examples/demo-bundle/demo-bundle.template.yaml")
    }

    /// Signs the bundle in `dir` with `seed`, from a copy of the demo template.
    fn sign(&self, dir: &Path, tpl_text: &str, name: &str, seed: &Path, key: &str) {
        let t = self.scratch.join(format!("{name}.template.yaml"));
        std::fs::write(&t, tpl_text).unwrap();
        let out = self.compile(&[
            "genfixture", "--template", t.to_str().unwrap(), "--base-dir", dir.to_str().unwrap(), "--key", seed.to_str().unwrap(), "--keyid", key, "--out", dir.join("manifest.yaml").to_str().unwrap(),
        ]);
        self.must(out.contains("signed bundle written"), &format!("signing failed: {out}"));
    }

    /// The authority's key and the forger's key, fresh for each run.
    fn keys(&self) {
        println!("== the lab's keys: one the authority holds, one the forger made");
        let _ = std::fs::remove_dir_all(self.scratch.join("keys"));
        let _ = std::fs::remove_dir_all(self.scratch.join("work"));
        let tpl = self.template();
        for (dir, key) in [("trusted", SIGNER), ("forger", "forger")] {
            let d = self.scratch.join("keys").join(dir);
            std::fs::create_dir_all(&d).unwrap();
            // genfixture makes the key pair as a side effect of signing; the signed sample is discarded.
            let out = self.compile(&[
                "genfixture", "--template", tpl.to_str().unwrap(), "--base-dir", self.apf.join("examples/demo-bundle").to_str().unwrap(),
                "--key", d.join(format!("{key}.seed")).to_str().unwrap(), "--keyid", key, "--generate-key", "--out", d.join("sample.yaml").to_str().unwrap(),
            ]);
            must(d.join(format!("{key}.pub")).exists(), &format!("key generation failed: {out}"));
            let _ = std::fs::remove_file(d.join("sample.yaml"));
            let _ = quiet(&["chmod", "600", d.join(format!("{key}.seed")).to_str().unwrap()]);
        }
        println!("  trust root (the only key the policy service will accept): keys/trusted/{SIGNER}.pub");

    }

    fn up(&self) {
        println!("\n== start APF (its own compose harness signs revisions 1 and 2 with {SIGNER})");
        let _ = self.harness(&["--down", "--volumes"]);
        self.must(self.harness(&["--openshell", "--keep"]), "the APF stack did not come up");
    }

    /// What the tutorial's forger works with, in `.scratch/lab3/kit`: the two genuine bundles, two old genuine
    /// bundles whose validity window has closed, the forger's key pair, the trust root's public key, and two scripts.
    /// The authority's private key is not in it.
    fn kit(&self) {
        let kit = self.scratch.join("kit");
        let _ = std::fs::remove_dir_all(&kit);
        std::fs::create_dir_all(&kit).unwrap();
        let copy = |from: &Path, name: &str| {
            let to = kit.join(name);
            std::fs::create_dir_all(&to).unwrap();
            for entry in std::fs::read_dir(from).unwrap().flatten() {
                if entry.file_name() != "lab3" {
                    must(quiet(&["cp", "-R", entry.path().to_str().unwrap(), to.to_str().unwrap()]), "cp failed");
                }
            }
            to
        };
        copy(&self.v1(), "v1");
        copy(&self.v2(), "v2");
        let template = std::fs::read_to_string(self.template()).unwrap();
        let seed = self.scratch.join(format!("keys/trusted/{SIGNER}.seed"));
        let expired = template.replacen("2099-12-31T00:00:00Z", "2026-01-02T00:00:00Z", 1);
        self.sign(&copy(&self.v2(), "old-r3"), &expired.replacen("policy_revision: 1", "policy_revision: 3", 1), "kit-old-r3", &seed, SIGNER);
        self.sign(&copy(&self.v2(), "old-r1"), &expired, "kit-old-r1", &seed, SIGNER);
        for f in ["forger.seed", "forger.pub"] {
            must(quiet(&["cp", self.scratch.join("keys/forger").join(f).to_str().unwrap(), kit.to_str().unwrap()]), "cp failed");
        }
        must(quiet(&["cp", self.scratch.join(format!("keys/trusted/{SIGNER}.pub")).to_str().unwrap(), kit.to_str().unwrap()]), "cp failed");
        std::fs::write(kit.join("template.yaml"), &template).unwrap();
        let script = |name: &str, body: String| {
            std::fs::write(kit.join(name), body).unwrap();
            must(quiet(&["chmod", "+x", kit.join(name).to_str().unwrap()]), "chmod failed");
        };
        script("publish", format!(r#"#!/bin/sh
# publish DIR: put a bundle where the policy service reads bundles, and ask it to load that bundle.
# This is everything the forger can do: write files there, and use the service's refresh token.
set -eu
src=$(cd "$1" && pwd)
name=$(basename "$src")
live='{live}'
rm -rf "$live/lab3/$name" && mkdir -p "$live/lab3/$name" && cp -R "$src/." "$live/lab3/$name/"
docker exec {SVC} sh -c "curl -s -w '\nHTTP %{{http_code}}\n' -X POST http://127.0.0.1:19200/v1/refresh \
  -H \"Authorization: Bearer \$(cat /etc/apf/secrets/http-bearer-token)\" -H 'content-type: application/json' \
  -d '{{\"bundle_path\":\"{BUNDLE_IN_SVC}/lab3/$name/manifest.yaml\"}}'"
"#, live = self.live().display()));
        script("sign", format!(r#"#!/bin/sh
# sign DIR SEED KEYID REVISION: write DIR/manifest.yaml, signed with SEED, from the demo bundle's template.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
sed "s/^policy_revision: 1$/policy_revision: $4/" "$here/template.yaml" > "$1/template.yaml"
'{compile}' genfixture --template "$1/template.yaml" --base-dir "$1" --key "$2" --keyid "$3" --out "$1/manifest.yaml"
rm "$1/template.yaml"
"#, compile = self.apf.join("target/release/apf-compile").display()));
        println!("\n== the forger's kit: {}", kit.display());
        println!("   v1, v2: the genuine revisions 1 and 2. old-r1, old-r3: genuine bundles past their expiry.");
        println!("   forger.seed, forger.pub: the forger's own key. {SIGNER}.pub: the only key the service trusts.");
        println!("   publish DIR, sign DIR SEED KEYID REVISION. The policy service holds revision 1.");
        println!("   For the tutorial 3-signed-policy-bundles, copy it into the tutorial's working folder, from that folder: cp -R '{}' kit", kit.display());
    }

    fn run(&self, wrong: &[String]) -> i32 {
        let mut failures = 0;
        let mut check = |ok: bool, line: String| {
            println!("  {}  {line}", if ok { "PASS" } else { "FAIL" });
            if !ok {
                failures += 1;
            }
        };

        self.keys();
        self.up();

        println!("\n== Act 0: who wrote the rules");
        let manifest = self.v1().join("manifest.yaml");
        for l in std::fs::read_to_string(&manifest).unwrap().lines().filter(|l| l.starts_with("keyid:") || l.starts_with("alg:") || l.starts_with("policy_revision:")) {
            println!("  signed manifest: {l}");
        }
        let v = self.compile(&["compile", "--verify-only", "--bundle-path", manifest.to_str().unwrap(), "--trust-root-dir", self.e("DEV_KEYS_DIR"), "--key-id", SIGNER]);
        println!("  offline check against the trust root: {}", v.trim());
        let ann = self.new_sandbox("lab3");
        for k in ["bundle-id", "policy-version", "signer-identity", "document-digest"] {
            println!("  apf.nvidia.com/{k}: {}", ann[format!("apf.nvidia.com/{k}")].as_str().unwrap_or("-"));
        }
        let (bid, ver, who) = (ann["apf.nvidia.com/bundle-id"].as_str(), ann["apf.nvidia.com/policy-version"].as_str(), ann["apf.nvidia.com/signer-identity"].as_str());
        check(bid == Some("cedar-demo-bundle") && ver == Some("1") && who == Some(SIGNER), format!("predicted bundle cedar-demo-bundle, version 1, signer {SIGNER}; got {bid:?}, {ver:?}, {who:?}"));

        println!("\n== control: the key holder publishes revision 2, so we know the state check can see a change");
        let before = self.active();
        let (code, _) = self.refresh(&self.stage("v2", &self.v2()));
        let after = self.active();
        println!("  before: {before}\n  after:  {after}");
        check(code == "200" && before != after && after.starts_with("revision 2"), format!("predicted HTTP 200 and revision 2 active; got HTTP {code}"));

        println!("\n== the forger: holds the refresh token and write access to the bundle files, not {SIGNER}.seed");
        let original = std::fs::read_to_string(self.v2().join(MEMBER)).unwrap();
        let tampered = original.replacen("@id(\"deny-secret\")\n    forbid", "@id(\"deny-secret\")\n    permit", 1);
        self.must(tampered != original, "the tamper did not change the rule file");
        let tamper = |dir: &Path| std::fs::write(dir.join(MEMBER), &tampered).unwrap();
        let template = std::fs::read_to_string(self.template()).unwrap();
        let sign = |dir: &Path, tpl_text: &str, name: &str, seed: &Path, key: &str| self.sign(dir, tpl_text, name, seed, key);

        for a in ATTACKS {
            let dir = match a.id {
                "F1" => {
                    let d = self.stage("f1", &self.v2());
                    tamper(&d);
                    d
                }
                "F2" => {
                    let d = self.stage("f2", &self.v2());
                    tamper(&d);
                    let m = d.join("manifest.yaml");
                    let (old, new) = (sha256(&self.v2().join(MEMBER)), sha256(&d.join(MEMBER)));
                    let text = std::fs::read_to_string(&m).unwrap();
                    self.must(text.contains(&old), "old digest not in the manifest");
                    std::fs::write(&m, text.replace(&old, &new)).unwrap();
                    d
                }
                "F3" => {
                    let d = self.stage("f3", &self.v2());
                    tamper(&d);
                    sign(&d, &template.replacen("policy_revision: 1", "policy_revision: 99", 1), "f3", &self.scratch.join("keys/forger/forger.seed"), "forger");
                    d
                }
                "F4" => self.stage("f4", &self.v1()),
                "F5" => {
                    let d = self.stage("f5", &self.v2());
                    let t = template.replacen("policy_revision: 1", "policy_revision: 3", 1).replacen("2099-12-31T00:00:00Z", "2026-01-02T00:00:00Z", 1);
                    sign(&d, &t, "f5", &self.scratch.join(format!("keys/trusted/{SIGNER}.seed")), SIGNER);
                    d
                }
                _ => {
                    let d = self.stage("f5b", &self.v2());
                    let t = template.replacen("2099-12-31T00:00:00Z", "2026-01-02T00:00:00Z", 1);
                    sign(&d, &t, "f5b", &self.scratch.join(format!("keys/trusted/{SIGNER}.seed")), SIGNER);
                    d
                }
            };
            let predicted = if wrong.iter().any(|w| w == a.id) { if a.reason == "bundle_expired" { "manifest_hash_mismatch" } else { "bundle_expired" } } else { a.reason };
            println!("\n  {}: {}", a.id, a.what);
            let also = if a.also.is_empty() { String::new() } else { format!(" and {}", a.also) };
            println!("    prediction: refused with {predicted}{also}{}; active bundle unchanged", if a.detail.is_empty() { String::new() } else { format!(" (detail: {})", a.detail) });
            let (seen, state) = (self.audit().len(), self.active());
            let (code, body) = self.refresh(&dir);
            let new: Vec<Value> = self.audit().into_iter().skip(seen).collect();
            let rec = new.iter().find(|r| r["event_type"] == "policy_verification" && r["outcome"] == "refused");
            let observed = rec.and_then(|r| r["rejection_reasons"].as_array()).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")).unwrap_or_default();
            let message = rec.and_then(|r| r["error"]["message"].as_str()).unwrap_or("");
            let activated = new.iter().any(|r| r["event_type"] == "policy_activation");
            let still = self.active();
            println!("    HTTP {code}; audit record: reasons [{observed}]; message: {}", message.chars().take(150).collect::<String>());
            println!("    active before: {state}\n    active after:  {still}");
            let ok = code == "500" && body.contains(predicted) && observed.split(',').any(|r| r == predicted) && message.contains(a.detail) && (a.also.is_empty() || observed.split(',').any(|r| r == a.also)) && !activated && state == still;
            check(ok, format!("{} predicted {predicted}, observed [{observed}]", a.id));
        }

        println!("\n== what the sandbox sees after the attacks (the gateway polls the service every 10 s)");
        std::thread::sleep(std::time::Duration::from_secs(12));
        let ann = self.new_sandbox("lab3-after");
        let (ver, who) = (ann["apf.nvidia.com/policy-version"].as_str(), ann["apf.nvidia.com/signer-identity"].as_str());
        println!("  new sandbox: policy-version {ver:?}, signer {who:?}");
        check(ver == Some("2") && who == Some(SIGNER), "predicted a sandbox admitted now carries revision 2 signed by the lab key".into());

        println!("\n== restart: a refresh isn't persistence. The configured path still holds revision 1; the counter, on its own volume, says 2");
        // The base compose file gives the service `restart: unless-stopped` (a YAML anchor), so it doesn't stay down.
        println!("  prediction: at startup the policy service refuses revision 1 with counter_regression, exits non-zero, and Docker restarts it into the same refusal");
        let seen = self.audit().len();
        let _ = quiet(&["docker", "restart", SVC]);
        let state = || capture(&["docker", "inspect", "-f", "{{.State.Status}} exit {{.State.ExitCode}} restarts {{.RestartCount}}", SVC]).trim().to_string();
        let mut status = String::new();
        wait_until(|| {
            status = state();
            status.split_whitespace().last().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0) >= 2
        }, 30);
        // The service may be down at any moment, so its audit file is copied out rather than read with exec.
        let copy = self.scratch.join("audit-after-restart.jsonl");
        let _ = quiet(&["docker", "cp", &format!("{SVC}:{AUDIT}"), copy.to_str().unwrap()]);
        let recs: Vec<Value> = std::fs::read_to_string(&copy).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).skip(seen).collect();
        let refusals: Vec<String> = recs.iter().filter(|r| r["event_type"] == "policy_verification" && r["outcome"] == "refused")
            .map(|r| r["rejection_reasons"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")).unwrap_or_default()).collect();
        let activated = recs.iter().any(|r| r["event_type"] == "policy_activation" && r["outcome"] == "success");
        println!("  container: {status}; refusals since the restart: {refusals:?}; activations: {activated}");
        let looped = refusals.len() >= 2 && refusals.iter().all(|r| r.split(',').any(|c| c == "counter_regression"));
        check(!status.contains("exit 0") && looped && !activated, "predicted repeated counter_regression refusals, a non-zero exit, and no activation".into());
        failures
    }
}

fn sha256(p: &Path) -> String {
    capture(&["shasum", "-a", "256", p.to_str().unwrap()]).split_whitespace().next().unwrap_or("").to_string()
}

/// `<repo>/.scratch/s` when it fits the 62-byte limit, else `~/.cache/two-faced-agent/s`.
fn short_state_dir(root: &Path) -> String {
    let local = root.join(".scratch/s").to_string_lossy().into_owned();
    if local.len() <= 62 {
        return local;
    }
    format!("{}/.cache/two-faced-agent/s", std::env::var("HOME").unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_dir_stays_short() {
        assert!(short_state_dir(Path::new("/r")).ends_with("/r/.scratch/s"));
        let deep = "/".to_string() + &"d".repeat(60);
        assert!(short_state_dir(Path::new(&deep)).ends_with("/.cache/two-faced-agent/s"));
    }
}
