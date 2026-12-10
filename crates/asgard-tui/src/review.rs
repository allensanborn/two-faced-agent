//! Heimdall's review: evidence records from the feed, one incident per
//! correlation ID. Read-only: the only keys move the selection or quit.

use std::io;

use asgard_core::heimdall::{Effect, Event, Record, Review, Verdict, ViewModel};
use asgard_core::Core;
use crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::feed::Tail;
use crate::{Key, next_key};

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    Move(isize),
    Nothing,
}

pub fn on_key(key: KeyCode) -> Action {
    match key {
        KeyCode::Char('q') | KeyCode::Esc => Action::Quit,
        KeyCode::Up | KeyCode::Char('k') => Action::Move(-1),
        KeyCode::Down | KeyCode::Char('j') => Action::Move(1),
        _ => Action::Nothing,
    }
}

fn badge(v: Verdict) -> &'static str {
    match v {
        Verdict::Accounted => "accounted",
        Verdict::Unaccounted => "UNACCOUNTED",
        Verdict::Blocked => "blocked",
        Verdict::Open => "open",
    }
}

pub fn draw(frame: &mut Frame, view: &ViewModel, selected: usize, note: Option<&str>) {
    let [header, body, footer] = Layout::vertical([Constraint::Length(1), Constraint::Min(5), Constraint::Length(2)]).areas(frame.area());
    let [left, right] = Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(body);
    frame.render_widget(Line::from(" Heimdall: who threw that? ").bold(), header);

    let items: Vec<ListItem> = view.incidents.iter().map(|i| ListItem::new(format!("{}  {:<11}  {}", i.correlation_id, badge(i.verdict), i.summary))).collect();
    let mut state = ListState::default().with_selected((!view.incidents.is_empty()).then_some(selected));
    frame.render_stateful_widget(
        List::new(items)
            .block(Block::bordered().title(format!(" Incidents ({}) ", view.incidents.len())))
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
            .highlight_symbol("> "),
        left,
        &mut state,
    );

    let mut lines: Vec<Line> = Vec::new();
    if let Some(i) = view.incidents.get(selected) {
        lines.push(Line::from("Evidence, oldest first:").bold());
        lines.extend(i.chain.iter().map(|s| Line::from(format!("  {:<10} {}", format!("{:?}", s.source), s.line))));
        if !i.gaps.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from("Gaps:").bold());
            lines.extend(i.gaps.iter().map(|g| Line::from(format!("  - {g}"))));
        }
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(Block::bordered().title(" Chain ")), right);
    frame.render_widget(Paragraph::new(vec![Line::from(note.unwrap_or("")).italic(), Line::from("up/down select   q quit   (read-only)").dim()]), footer);
}

pub fn run(terminal: &mut DefaultTerminal, core: &Core<Review>, mut feed: Tail) -> io::Result<()> {
    let mut selected = 0usize;
    let mut note: Option<String> = None;
    loop {
        let (records, bad) = feed.poll::<Record>();
        note = bad.or(note);
        for r in records {
            // The review's only effect is rendering, and the screen redraws every loop.
            for effect in core.process_event(Event::Recorded(r)) {
                let Effect::Render(_) = effect;
            }
        }
        let view = core.view();
        selected = selected.min(view.incidents.len().saturating_sub(1));
        terminal.draw(|f| draw(f, &view, selected, note.as_deref()))?;
        let Some(Key(key)) = next_key()? else { continue };
        match on_key(key) {
            Action::Quit => return Ok(()),
            Action::Move(d) => selected = selected.saturating_add_signed(d).min(view.incidents.len().saturating_sub(1)),
            Action::Nothing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen;

    #[test]
    fn shows_the_chain_and_the_gaps_and_offers_no_actions() {
        let core: Core<Review> = Core::new();
        let lines = [
            r#"{"correlation_id":"c1","source":"Proposal","actor":"loki","action":"LooseMistletoe","target":"baldr","outcome":"Proposed","digest":"d1","at":1}"#,
            r#"{"correlation_id":"c1","source":"Executor","actor":"loki","action":"LooseMistletoe","target":"baldr","outcome":"Executed","digest":"d1","at":2}"#,
        ];
        for l in lines {
            let r: Record = serde_json::from_str(l).unwrap();
            let _ = core.process_event(Event::Recorded(r));
        }
        let s = screen(|f| draw(f, &core.view(), 0, None));
        for want in ["UNACCOUNTED", "loki executed LooseMistletoe baldr", "No record shows who decided.", "without the executor", "(read-only)"] {
            assert!(s.contains(want), "screen lacks {want:?}");
        }
        for k in ['a', 'r', 's', 'c', 'x'] {
            assert_eq!(on_key(KeyCode::Char(k)), Action::Nothing, "Heimdall has no key for {k}");
        }
    }
}
