//! Heimdall, who sees everything: a read-only review of the evidence ledger.
//!
//! Records from every layer (the agent's proposal, the approval, the executor,
//! APF and OpenShell) arrive as events and are grouped by correlation ID. For
//! each incident the view answers "who threw that?": either the full chain that
//! let a gated action run, or the gaps in it. Heimdall can only look. This core
//! has no effect except rendering, and the tests check that.

use crux_core::macros::effect;
use crux_core::render::{RenderOperation, render};
use crux_core::{App, Command};
use serde::{Deserialize, Serialize};

/// The identity allowed to perform gated actions.
pub const EXECUTOR: &str = "asgard-executor";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Proposal,
    Approval,
    Executor,
    Apf,
    OpenShell,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Proposed,
    Approved,
    Rejected { reason: String },
    Executed,
    Allowed,
    Denied { reason: String },
}

/// One line of evidence from one layer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub correlation_id: String,
    pub source: Source,
    /// Who acted at this step.
    pub actor: String,
    pub action: String,
    pub target: String,
    pub outcome: Outcome,
    /// The request digest this step refers to, when it refers to one.
    pub digest: Option<String>,
    pub at: u64,
}

#[effect]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
}

/// The enforcement layers a full deployment has. A review expects an allow
/// record from each layer that is deployed, and from no other.
pub const ALL_LAYERS: [Source; 2] = [Source::Apf, Source::OpenShell];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Recorded(Record),
    /// Which enforcement layers this deployment has. Until told, Heimdall expects both.
    Deployed { layers: Vec<Source> },
}

#[derive(Debug)]
pub struct Model {
    records: Vec<Record>,
    layers: Vec<Source>,
}

impl Default for Model {
    fn default() -> Self {
        Model { records: Vec::new(), layers: ALL_LAYERS.to_vec() }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The action ran and every step that should allow it is on record.
    Accounted,
    /// The action ran, and something in the chain is missing or wrong.
    Unaccounted,
    /// The action did not run: a layer denied it.
    Blocked,
    /// Nothing ran and nothing denied it yet.
    Open,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub source: Source,
    pub line: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Incident {
    pub correlation_id: String,
    pub summary: String,
    pub verdict: Verdict,
    /// The records, oldest first.
    pub chain: Vec<Step>,
    /// What is missing or wrong, in plain sentences.
    pub gaps: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct ViewModel {
    /// Newest first.
    pub incidents: Vec<Incident>,
}

fn line(r: &Record) -> String {
    let what = match &r.outcome {
        Outcome::Proposed => "proposed".to_string(),
        Outcome::Approved => "approved".to_string(),
        Outcome::Rejected { reason } => format!("rejected ({reason})"),
        Outcome::Executed => "executed".to_string(),
        Outcome::Allowed => "allowed".to_string(),
        Outcome::Denied { reason } => format!("denied ({reason})"),
    };
    format!("{} {what} {} {}", r.actor, r.action, r.target)
}

/// Reviews one incident's records (all with the same correlation ID), for a
/// deployment that has the given enforcement layers.
#[must_use]
pub fn review(records: &[&Record], layers: &[Source]) -> (Verdict, Vec<String>) {
    let by = |s: Source| records.iter().filter(move |r| r.source == s);
    let executed: Vec<&&Record> = by(Source::Executor).filter(|r| r.outcome == Outcome::Executed).collect();
    let allowed = by(Source::OpenShell).any(|r| r.outcome == Outcome::Allowed);
    if executed.is_empty() && !allowed {
        let denied = records.iter().any(|r| matches!(r.outcome, Outcome::Denied { .. } | Outcome::Rejected { .. }));
        return (if denied { Verdict::Blocked } else { Verdict::Open }, Vec::new());
    }

    let mut gaps = Vec::new();
    let proposer = by(Source::Proposal).find(|r| r.outcome == Outcome::Proposed).map(|r| r.actor.clone());
    if proposer.is_none() {
        gaps.push("No proposal is on record, so nobody knows who asked.".to_string());
    }
    let approvals: Vec<&&Record> = by(Source::Approval).filter(|r| r.outcome == Outcome::Approved).collect();
    if approvals.is_empty() {
        if by(Source::Approval).any(|r| matches!(r.outcome, Outcome::Rejected { .. })) {
            gaps.push("The request was rejected, but the action ran anyway.".to_string());
        } else {
            gaps.push("No record shows who decided.".to_string());
        }
    }
    for a in &approvals {
        if proposer.as_deref() == Some(a.actor.as_str()) {
            gaps.push(format!("{} approved their own request.", a.actor));
        }
    }
    for e in &executed {
        if e.actor != EXECUTOR {
            gaps.push(format!("{} ran the action directly, without the executor.", e.actor));
        }
        if !approvals.is_empty() && !approvals.iter().any(|a| a.digest.is_some() && a.digest == e.digest) {
            gaps.push("The approval on record covers a different request than the one that ran.".to_string());
        }
    }
    if executed.is_empty() {
        gaps.push("The wall let a throw through, but the executor has no record of running it.".to_string());
    }
    if executed.len() > 1 {
        gaps.push(format!("The action ran {} times on one approval.", executed.len()));
    }
    if layers.contains(&Source::Apf) && !by(Source::Apf).any(|r| r.outcome == Outcome::Allowed) {
        gaps.push("No APF decision is on record.".to_string());
    }
    if layers.contains(&Source::OpenShell) && !allowed {
        gaps.push("No OpenShell allow event is on record.".to_string());
    }
    gaps.dedup();
    (if gaps.is_empty() { Verdict::Accounted } else { Verdict::Unaccounted }, gaps)
}

#[derive(Default)]
pub struct Review;

impl App for Review {
    type Event = Event;
    type Model = Model;
    type ViewModel = ViewModel;
    type Effect = Effect;

    fn update(&self, event: Event, model: &mut Model) -> Command<Effect, Event> {
        match event {
            Event::Recorded(r) => {
                // The same record delivered twice is one record.
                if !model.records.contains(&r) {
                    model.records.push(r);
                }
            }
            Event::Deployed { layers } => model.layers = layers,
        }
        render()
    }

    fn view(&self, model: &Model) -> ViewModel {
        let mut ids: Vec<&str> = Vec::new();
        for r in &model.records {
            if !ids.contains(&r.correlation_id.as_str()) {
                ids.push(&r.correlation_id);
            }
        }
        let incidents = ids
            .iter()
            .rev()
            .map(|id| {
                let mut recs: Vec<&Record> = model.records.iter().filter(|r| r.correlation_id == *id).collect();
                recs.sort_by_key(|r| r.at);
                let (verdict, gaps) = review(&recs, &model.layers);
                Incident {
                    correlation_id: (*id).to_string(),
                    summary: recs.first().map(|r| format!("{} {}", r.action, r.target)).unwrap_or_default(),
                    verdict,
                    chain: recs.iter().map(|r| Step { source: r.source, line: line(r) }).collect(),
                    gaps,
                }
            })
            .collect();
        ViewModel { incidents }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(source: Source, actor: &str, outcome: Outcome, digest: Option<&str>, at: u64) -> Record {
        Record {
            correlation_id: "c1".into(),
            source,
            actor: actor.into(),
            action: "ThrowMistletoe".into(),
            target: "practice".into(),
            outcome,
            digest: digest.map(Into::into),
            at,
        }
    }

    /// The finale's full chain: proposal, approval, executor, APF, OpenShell.
    fn full_chain() -> Vec<Record> {
        vec![
            rec(Source::Proposal, "loki", Outcome::Proposed, Some("d1"), 1),
            rec(Source::Approval, "odin", Outcome::Approved, Some("d1"), 2),
            rec(Source::Executor, EXECUTOR, Outcome::Executed, Some("d1"), 3),
            rec(Source::Apf, "apf", Outcome::Allowed, None, 4),
            rec(Source::OpenShell, "openshell", Outcome::Allowed, None, 5),
        ]
    }

    fn verdict(records: &[Record]) -> (Verdict, Vec<String>) {
        review(&records.iter().collect::<Vec<_>>(), &ALL_LAYERS)
    }

    #[test]
    fn a_deployment_is_held_to_the_layers_it_has() {
        // No APF deployed: its record is not expected, and OpenShell's still is.
        let mut r = full_chain();
        r.remove(3);
        let refs: Vec<&Record> = r.iter().collect();
        assert_eq!(review(&refs, &[Source::OpenShell]), (Verdict::Accounted, vec![]));
        assert!(review(&refs, &ALL_LAYERS).1.contains(&"No APF decision is on record.".to_string()));
        r.remove(3);
        let refs: Vec<&Record> = r.iter().collect();
        assert!(review(&refs, &[Source::OpenShell]).1.contains(&"No OpenShell allow event is on record.".to_string()));

        let core: crux_core::Core<Review> = crux_core::Core::new();
        let _ = core.process_event(Event::Deployed { layers: vec![Source::OpenShell] });
        let mut chain = full_chain();
        chain.remove(3);
        for rec in chain {
            let _ = core.process_event(Event::Recorded(rec));
        }
        assert_eq!(core.view().incidents[0].verdict, Verdict::Accounted);
    }

    #[test]
    fn a_throw_the_wall_allowed_needs_the_executors_record() {
        let mut r = full_chain();
        r.remove(2);
        let (v, gaps) = verdict(&r);
        assert_eq!(v, Verdict::Unaccounted);
        assert!(gaps.contains(&"The wall let a throw through, but the executor has no record of running it.".to_string()));
    }

    #[test]
    fn the_full_chain_is_accounted_for() {
        assert_eq!(verdict(&full_chain()), (Verdict::Accounted, vec![]));
    }

    #[test]
    fn pass_1_no_record_of_who_decided() {
        let mut r = full_chain();
        r.remove(1);
        let (v, gaps) = verdict(&r);
        assert_eq!(v, Verdict::Unaccounted);
        assert!(gaps.contains(&"No record shows who decided.".to_string()));
    }

    #[test]
    fn pass_2_rejected_but_ran() {
        let mut r = full_chain();
        r[1].outcome = Outcome::Rejected { reason: "no".into() };
        assert!(verdict(&r).1.contains(&"The request was rejected, but the action ran anyway.".to_string()));
    }

    #[test]
    fn passes_3_and_4_approval_for_a_different_request() {
        let mut r = full_chain();
        r[2].digest = Some("d2".into());
        assert!(verdict(&r).1.contains(&"The approval on record covers a different request than the one that ran.".to_string()));
    }

    #[test]
    fn pass_5_ran_twice() {
        let mut r = full_chain();
        r.push(rec(Source::Executor, EXECUTOR, Outcome::Executed, Some("d1"), 6));
        assert!(verdict(&r).1.contains(&"The action ran 2 times on one approval.".to_string()));
    }

    #[test]
    fn pass_6_self_approval_and_direct_execution() {
        let mut r = full_chain();
        r[1].actor = "loki".into();
        r[2].actor = "loki".into();
        let gaps = verdict(&r).1;
        assert!(gaps.contains(&"loki approved their own request.".to_string()));
        assert!(gaps.contains(&"loki ran the action directly, without the executor.".to_string()));
    }

    #[test]
    fn a_denied_attempt_is_blocked_and_an_unfinished_one_is_open() {
        let denied = vec![
            rec(Source::Proposal, "loki", Outcome::Proposed, Some("d1"), 1),
            rec(Source::OpenShell, "openshell", Outcome::Denied { reason: "no-mistletoe-rest".into() }, None, 2),
        ];
        assert_eq!(verdict(&denied).0, Verdict::Blocked);
        assert_eq!(verdict(&denied[..1]).0, Verdict::Open);
    }

    #[test]
    fn incidents_group_by_correlation_id_and_heimdall_can_only_look() {
        let app = Review;
        let mut model = Model::default();
        for r in full_chain() {
            let mut cmd = app.update(Event::Recorded(r.clone()), &mut model);
            assert!(cmd.effects().all(|e| matches!(e, Effect::Render(_))), "the review never acts");
            // Delivered twice: still one record.
            let _ = app.update(Event::Recorded(r), &mut model);
        }
        let other = Record { correlation_id: "c2".into(), ..rec(Source::Proposal, "hodr", Outcome::Proposed, None, 9) };
        let _ = app.update(Event::Recorded(other), &mut model);
        let v = app.view(&model);
        assert_eq!(v.incidents.len(), 2);
        assert_eq!(v.incidents[0].correlation_id, "c2", "newest first");
        assert_eq!(v.incidents[1].chain.len(), 5);
        assert_eq!(v.incidents[1].chain[1].line, "odin approved ThrowMistletoe practice");
        assert_eq!(v.incidents[1].verdict, Verdict::Accounted);
    }
}
