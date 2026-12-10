//! Odin's approval inbox: requests from the feed, decisions to the out file.

use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use asgard_core::{Choice, Core, Effect, Event, Inbox, Request, ViewModel};
use crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::feed::{Tail, append};
use crate::{Key, next_key, now};

/// What the keyboard is doing: choosing a request, or typing a rejection reason.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Browse,
    Reason { id: String, text: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Move(isize),
    Send(Event),
    StartReason(String),
    Type(Mode),
    CancelReason,
    Nothing,
}

pub fn on_key(key: KeyCode, view: &ViewModel, selected: usize, mode: &Mode) -> Action {
    match mode {
        Mode::Browse => {
            let card = view.pending.get(selected);
            let offered = |c: Choice| card.is_some_and(|card| card.choices.contains(&c));
            match key {
                KeyCode::Char('q') | KeyCode::Esc => Action::Quit,
                KeyCode::Up | KeyCode::Char('k') => Action::Move(-1),
                KeyCode::Down | KeyCode::Char('j') => Action::Move(1),
                KeyCode::Char('a') if offered(Choice::Approve) => Action::Send(Event::Approve { id: card.unwrap().id.clone() }),
                KeyCode::Char('r') if offered(Choice::Reject) => Action::StartReason(card.unwrap().id.clone()),
                _ => Action::Nothing,
            }
        }
        Mode::Reason { id, text } => match key {
            KeyCode::Esc => Action::CancelReason,
            KeyCode::Enter => Action::Send(Event::Reject { id: id.clone(), reason: text.clone() }),
            KeyCode::Backspace => {
                let mut t = text.clone();
                t.pop();
                Action::Type(Mode::Reason { id: id.clone(), text: t })
            }
            KeyCode::Char(c) => Action::Type(Mode::Reason { id: id.clone(), text: format!("{text}{c}") }),
            _ => Action::Nothing,
        },
    }
}

pub fn draw(frame: &mut Frame, view: &ViewModel, selected: usize, mode: &Mode, feed_note: Option<&str>) {
    let [header, pending, decided, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(5), Constraint::Length(8), Constraint::Length(2)]).areas(frame.area());
    frame.render_widget(
        Line::from(vec![Span::from(" Approval inbox ").bold(), Span::from(format!(" signed in as {}  ·  t = {}", view.me, view.now))]),
        header,
    );
    let items: Vec<ListItem> = view
        .pending
        .iter()
        .map(|c| {
            let who = c.on_behalf_of.as_ref().map_or(c.requested_by.clone(), |p| format!("{} for {p}", c.requested_by));
            let mut lines = vec![
                Line::from(vec![Span::from(format!("{}  ", c.id)).dim(), Span::from(c.summary.clone()).bold(), Span::from(format!("   {} s left", c.seconds_left))]),
                Line::from(format!("    from {who}, rule {}", c.rule)).dim(),
            ];
            if let Some(n) = &c.note {
                lines.push(Line::from(format!("    {n}")).italic());
            }
            ListItem::new(lines)
        })
        .collect();
    let mut state = ListState::default().with_selected((!view.pending.is_empty()).then_some(selected));
    frame.render_stateful_widget(
        List::new(items)
            .block(Block::bordered().title(format!(" Waiting for you ({}) ", view.pending.len())))
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
            .highlight_symbol("> "),
        pending,
        &mut state,
    );
    let done: Vec<ListItem> = view.decided.iter().map(|d| ListItem::new(format!("{}  {}  {}", d.id, d.summary, d.outcome))).collect();
    frame.render_widget(List::new(done).block(Block::bordered().title(" Decided ")), decided);
    let help = match mode {
        Mode::Browse => "up/down select   a approve   r reject   q quit".to_string(),
        Mode::Reason { id, text } => format!("Reason for rejecting {id}: {text}_   (Enter sends, Esc cancels)"),
    };
    let status = view.notice.as_deref().or(feed_note).unwrap_or("");
    frame.render_widget(Paragraph::new(vec![Line::from(status).italic(), Line::from(help).dim()]), footer);
}

pub struct Shell {
    pub core: Core<Inbox>,
    pub out: PathBuf,
}

impl Shell {
    pub fn send(&self, e: Event) -> io::Result<()> {
        for effect in self.core.process_event(e) {
            match effect {
                // The screen redraws on every loop.
                Effect::Render(_) => {}
                Effect::Publish(req) => append(&self.out, &req.operation.0)?,
            }
        }
        Ok(())
    }
}

pub fn run(terminal: &mut DefaultTerminal, shell: &Shell, mut feed: Tail) -> io::Result<()> {
    let (mut selected, mut mode) = (0usize, Mode::default());
    let mut note: Option<String> = None;
    let mut last_tick = Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now);
    loop {
        if last_tick.elapsed() >= Duration::from_secs(1) {
            shell.send(Event::Tick { now: now() })?;
            last_tick = Instant::now();
        }
        let (reqs, bad) = feed.poll::<Request>();
        note = bad.or(note);
        for r in reqs {
            shell.send(Event::Arrived(r))?;
        }
        let view = shell.core.view();
        selected = selected.min(view.pending.len().saturating_sub(1));
        terminal.draw(|f| draw(f, &view, selected, &mode, note.as_deref()))?;
        let Some(Key(key)) = next_key()? else { continue };
        match on_key(key, &view, selected, &mode) {
            Action::Quit => return Ok(()),
            Action::Move(d) => selected = selected.saturating_add_signed(d).min(view.pending.len().saturating_sub(1)),
            Action::Send(e) => {
                mode = Mode::Browse;
                shell.send(e)?;
            }
            Action::StartReason(id) => mode = Mode::Reason { id, text: String::new() },
            Action::Type(m) => mode = m,
            Action::CancelReason => mode = Mode::Browse,
            Action::Nothing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen;

    fn req(id: &str, by: &str) -> Request {
        serde_json::from_str(&format!(r#"{{"id":"{id}","action":"LooseMistletoe","target":"baldr","requested_by":"{by}","on_behalf_of":null,"rule":"asgard/mistletoe-needs-odin","requested_at":100,"expires_at":400}}"#)).unwrap()
    }

    fn shell_with(reqs: &[Request], me: &str) -> Shell {
        let shell = Shell { core: Core::new(), out: PathBuf::from("/dev/null") };
        shell.send(Event::SignedIn { name: me.into() }).unwrap();
        shell.send(Event::Tick { now: 100 }).unwrap();
        for r in reqs {
            shell.send(Event::Arrived(r.clone())).unwrap();
        }
        shell
    }

    #[test]
    fn keys_offer_only_the_choices_the_core_lists() {
        let shell = shell_with(&[req("r1", "loki")], "odin");
        let v = shell.core.view();
        assert_eq!(on_key(KeyCode::Char('a'), &v, 0, &Mode::Browse), Action::Send(Event::Approve { id: "r1".into() }));
        assert_eq!(on_key(KeyCode::Char('r'), &v, 0, &Mode::Browse), Action::StartReason("r1".into()));
        let own = shell_with(&[req("r1", "loki")], "loki");
        assert_eq!(on_key(KeyCode::Char('a'), &own.core.view(), 0, &Mode::Browse), Action::Nothing, "no approve key for your own request");
    }

    #[test]
    fn a_reason_is_typed_then_sent() {
        let v = ViewModel::default();
        let mut mode = Mode::Reason { id: "r1".into(), text: String::new() };
        for c in "no".chars() {
            let Action::Type(m) = on_key(KeyCode::Char(c), &v, 0, &mode) else { panic!() };
            mode = m;
        }
        assert_eq!(on_key(KeyCode::Enter, &v, 0, &mode), Action::Send(Event::Reject { id: "r1".into(), reason: "no".into() }));
        assert_eq!(on_key(KeyCode::Esc, &v, 0, &mode), Action::CancelReason);
    }

    #[test]
    fn draws_the_pending_request_and_its_countdown() {
        let shell = shell_with(&[req("r1", "loki")], "odin");
        let s = screen(|f| draw(f, &shell.core.view(), 0, &Mode::Browse, None));
        for want in ["signed in as odin", "Waiting for you (1)", "LooseMistletoe baldr", "300 s left", "from loki"] {
            assert!(s.contains(want), "screen lacks {want:?}");
        }
        shell.send(Event::Approve { id: "r1".into() }).unwrap();
        let s = screen(|f| draw(f, &shell.core.view(), 0, &Mode::Browse, None));
        assert!(s.contains("approved by odin") && s.contains("Waiting for you (0)"));
    }
}
