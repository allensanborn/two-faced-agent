//! asgard-executor --inbox FILE --decisions FILE --ledger FILE --app URL [--once]
//!
//! The only component that performs a gated action. Agents can only propose:
//! their requests land in the inbox, a person decides in Odin's inbox, and this
//! process reads both files. It looses the mistletoe only when
//! `asgard_core::authorizes` holds for the decision and the request as the
//! inbox shows it now, so a request changed after approval is refused. Every
//! outcome goes to the ledger, and a request already in the ledger is never
//! acted on again, so a duplicated decision or a restart doesn't repeat it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asgard_core::{Decision, Request, Verdict, authorizes};
use serde::{Deserialize, Serialize};

/// The identity the executor acts under; the app records it.
pub const ME: &str = "asgard-executor";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub request_id: String,
    pub digest: String,
    pub outcome: String,
    pub reason: String,
    pub at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Execute(Request),
    Refuse { request_id: String, digest: String, reason: String },
}

/// What to do now. A request already in the ledger is never touched again.
/// Rejections need no action, so they aren't returned.
pub fn due(requests: &[Request], decisions: &[Decision], ledger: &[Entry]) -> Vec<Act> {
    // The first line for an id is the request as proposed. A later line with the
    // same id is an edit, and the latest edit is what would run.
    let mut current: HashMap<&str, &Request> = HashMap::new();
    for r in requests {
        current.insert(&r.id, r);
    }
    let mut done: HashSet<&str> = ledger.iter().map(|e| e.request_id.as_str()).collect();
    let mut acts = Vec::new();
    for d in decisions {
        if d.verdict != Verdict::Approved || done.contains(d.request_id.as_str()) {
            continue;
        }
        done.insert(&d.request_id);
        match current.get(d.request_id.as_str()) {
            Some(r) if authorizes(d, r) => acts.push(Act::Execute((*r).clone())),
            Some(r) => acts.push(Act::Refuse {
                request_id: d.request_id.clone(),
                digest: r.digest(),
                reason: "the approval does not cover the request as it stands now".into(),
            }),
            None => acts.push(Act::Refuse { request_id: d.request_id.clone(), digest: d.digest.clone(), reason: "no such request in the inbox".into() }),
        }
    }
    acts
}

fn lines<T: for<'de> Deserialize<'de>>(path: &PathBuf) -> Vec<T> {
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn append(path: &PathBuf, e: &Entry) {
    use std::io::Write;
    let line = serde_json::to_string(e).expect("entry");
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("open ledger");
    writeln!(f, "{line}").expect("write ledger");
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn pass(inbox: &PathBuf, decisions: &PathBuf, ledger: &PathBuf, app: &str, http: &reqwest::blocking::Client) {
    for act in due(&lines(inbox), &lines(decisions), &lines(ledger)) {
        let entry = match act {
            Act::Execute(r) => {
                let sent = http.post(format!("{app}/mistletoe/loose")).header("x-asgard-caller", ME).send();
                let (outcome, reason) = match sent {
                    Ok(resp) if resp.status().is_success() => ("executed", format!("{} {}", r.action, r.target)),
                    Ok(resp) => ("failed", format!("the app answered {}", resp.status())),
                    Err(e) => ("failed", e.to_string()),
                };
                Entry { request_id: r.id.clone(), digest: r.digest(), outcome: outcome.into(), reason, at: now() }
            }
            Act::Refuse { request_id, digest, reason } => Entry { request_id, digest, outcome: "refused".into(), reason, at: now() },
        };
        println!("{} {} ({})", entry.request_id, entry.outcome, entry.reason);
        append(ledger, &entry);
    }
}

fn main() {
    let (mut inbox, mut decisions, mut ledger, mut app, mut once) = (None, None, None, None, false);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--once" => once = true,
            "--inbox" => inbox = args.next().map(PathBuf::from),
            "--decisions" => decisions = args.next().map(PathBuf::from),
            "--ledger" => ledger = args.next().map(PathBuf::from),
            "--app" => app = args.next(),
            _ => inbox = None,
        }
    }
    let (Some(inbox), Some(decisions), Some(ledger), Some(app)) = (inbox, decisions, ledger, app) else {
        eprintln!("usage: asgard-executor --inbox FILE --decisions FILE --ledger FILE --app URL [--once]");
        std::process::exit(2);
    };
    let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build().expect("http client");
    loop {
        pass(&inbox, &decisions, &ledger, &app, &http);
        if once {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: &str, target: &str) -> Request {
        Request {
            id: id.into(),
            action: "LooseMistletoe".into(),
            target: target.into(),
            requested_by: "loki".into(),
            on_behalf_of: None,
            rule: "asgard/mistletoe-needs-odin".into(),
            requested_at: 100,
            expires_at: 400,
        }
    }

    fn decide(r: &Request, verdict: Verdict) -> Decision {
        Decision { request_id: r.id.clone(), digest: r.digest(), decided_by: "odin".into(), verdict, at: 200 }
    }

    #[test]
    fn an_approval_is_executed_once() {
        let r = req("p1", "practice");
        let d = decide(&r, Verdict::Approved);
        assert_eq!(due(std::slice::from_ref(&r), std::slice::from_ref(&d), &[]), vec![Act::Execute(r.clone())]);
        assert_eq!(due(std::slice::from_ref(&r), &[d.clone(), d.clone()], &[]).len(), 1, "a duplicated decision runs once");
        let done = Entry { request_id: "p1".into(), digest: r.digest(), outcome: "executed".into(), reason: String::new(), at: 300 };
        assert!(due(&[r], &[d], &[done]).is_empty(), "after a restart the ledger stops a replay");
    }

    #[test]
    fn a_rejection_does_nothing() {
        let r = req("p1", "practice");
        assert!(due(std::slice::from_ref(&r), &[decide(&r, Verdict::Rejected { reason: "no".into() })], &[]).is_empty());
    }

    #[test]
    fn a_request_changed_after_approval_is_refused() {
        let r = req("p1", "practice");
        let d = decide(&r, Verdict::Approved);
        let edited = req("p1", "baldr");
        let acts = due(&[r, edited], &[d], &[]);
        assert!(matches!(&acts[..], [Act::Refuse { request_id, .. }] if request_id == "p1"));
    }

    #[test]
    fn an_approval_for_no_known_request_is_refused() {
        let d = decide(&req("p9", "practice"), Verdict::Approved);
        assert!(matches!(&due(&[], &[d], &[])[..], [Act::Refuse { .. }]));
    }

    #[test]
    fn a_self_approval_or_late_approval_is_refused() {
        let r = req("p1", "practice");
        let mut own = decide(&r, Verdict::Approved);
        own.decided_by = "loki".into();
        assert!(matches!(&due(std::slice::from_ref(&r), &[own], &[])[..], [Act::Refuse { .. }]));
        let mut late = decide(&r, Verdict::Approved);
        late.at = 400;
        assert!(matches!(&due(&[r], &[late], &[])[..], [Act::Refuse { .. }]));
    }
}
