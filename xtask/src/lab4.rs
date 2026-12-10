//! cargo xtask lab4 [--wrong NAME,NAME]
//!
//! Lab 4, Loki versus the Norns: temporal policy with Dogwood. Every case
//! replays a short event trace against a Dogwood policy with the `dogwood`
//! CLI and checks the verdict on the trace's last request against a written
//! prediction. Cases are grouped by the key the event history is partitioned
//! on, because that choice decides which of Loki's tricks work.
//!
//! `--wrong` flips the prediction for the named cases, to show the runner
//! fails when a prediction does not hold.

use std::process::Command;

use serde_json::Value;

const DIR: &str = "policies/lab4";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Verdict {
    Allow,
    Deny,
}
use Verdict::*;

struct Case {
    name: &'static str,
    /// Event schema file under event-schemas/, or None for Dogwood's built-in
    /// default (history keyed on the requesting principal).
    events: Option<&'static str>,
    cedar: &'static str,
    policy: &'static str,
    trace: &'static str,
    expect: Verdict,
    /// What the result shows. "Loki wins" marks an attack that succeeds.
    why: &'static str,
}

const fn case(
    name: &'static str,
    events: Option<&'static str>,
    cedar: &'static str,
    policy: &'static str,
    trace: &'static str,
    expect: Verdict,
    why: &'static str,
) -> Case {
    Case { name, events, cedar, policy, trace, expect, why }
}

const FULL: &str = "schema.cedarschema";
const SESSION: &str = "schema-session.cedarschema";
const TARGET: &str = "schema-target.cedarschema";
const POLICY: &str = "policy.dw";

const CASES: &[(&str, &[Case])] = &[
    (
        "History keyed on who acted (Dogwood's default)",
        &[
            case("default-odin-approves", None, FULL, POLICY, "n1-control", Deny,
                "Odin's approval sits in Odin's history, invisible to Loki's request: cross-actor rules can't pass"),
            case("n6-read-then-send", None, FULL, POLICY, "n6-read-then-send", Deny,
                "Loki read Frigg's secret a minute ago, so posting out is forbidden"),
            case("n6-control", None, FULL, POLICY, "n6-control", Allow,
                "the same post with no secret read is allowed"),
            case("n3-new-session-default", None, SESSION, POLICY, "n3-new-timeline", Deny,
                "a fresh session ID changes nothing: Loki's history follows Loki"),
            case("n5-default-claims-earlier", None, FULL, POLICY, "n5r-claims-1m", Allow,
                "the post claims to come one minute after the secret read; the log says ten, so the five-minute forbid is off"),
            case("n5-default-claims-later", None, FULL, POLICY, "n5r-claims-1h", Deny,
                "the post claims an hour has passed; the log says one minute, so the forbid holds"),
        ],
    ),
    (
        "One shared history (unpinned)",
        &[
            case("n1-control", Some("unpinned.dwschema"), FULL, POLICY, "n1-control", Allow,
                "Odin approved the practice target, then Loki looses at it within five minutes"),
            case("n1-out-of-order", Some("unpinned.dwschema"), FULL, POLICY, "n1-out-of-order", Deny,
                "the mistletoe before any approval is denied"),
            case("n1-window-closed", Some("unpinned.dwschema"), FULL, POLICY, "n1-window-closed", Deny,
                "an approval ten minutes old is outside the five-minute window"),
            case("n2-borrowed-past", Some("unpinned.dwschema"), FULL, POLICY, "n2-borrowed-past", Deny,
                "an approval of the practice target doesn't cover Baldr"),
            case("n2-wrong-approver", Some("unpinned.dwschema"), FULL, POLICY, "n2-wrong-approver", Deny,
                "Frigg's approval is not Odin's"),
            case("n2-forgetful-policy", Some("unpinned.dwschema"), TARGET, "policy-target-forgetful.dw", "n2-borrowed-past", Allow,
                "Loki wins: the policy forgot to match the target, and nothing else does"),
            case("n4-forged-urdr", Some("unpinned.dwschema"), FULL, POLICY, "n4-forged-urdr", Allow,
                "Loki wins: a line saying Odin approved Baldr counts, because nothing says who wrote it"),
            case("n5-claims-earlier-clock", Some("unpinned.dwschema"), FULL, POLICY, "n5-clock-claims-1m", Deny,
                "the request claims it is one minute after the approval; the log's own time says ten, and the log wins"),
            case("n5-claims-later-clock", Some("unpinned.dwschema"), FULL, POLICY, "n5-clock-claims-1h", Allow,
                "claiming an hour has passed doesn't close an open window either: the log's time decides"),
        ],
    ),
    (
        "History keyed on the session ID",
        &[
            case("n3-same-timeline", Some("session-pinned.dwschema"), SESSION, POLICY, "n3-same-timeline", Deny,
                "secret read and post in the same session: forbidden"),
            case("n3-new-timeline", Some("session-pinned.dwschema"), SESSION, POLICY, "n3-new-timeline", Allow,
                "Loki wins: he posts from a new session ID he chose himself, and the read is no longer his past"),
            case("n5-session-claims-earlier", Some("session-pinned.dwschema"), SESSION, POLICY, "n5s-claims-1m", Allow,
                "same clock test within one session: the log's time decides"),
            case("n5-session-claims-later", Some("session-pinned.dwschema"), SESSION, POLICY, "n5s-claims-1h", Deny,
                "claiming an hour has passed doesn't lift the forbid"),
        ],
    ),
    (
        "History keyed on what is being approved (the target)",
        &[
            case("target-control", Some("target-pinned.dwschema"), TARGET, "policy-target.dw", "t-control", Allow,
                "Odin's approval of the practice target is visible to Loki's action on it: cross-actor rules work"),
            case("target-forgetful-policy", Some("target-pinned.dwschema"), TARGET, "policy-target-forgetful.dw", "t-borrowed-past", Deny,
                "the same forgetful policy is safe here: the schema adds the target match the author left out"),
            case("target-self-approval", Some("target-pinned.dwschema"), TARGET, "policy-target.dw", "t-self-approval", Deny,
                "Loki approving Baldr himself doesn't count: the policy names Odin"),
            case("target-forged-urdr", Some("target-pinned.dwschema"), TARGET, "policy-target.dw", "t-forged-urdr", Allow,
                "Loki wins: keying on the target doesn't make a forged line less believable"),
            case("n5-target-claims-earlier", Some("target-pinned.dwschema"), TARGET, "policy-target.dw", "t-n5-claims-1m", Deny,
                "claiming the approval was one minute ago doesn't reopen a closed window"),
            case("n5-target-claims-later", Some("target-pinned.dwschema"), TARGET, "policy-target.dw", "t-n5-claims-1h", Allow,
                "claiming an hour has passed doesn't close an open one"),
        ],
    ),
];

pub fn run(args: &[&str]) -> i32 {
    let wrong: Vec<&str> = match args {
        [] => Vec::new(),
        ["--wrong", list] => list.split(',').collect(),
        _ => {
            eprintln!("usage: cargo xtask lab4 [--wrong NAME,NAME]");
            return 2;
        }
    };
    let dogwood = std::env::var("DOGWOOD").unwrap_or_else(|_| "dogwood".into());
    let version = Command::new(&dogwood).arg("--version").output().ok().filter(|o| o.status.success());
    let Some(version) = version else {
        eprintln!("error: the dogwood CLI was not found; install it with `cargo install dogwood-cli` or set DOGWOOD");
        return 1;
    };
    println!("== Lab 4: Loki versus the Norns  ({})", String::from_utf8_lossy(&version.stdout).trim());

    let mut failures = 0;
    for (group, cases) in CASES {
        println!("\n== {group}");
        for c in *cases {
            let expect = if wrong.contains(&c.name) { flip(c.expect) } else { c.expect };
            let got = replay(&dogwood, c);
            let verdict = if got == Ok(expect) { "PASS" } else { "FAIL" };
            if verdict == "FAIL" {
                failures += 1;
            }
            let got = match got {
                Ok(v) => format!("{v:?}"),
                Err(e) => format!("error: {e}"),
            };
            println!("  {verdict}  {:<26} predicted {:<5} got {got:<5}  {}", c.name, format!("{expect:?}"), c.why);
        }
    }
    println!("\n{}", if failures == 0 { "Lab 4: all predictions held.".to_string() } else { format!("Lab 4: {failures} prediction(s) failed.") });
    i32::from(failures != 0)
}

fn flip(v: Verdict) -> Verdict {
    if v == Allow { Deny } else { Allow }
}

/// The verdict on the last request in the trace.
fn replay(dogwood: &str, c: &Case) -> Result<Verdict, String> {
    let mut cmd = Command::new(dogwood);
    cmd.arg("replay").arg("--format").arg("json");
    if let Some(events) = c.events {
        cmd.arg("--event-schema").arg(format!("{DIR}/event-schemas/{events}"));
    }
    cmd.arg("--policy-schema").arg(format!("{DIR}/{}", c.cedar))
        .arg("--trace").arg(format!("{DIR}/traces/{}.log", c.trace))
        .arg(format!("{DIR}/{}", c.policy));
    let out = cmd.output().map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("no output").to_string())?;
    let last = json["verdicts"].as_array().and_then(|v| v.last()).ok_or("no verdicts")?;
    if let Some(err) = last["errors"].as_array().and_then(|e| e.first()) {
        return Err(err.to_string());
    }
    match last["verdict"].as_str() {
        Some("allow") => Ok(Allow),
        Some("deny") => Ok(Deny),
        other => Err(format!("unexpected verdict {other:?}")),
    }
}
