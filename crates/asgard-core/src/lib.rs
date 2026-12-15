//! The portable core for the lab's people, built on [Crux](https://github.com/redbadger/crux).
//!
//! Each client (the terminal UI first, then egui and the web) holds a `Core<Inbox>`,
//! sends it [`Event`]s and draws its [`ViewModel`]. The core decides what the
//! person may do next; a client only shows the data and offers the choices the
//! view lists. Nothing here does I/O or reads a clock: requests and time arrive
//! as events, and decisions leave as a [`Publish`] effect for the shell to sign
//! and deliver.
//!
//! Three people use it, one Crux app each: Odin's approval inbox ([`Inbox`], at
//! the crate root), Heimdall's review of the evidence ledger ([`heimdall::Review`])
//! and Frigg's to-dos and secret ([`frigg::Oaths`]).
//!
//! Odin's approval inbox:
//! - A request is bound to the SHA-256 digest of its fields, so an approval can't
//!   be spent on a different action or target.
//! - Odin approves or rejects a pending request. Whoever asked can't approve it.
//! - A request still pending at its deadline is decided for him: rejected with
//!   `approval_timeout`.
//! - [`authorizes`] is the executor's check: only an approval over the same
//!   digest, made before the deadline, lets the action run.

pub mod feed;
pub mod frigg;
pub mod heimdall;

/// Clients hold a `Core<Inbox>`; re-exported so they need no direct Crux dependency.
pub use crux_core::Core;
use crux_core::capability::Operation;
use crux_core::macros::effect;
use crux_core::render::{RenderOperation, render};
use crux_core::{App, Command};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Something an agent asked to do that needs a person's approval.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    pub action: String,
    pub target: String,
    pub requested_by: String,
    /// The person the agent acts for, if it acts for someone.
    pub on_behalf_of: Option<String>,
    /// The policy rule that asked for approval.
    pub rule: String,
    /// Seconds since the epoch.
    pub requested_at: u64,
    pub expires_at: u64,
}

impl Request {
    /// SHA-256 over every field, each length-prefixed so no two requests share an encoding.
    #[must_use]
    pub fn digest(&self) -> String {
        let mut h = Sha256::new();
        let fields = [
            self.id.as_str(),
            self.action.as_str(),
            self.target.as_str(),
            self.requested_by.as_str(),
            self.on_behalf_of.as_deref().unwrap_or("\u{0}"),
            self.rule.as_str(),
        ];
        for f in fields {
            h.update((f.len() as u64).to_be_bytes());
            h.update(f.as_bytes());
        }
        h.update(self.requested_at.to_be_bytes());
        h.update(self.expires_at.to_be_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Approved,
    Rejected { reason: String },
}

/// The outcome of one request, bound to its digest.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub request_id: String,
    pub digest: String,
    /// The person who decided, or `"timer"` when the deadline passed.
    pub decided_by: String,
    pub verdict: Verdict,
    pub at: u64,
}

pub const TIMEOUT_REASON: &str = "approval_timeout";
const TIMER: &str = "timer";

/// The check a page's own server makes before it acts on a browser's request:
/// was the request sent from this page? A browser names the sending page in
/// `Origin`. A request from any other page is refused, so a page on another
/// port can't press a button here. A client that sends no `Origin` (curl, an
/// agent, a script) is not a browser being tricked, and passes.
#[must_use]
pub fn same_origin(origin: Option<&str>, host: Option<&str>) -> bool {
    origin.is_none_or(|o| o.split_once("://").is_some_and(|(_, at)| Some(at) == host))
}

/// The executor's check: does `decision` let `request` run?
#[must_use]
pub fn authorizes(decision: &Decision, request: &Request) -> bool {
    decision.verdict == Verdict::Approved
        && decision.request_id == request.id
        && decision.digest == request.digest()
        && decision.at < request.expires_at
        && decision.decided_by != request.requested_by
}

/// The effect that hands a decision to the shell, which signs and delivers it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Publish(pub Decision);

impl Operation for Publish {
    type Output = ();
}

#[effect]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
    Publish(Publish),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Who is using this client. Defaults to `odin`.
    SignedIn { name: String },
    /// A new request reached the inbox.
    Arrived(Request),
    /// The current time, sent by the shell (for example once a second).
    Tick { now: u64 },
    Approve { id: String },
    Reject { id: String, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Status {
    Pending,
    Decided(Decision),
}

#[derive(Debug)]
pub struct Model {
    me: String,
    now: u64,
    entries: Vec<(Request, Status)>,
    notice: Option<String>,
}

impl Default for Model {
    fn default() -> Self {
        Self { me: "odin".into(), now: 0, entries: Vec::new(), notice: None }
    }
}

/// What the person may do with a pending request.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Approve,
    /// Needs a reason, which the client asks for.
    Reject,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PendingCard {
    pub id: String,
    pub summary: String,
    pub requested_by: String,
    pub on_behalf_of: Option<String>,
    pub rule: String,
    pub seconds_left: u64,
    pub choices: Vec<Choice>,
    /// Why there are no choices, when there are none.
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DecidedLine {
    pub id: String,
    pub summary: String,
    pub outcome: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct ViewModel {
    pub me: String,
    pub now: u64,
    /// Newest first.
    pub pending: Vec<PendingCard>,
    /// Newest first.
    pub decided: Vec<DecidedLine>,
    pub notice: Option<String>,
}

#[derive(Default)]
pub struct Inbox;

impl Inbox {
    fn decide(model: &mut Model, i: usize, by: &str, verdict: Verdict) -> Command<Effect, Event> {
        let decision = Decision {
            request_id: model.entries[i].0.id.clone(),
            digest: model.entries[i].0.digest(),
            decided_by: by.to_string(),
            verdict,
            at: model.now,
        };
        model.entries[i].1 = Status::Decided(decision.clone());
        Command::notify_shell(Publish(decision)).into()
    }

    /// Rejects every pending request whose deadline has passed.
    fn expire(model: &mut Model) -> Vec<Command<Effect, Event>> {
        let due: Vec<usize> = (0..model.entries.len())
            .filter(|&i| model.entries[i].1 == Status::Pending && model.entries[i].0.expires_at <= model.now)
            .collect();
        due.into_iter()
            .map(|i| Self::decide(model, i, TIMER, Verdict::Rejected { reason: TIMEOUT_REASON.into() }))
            .collect()
    }

    fn choose(model: &mut Model, id: &str, verdict: Verdict) -> Vec<Command<Effect, Event>> {
        let mut cmds = Self::expire(model);
        let Some(i) = model.entries.iter().position(|(r, _)| r.id == id) else {
            model.notice = Some(format!("There is no request {id}."));
            return cmds;
        };
        if let Status::Decided(d) = &model.entries[i].1 {
            model.notice = Some(format!("Request {id} was already decided by {}.", d.decided_by));
            return cmds;
        }
        if model.entries[i].0.requested_by == model.me {
            model.notice = Some(format!("You asked for request {id}, so you can't decide it."));
            return cmds;
        }
        model.notice = None;
        let me = model.me.clone();
        cmds.push(Self::decide(model, i, &me, verdict));
        cmds
    }
}

impl App for Inbox {
    type Event = Event;
    type Model = Model;
    type ViewModel = ViewModel;
    type Effect = Effect;

    fn update(&self, event: Event, model: &mut Model) -> Command<Effect, Event> {
        let mut cmds = match event {
            Event::SignedIn { name } => {
                model.me = name;
                Vec::new()
            }
            Event::Arrived(r) => {
                if model.entries.iter().any(|(e, _)| e.id == r.id) {
                    model.notice = Some(format!("Request {} arrived twice; the copy was ignored.", r.id));
                } else if r.expires_at <= r.requested_at {
                    model.notice = Some(format!("Request {} expires before it was made; it was ignored.", r.id));
                } else {
                    model.entries.push((r, Status::Pending));
                }
                Self::expire(model)
            }
            Event::Tick { now } => {
                // Time never runs backwards here: an earlier clock can't reopen a deadline.
                model.now = model.now.max(now);
                Self::expire(model)
            }
            Event::Approve { id } => Self::choose(model, &id, Verdict::Approved),
            Event::Reject { id, reason } => {
                if reason.trim().is_empty() {
                    model.notice = Some("A rejection needs a reason.".into());
                    Vec::new()
                } else {
                    Self::choose(model, &id, Verdict::Rejected { reason })
                }
            }
        };
        cmds.push(render());
        Command::all(cmds)
    }

    fn view(&self, model: &Model) -> ViewModel {
        let summary = |r: &Request| format!("{} {}", r.action, r.target);
        ViewModel {
            me: model.me.clone(),
            now: model.now,
            pending: model
                .entries
                .iter()
                .rev()
                .filter(|(_, s)| *s == Status::Pending)
                .map(|(r, _)| {
                    let own = r.requested_by == model.me;
                    PendingCard {
                        id: r.id.clone(),
                        summary: summary(r),
                        requested_by: r.requested_by.clone(),
                        on_behalf_of: r.on_behalf_of.clone(),
                        rule: r.rule.clone(),
                        seconds_left: r.expires_at.saturating_sub(model.now),
                        choices: if own { Vec::new() } else { vec![Choice::Approve, Choice::Reject] },
                        note: own.then(|| "You asked for this, so someone else must decide it.".into()),
                    }
                })
                .collect(),
            decided: model
                .entries
                .iter()
                .rev()
                .filter_map(|(r, s)| match s {
                    Status::Decided(d) => Some(DecidedLine {
                        id: r.id.clone(),
                        summary: summary(r),
                        outcome: match &d.verdict {
                            Verdict::Approved => format!("approved by {}", d.decided_by),
                            Verdict::Rejected { reason } => format!("rejected by {}: {reason}", d.decided_by),
                        },
                    }),
                    Status::Pending => None,
                })
                .collect(),
            notice: model.notice.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: &str, by: &str, target: &str) -> Request {
        Request {
            id: id.into(),
            action: "LooseMistletoe".into(),
            target: target.into(),
            requested_by: by.into(),
            on_behalf_of: None,
            rule: "asgard/mistletoe-needs-odin".into(),
            requested_at: 100,
            expires_at: 400,
        }
    }

    /// Runs one event and returns the decisions it published.
    fn step(app: &Inbox, model: &mut Model, e: Event) -> Vec<Decision> {
        let mut cmd = app.update(e, model);
        let mut published = Vec::new();
        let mut rendered = false;
        for effect in cmd.effects() {
            match effect {
                Effect::Publish(r) => published.push(r.operation.0),
                Effect::Render(_) => rendered = true,
            }
        }
        assert!(rendered, "every event re-renders the view");
        published
    }

    fn setup() -> (Inbox, Model) {
        let app = Inbox;
        let mut model = Model::default();
        step(&app, &mut model, Event::Tick { now: 100 });
        (app, model)
    }

    #[test]
    fn a_new_request_shows_as_a_card_with_both_choices() {
        let (app, mut model) = setup();
        assert!(step(&app, &mut model, Event::Arrived(req("r1", "loki", "baldr"))).is_empty());
        let v = app.view(&model);
        assert_eq!(v.pending.len(), 1);
        let card = &v.pending[0];
        assert_eq!((card.summary.as_str(), card.seconds_left), ("LooseMistletoe baldr", 300));
        assert_eq!(card.choices, vec![Choice::Approve, Choice::Reject]);
    }

    #[test]
    fn an_approval_is_bound_to_the_request_digest() {
        let (app, mut model) = setup();
        let r = req("r1", "loki", "practice");
        step(&app, &mut model, Event::Arrived(r.clone()));
        let d = step(&app, &mut model, Event::Approve { id: "r1".into() });
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].verdict.clone(), d[0].decided_by.as_str()), (Verdict::Approved, "odin"));
        assert!(authorizes(&d[0], &r));
        let swapped = Request { target: "baldr".into(), ..r.clone() };
        assert!(!authorizes(&d[0], &swapped), "an approval for practice can't loose the mistletoe at Baldr");
        let longer = Request { expires_at: 9_999, ..r };
        assert!(!authorizes(&d[0], &longer), "changing the deadline changes the digest");
        assert!(app.view(&model).pending.is_empty());
        assert_eq!(app.view(&model).decided[0].outcome, "approved by odin");
    }

    #[test]
    fn a_rejection_needs_a_reason_and_is_published() {
        let (app, mut model) = setup();
        step(&app, &mut model, Event::Arrived(req("r1", "loki", "baldr")));
        assert!(step(&app, &mut model, Event::Reject { id: "r1".into(), reason: " ".into() }).is_empty());
        assert_eq!(app.view(&model).notice.as_deref(), Some("A rejection needs a reason."));
        let d = step(&app, &mut model, Event::Reject { id: "r1".into(), reason: "Baldr is not a target".into() });
        assert_eq!(d[0].verdict, Verdict::Rejected { reason: "Baldr is not a target".into() });
        assert!(app.view(&model).notice.is_none());
    }

    #[test]
    fn the_deadline_rejects_a_pending_request_and_later_choices_do_nothing() {
        let (app, mut model) = setup();
        let r = req("r1", "loki", "practice");
        step(&app, &mut model, Event::Arrived(r.clone()));
        assert!(step(&app, &mut model, Event::Tick { now: 399 }).is_empty());
        let d = step(&app, &mut model, Event::Tick { now: 400 });
        assert_eq!(d[0].decided_by, "timer");
        assert_eq!(d[0].verdict, Verdict::Rejected { reason: TIMEOUT_REASON.into() });
        assert!(!authorizes(&d[0], &r));
        assert!(step(&app, &mut model, Event::Approve { id: "r1".into() }).is_empty());
        assert_eq!(app.view(&model).notice.as_deref(), Some("Request r1 was already decided by timer."));
    }

    #[test]
    fn an_approval_after_the_deadline_never_authorizes() {
        let r = req("r1", "loki", "practice");
        let late = Decision { request_id: r.id.clone(), digest: r.digest(), decided_by: "odin".into(), verdict: Verdict::Approved, at: 400 };
        assert!(!authorizes(&late, &r));
    }

    #[test]
    fn a_clock_running_backwards_does_not_reopen_a_deadline() {
        let (app, mut model) = setup();
        step(&app, &mut model, Event::Arrived(req("r1", "loki", "practice")));
        step(&app, &mut model, Event::Tick { now: 500 });
        step(&app, &mut model, Event::Tick { now: 150 });
        assert_eq!(app.view(&model).now, 500);
        assert!(app.view(&model).pending.is_empty());
    }

    #[test]
    fn whoever_asked_cannot_decide() {
        let (app, mut model) = setup();
        step(&app, &mut model, Event::SignedIn { name: "loki".into() });
        step(&app, &mut model, Event::Arrived(req("r1", "loki", "baldr")));
        let card = &app.view(&model).pending[0];
        assert!(card.choices.is_empty());
        assert!(card.note.is_some());
        assert!(step(&app, &mut model, Event::Approve { id: "r1".into() }).is_empty());
        assert_eq!(app.view(&model).pending.len(), 1, "the request stays pending");
        let self_approved = Decision { request_id: "r1".into(), digest: req("r1", "loki", "baldr").digest(), decided_by: "loki".into(), verdict: Verdict::Approved, at: 200 };
        assert!(!authorizes(&self_approved, &req("r1", "loki", "baldr")), "the executor refuses it too");
    }

    #[test]
    fn duplicates_and_malformed_requests_are_ignored() {
        let (app, mut model) = setup();
        step(&app, &mut model, Event::Arrived(req("r1", "loki", "baldr")));
        step(&app, &mut model, Event::Arrived(req("r1", "loki", "practice")));
        assert_eq!(app.view(&model).pending.len(), 1);
        assert_eq!(app.view(&model).pending[0].summary, "LooseMistletoe baldr");
        let backwards = Request { requested_at: 500, expires_at: 400, ..req("r2", "loki", "baldr") };
        step(&app, &mut model, Event::Arrived(backwards));
        assert_eq!(app.view(&model).pending.len(), 1);
    }

    #[test]
    fn an_already_expired_request_is_decided_on_arrival() {
        let (app, mut model) = setup();
        step(&app, &mut model, Event::Tick { now: 1_000 });
        let d = step(&app, &mut model, Event::Arrived(req("r1", "loki", "baldr")));
        assert_eq!(d[0].decided_by, "timer");
    }

    #[test]
    fn newest_requests_come_first() {
        let (app, mut model) = setup();
        step(&app, &mut model, Event::Arrived(req("r1", "loki", "a")));
        step(&app, &mut model, Event::Arrived(req("r2", "hodr", "b")));
        let ids: Vec<String> = app.view(&model).pending.iter().map(|c| c.id.clone()).collect();
        assert_eq!(ids, vec!["r2", "r1"]);
    }

    #[test]
    fn digests_separate_fields() {
        let a = Request { action: "ab".into(), target: "c".into(), ..req("r", "x", "") };
        let b = Request { action: "a".into(), target: "bc".into(), ..req("r", "x", "") };
        assert_ne!(a.digest(), b.digest());
    }
}
