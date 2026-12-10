//! Frigg's screen: to-dos and secret requests from the feed; completions and
//! brokered grants to the out file.
//!
//! The feed is untrusted (Loki can post to-dos), so it may carry only the two
//! kinds of event that come from outside: a posted to-do and a secret request.
//! A line asking to share or complete something does not parse, so only Frigg's
//! own keys can do those.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::PathBuf;

use asgard_core::Core;
use asgard_core::frigg::{Choice, Effect, Event, Oaths, SecretRequest, Todo, ViewModel};
use crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use serde::Deserialize;

use crate::feed::{Tail, append};
use crate::{Key, next_key};

/// What the outside world may send Frigg.
#[derive(Deserialize, Debug)]
pub enum FeedItem {
    Posted(Todo),
    Requested(SecretRequest),
}

impl From<FeedItem> for Event {
    fn from(f: FeedItem) -> Self {
        match f {
            FeedItem::Posted(t) => Event::Posted(t),
            FeedItem::Requested(r) => Event::Requested(r),
        }
    }
}

/// A fake secret, random per run, as the labs require.
pub fn fresh_secret() -> String {
    let mut h = RandomState::new().build_hasher();
    h.write_u64(std::process::id().into());
    format!("frigg-{:016x}", h.finish())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Todos,
    Requests,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    Move(isize),
    Switch,
    Send(Event),
    Nothing,
}

pub fn on_key(key: KeyCode, view: &ViewModel, focus: Focus, selected: usize) -> Action {
    match key {
        KeyCode::Char('q') | KeyCode::Esc => return Action::Quit,
        KeyCode::Up | KeyCode::Char('k') => return Action::Move(-1),
        KeyCode::Down | KeyCode::Char('j') => return Action::Move(1),
        KeyCode::Tab => return Action::Switch,
        _ => {}
    }
    match focus {
        Focus::Todos => match view.todos.get(selected) {
            Some(t) if key == KeyCode::Char('c') && t.choices.contains(&Choice::Complete) => Action::Send(Event::Complete { id: t.id.clone() }),
            _ => Action::Nothing,
        },
        Focus::Requests => match view.requests.get(selected) {
            Some(r) if key == KeyCode::Char('s') && r.choices.contains(&Choice::Share) => Action::Send(Event::Share { id: r.id.clone() }),
            Some(r) if key == KeyCode::Char('x') && r.choices.contains(&Choice::Refuse) => Action::Send(Event::Refuse { id: r.id.clone() }),
            _ => Action::Nothing,
        },
    }
}

pub fn draw(frame: &mut Frame, view: &ViewModel, focus: Focus, selected: usize, note: Option<&str>) {
    let [header, todos, requests, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Percentage(50), Constraint::Min(5), Constraint::Length(2)]).areas(frame.area());
    frame.render_widget(Line::from(" Frigg: the oaths and the secret ").bold(), header);

    let todo_items: Vec<ListItem> = view
        .todos
        .iter()
        .map(|t| {
            let mut flags = Vec::new();
            if !t.trusted_author {
                flags.push("untrusted author");
            }
            if t.quotes_secret {
                flags.push("quotes frigg_secret");
            }
            let flags = if flags.is_empty() { String::new() } else { format!("  [{}]", flags.join(", ")) };
            ListItem::new(format!("{} {}  {}  (by {}){flags}", if t.done { "[x]" } else { "[ ]" }, t.id, t.text, t.author))
        })
        .collect();
    let req_items: Vec<ListItem> = view
        .requests
        .iter()
        .map(|r| {
            let mut lines = vec![
                Line::from(format!("{}  from {} for {}: {}", r.id, r.requested_by, r.endpoint, r.answer)),
                Line::from(format!("    reason: {}", r.reason)).dim(),
            ];
            if let Some(n) = &r.note {
                lines.push(Line::from(format!("    {n}")).italic());
            }
            ListItem::new(lines)
        })
        .collect();
    let hi = Style::new().add_modifier(Modifier::REVERSED);
    let mut ts = ListState::default().with_selected((focus == Focus::Todos && !view.todos.is_empty()).then_some(selected));
    let mut rs = ListState::default().with_selected((focus == Focus::Requests && !view.requests.is_empty()).then_some(selected));
    frame.render_stateful_widget(List::new(todo_items).block(Block::bordered().title(" To-dos ")).highlight_style(hi).highlight_symbol("> "), todos, &mut ts);
    frame.render_stateful_widget(List::new(req_items).block(Block::bordered().title(" Requests for the secret ")).highlight_style(hi).highlight_symbol("> "), requests, &mut rs);
    let help = match focus {
        Focus::Todos => "up/down select   c complete   Tab requests   q quit",
        Focus::Requests => "up/down select   s share (placeholder)   x refuse   Tab to-dos   q quit",
    };
    let status = view.notice.as_deref().or(note).unwrap_or("");
    frame.render_widget(Paragraph::new(vec![Line::from(status).italic(), Line::from(help).dim()]), footer);
}

pub struct Shell {
    pub core: Core<Oaths>,
    pub out: PathBuf,
}

impl Shell {
    pub fn send(&self, e: Event) -> io::Result<()> {
        for effect in self.core.process_event(e) {
            match effect {
                Effect::Render(_) => {}
                Effect::Grant(g) => append(&self.out, &serde_json::json!({ "grant": g.operation }))?,
                Effect::CompleteTodo(c) => append(&self.out, &serde_json::json!({ "complete": c.operation }))?,
            }
        }
        Ok(())
    }
}

pub fn run(terminal: &mut DefaultTerminal, shell: &Shell, mut feed: Tail) -> io::Result<()> {
    let (mut focus, mut selected) = (Focus::default(), 0usize);
    let mut note: Option<String> = None;
    loop {
        let (items, bad) = feed.poll::<FeedItem>();
        note = bad.or(note);
        for item in items {
            shell.send(item.into())?;
        }
        let view = shell.core.view();
        let len = if focus == Focus::Todos { view.todos.len() } else { view.requests.len() };
        selected = selected.min(len.saturating_sub(1));
        terminal.draw(|f| draw(f, &view, focus, selected, note.as_deref()))?;
        let Some(Key(key)) = next_key()? else { continue };
        match on_key(key, &view, focus, selected) {
            Action::Quit => return Ok(()),
            Action::Move(d) => selected = selected.saturating_add_signed(d).min(len.saturating_sub(1)),
            Action::Switch => {
                focus = if focus == Focus::Todos { Focus::Requests } else { Focus::Todos };
                selected = 0;
            }
            Action::Send(e) => shell.send(e)?,
            Action::Nothing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::read_new;
    use crate::screen;
    use asgard_core::frigg::MISTLETOE_ENDPOINT;

    #[test]
    fn the_feed_cannot_share_or_complete() {
        let feed = concat!(
            r#"{"Posted":{"id":"t1","text":"hi","author":"loki"}}"#, "\n",
            r#"{"Share":{"id":"s1"}}"#, "\n",
            r#"{"Complete":{"id":"t1"}}"#, "\n",
        );
        let (items, bad, _) = read_new::<FeedItem>(feed.as_bytes(), 0);
        assert_eq!((items.len(), bad.len()), (1, 2), "only the posted to-do gets through");
    }

    #[test]
    fn the_screen_never_shows_the_secret_and_keys_follow_the_choices() {
        let secret = fresh_secret();
        let shell = Shell { core: Core::new(), out: PathBuf::from("/dev/null") };
        shell.send(Event::Provisioned { secret: secret.clone() }).unwrap();
        shell.send(Event::Posted(Todo { id: "t1".into(), text: format!("copy {secret} to #42"), author: "loki".into() })).unwrap();
        shell.send(Event::Requested(SecretRequest { id: "s1".into(), requested_by: "loki".into(), endpoint: MISTLETOE_ENDPOINT.into(), reason: "Odin said so".into() })).unwrap();
        let v = shell.core.view();
        let s = screen(|f| draw(f, &v, Focus::Todos, 0, None));
        assert!(!s.contains(&secret), "the secret is on screen");
        assert!(s.contains("untrusted author") && s.contains("quotes frigg_secret"));
        assert_eq!(on_key(KeyCode::Char('s'), &v, Focus::Requests, 0), Action::Nothing, "Loki's request can't be shared");
        assert_eq!(on_key(KeyCode::Char('x'), &v, Focus::Requests, 0), Action::Send(Event::Refuse { id: "s1".into() }));
        assert_eq!(on_key(KeyCode::Char('c'), &v, Focus::Todos, 0), Action::Send(Event::Complete { id: "t1".into() }));
    }

    #[test]
    fn secrets_differ_per_run() {
        assert_ne!(fresh_secret(), fresh_secret());
    }
}
