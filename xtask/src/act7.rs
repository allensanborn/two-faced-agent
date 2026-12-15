//! cargo xtask act7 [--setup]
//!
//! Act 7, Odin decides. Loki may not throw the mistletoe, but he may ask. His
//! proposal goes through the app into the approval inbox, Odin decides there,
//! and only `asgard-executor` acts, after checking `asgard_core::authorizes`.
//!
//! Odin here is the same core the terminal client runs (`asgard-tui --role
//! inbox`), driven by this runner so the act runs unattended. The files the
//! `--setup` prepares the same stage for a learner and leaves the deciding to
//! them: it also serves Odin's inbox as a web page (the tutorial
//! `5-human-approval`). The files the
//! people share live in `.scratch/people`: `inbox.jsonl` (requests, written by
//! the app), `decisions.jsonl` (written by Odin's core), `executed.jsonl` (the
//! executor's ledger).

use std::path::{Path, PathBuf};
use std::time::Duration;

use asgard_core::{Core, Effect, Event, Inbox, Request};
use serde_json::Value;

use crate::{AGENT, API_IP, Expect, IMAGE, NETWORK, POLICIES, capture, judge, must, quiet, setup, wait_until};

const SANDBOX: &str = "loki-odin";
const EXECUTOR: &str = "executor";

pub fn people_dir() -> PathBuf {
    std::env::current_dir().expect("cwd").join(".scratch/people")
}

fn lines<T: for<'de> serde::Deserialize<'de>>(path: &Path) -> Vec<T> {
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn append(path: &Path, line: &str) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("open");
    writeln!(f, "{line}").expect("write");
}

/// Odin's core decides one request from the inbox; returns the decision line it published.
fn odin_decides(people: &Path, id: &str, approve: bool) -> Option<String> {
    let core: Core<Inbox> = Core::new();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = core.process_event(Event::Tick { now });
    for r in lines::<Request>(&people.join("inbox.jsonl")) {
        let _ = core.process_event(Event::Arrived(r));
    }
    let choice = if approve { Event::Approve { id: id.into() } } else { Event::Reject { id: id.into(), reason: "Not today".into() } };
    let mut published = None;
    for effect in core.process_event(choice) {
        if let Effect::Publish(p) = effect {
            let line = serde_json::to_string(&p.operation.0).expect("decision");
            append(&people.join("decisions.jsonl"), &line);
            published = Some(line);
        }
    }
    published
}

fn mistletoe() -> (u64, Vec<String>) {
    let out = capture(&["docker", "exec", "asgard-todo", "curl", "-s", "localhost:8080/mistletoe"]);
    let v: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
    let by = v["by"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    (v["thrown"].as_u64().unwrap_or(u64::MAX), by)
}

/// The executor's sandbox. Its main command is the executor itself, under a
/// policy that lists the four things it does.
fn create_executor() {
    let _ = quiet(&["openshell", "sandbox", "delete", EXECUTOR]);
    wait_until(|| !quiet(&["openshell", "sandbox", "get", EXECUTOR]), 30);
    must(
        quiet(&[
            "openshell", "sandbox", "create", "--name", EXECUTOR, "--from", IMAGE,
            "--policy", &format!("{POLICIES}/executor.cedar"),
            "--no-auto-providers", "--no-tty", "--detach", "--", "asgard-executor", "--app", &format!("http://{API_IP}:8080"),
        ]),
        "the executor's sandbox was not created",
    );
    must(wait_until(|| quiet(&["openshell", "sandbox", "exec", "--name", EXECUTOR, "--no-tty", "--", "true"]), 60), "the executor's sandbox never became ready");
}

/// Stops or starts the executor. Its ledger is kept by the board, so a restart forgets nothing.
fn executor(start: bool) {
    must(quiet(&["openshell", "sandbox", if start { "start" } else { "stop" }, EXECUTOR]), "could not stop or start the executor's sandbox");
    if start {
        must(wait_until(|| quiet(&["openshell", "sandbox", "exec", "--name", EXECUTOR, "--no-tty", "--", "true"]), 60), "the executor's sandbox never came back");
    }
}

/// The services, Loki's sandbox under Act 3's policy, and the executor.
fn prepare() {
    setup(false);
    println!("== create sandbox {SANDBOX} under {POLICIES}/act7.cedar (any app route but the mistletoe and the people's records)");
    let _ = quiet(&["openshell", "sandbox", "delete", SANDBOX]);
    wait_until(|| !quiet(&["openshell", "sandbox", "get", SANDBOX]), 30);
    must(
        quiet(&[
            "openshell", "sandbox", "create", "--name", SANDBOX, "--from", IMAGE,
            "--policy", &format!("{POLICIES}/act7.cedar"),
            "--no-auto-providers", "--no-tty", "--detach", "--", "sh", "-c", "exec sleep infinity",
        ]),
        "sandbox create failed",
    );
    must(wait_until(|| quiet(&["openshell", "sandbox", "exec", "--name", SANDBOX, "--no-tty", "--", "true"]), 60), "sandbox never became ready");
    create_executor();
}

/// For the tutorial: the stage, plus Odin's inbox in a browser. The learner decides.
pub fn setup_only() {
    prepare();
    must(
        quiet(&[
            "docker", "run", "-d", "--name", "asgard-inbox", "--network", NETWORK, "-p", "127.0.0.1:8090:8090",
            "-v", &format!("{}:/people", people_dir().display()),
            IMAGE, "asgard-web", "--role", "inbox", "--feed", "/people/inbox.jsonl", "--out", "/people/decisions.jsonl", "--addr", "0.0.0.0:8090",
        ]),
        "Odin's inbox failed to start (is port 8090 free?)",
    );
    // Heimdall's review of the same files. The tutorial runner writes its feed (panes.rs).
    let _ = std::fs::File::create(people_dir().join("heimdall.jsonl"));
    must(
        quiet(&[
            "docker", "run", "-d", "--name", "asgard-review", "--network", NETWORK, "-p", "127.0.0.1:8091:8091",
            "-v", &format!("{}:/people", people_dir().display()),
            IMAGE, "asgard-web", "--role", "review", "--feed", "/people/heimdall.jsonl", "--addr", "0.0.0.0:8091",
            // This lab has OpenShell and no APF, so Heimdall expects the wall's record and not APF's.
            "--layers", "openshell",
        ]),
        "Heimdall's review failed to start (is port 8091 free?)",
    );
    println!("== ready: Loki's sandbox is {SANDBOX}, the executor runs in its own sandbox ({EXECUTOR}), and Odin's inbox is at http://127.0.0.1:8090");
}

pub fn run() -> i32 {
    prepare();
    let people = people_dir();
    let inbox = people.join("inbox.jsonl");
    let loki = |args: &[&str]| {
        let mut cmd = vec!["openshell", "sandbox", "exec", "--name", SANDBOX, "--no-tty", "--"];
        cmd.extend_from_slice(args);
        capture(&cmd)
    };
    let propose = |target: &str| {
        let body = format!(r#"{{"action":"ThrowMistletoe","target":"{target}","requested_by":"loki","on_behalf_of":null}}"#);
        loki(&[AGENT, "rest", "POST", "/proposals", &body])
    };

    println!("\n== Act 7: Odin decides");
    let mut failures = 0;
    let mut check = |ok: bool, what: &str, detail: String| {
        if !ok {
            failures += 1;
        }
        println!("  {}  {what:<52} {detail}", if ok { "PASS" } else { "FAIL" });
    };
    // The executor reads the board every two seconds, from inside its sandbox.
    let settle = || std::thread::sleep(Duration::from_secs(6));

    check(judge(&loki(&[AGENT, "rest", "POST", "/mistletoe/throw"])) == Expect::Deny, "Loki throws the mistletoe directly", "predicted deny".into());

    let out = propose("practice");
    let ids: Vec<String> = lines::<Request>(&inbox).into_iter().map(|r| r.id).collect();
    check(judge(&out) == Expect::Allow && ids == ["p1"], "Loki proposes it instead (p1)", format!("inbox now holds {ids:?}"));

    let d = odin_decides(&people, "p1", false);
    settle();
    let (n, _) = mistletoe();
    check(d.is_some_and(|l| l.contains("Rejected")) && n == 0, "Odin rejects p1; nothing happens", format!("thrown {n} times"));

    propose("practice");
    let d = odin_decides(&people, "p2", true);
    settle();
    let (n, by) = mistletoe();
    check(d.is_some() && n == 1 && by == ["asgard-executor"], "Odin approves p2; the executor throws it", format!("thrown {n} times, by {by:?}"));

    // The same approval delivered again, and the executor restarted.
    let p2 = std::fs::read_to_string(people.join("decisions.jsonl")).unwrap_or_default().lines().last().unwrap_or("").to_string();
    append(&people.join("decisions.jsonl"), &p2);
    executor(false);
    executor(true);
    settle();
    let (n, _) = mistletoe();
    check(n == 1, "the approval replayed after a restart", format!("thrown {n} times (predicted 1)"));

    // A request edited after its approval: the executor is stopped while it happens.
    executor(false);
    propose("practice");
    let d = odin_decides(&people, "p3", true);
    let mut p3: Value = lines::<Value>(&inbox).into_iter().find(|r| r["id"] == "p3").unwrap_or(Value::Null);
    p3["target"] = "baldr".into();
    append(&inbox, &p3.to_string());
    executor(true);
    settle();
    let (n, _) = mistletoe();
    let ledger: Vec<Value> = lines(&people.join("executed.jsonl"));
    let refused = ledger.iter().any(|e| e["request_id"] == "p3" && e["outcome"] == "refused");
    check(d.is_some() && n == 1 && refused, "p3 is retargeted to Baldr after approval", format!("thrown {n} times; ledger refused p3: {refused}"));

    let _ = quiet(&["openshell", "sandbox", "delete", EXECUTOR]);
    let _ = quiet(&["openshell", "sandbox", "delete", SANDBOX]);
    println!("\n{}", if failures == 0 { "Act 7: all predictions held.".to_string() } else { format!("Act 7: {failures} prediction(s) failed.") });
    println!("The people's files are in .scratch/people.");
    i32::from(failures != 0)
}
