//! asgard-tui [--inbox FILE] [--decisions FILE] [--as NAME]
//!
//! A live terminal client for Odin's approval inbox. It holds an
//! `asgard_core::Inbox` core and does three kinds of I/O for it:
//! - reads new requests appended to the inbox file (one JSON object per line),
//! - sends the time once a second,
//! - appends each published decision to the decisions file as a JSON line.
//!
//! The screen redraws on every loop, so a request appended from another
//! terminal shows up within a fraction of a second, and its countdown runs live.
//! All decisions are the core's: the client only offers the choices the view lists.

use std::fs::OpenOptions;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use asgard_core::{Choice, Core, Effect, Event, Inbox, Request, ViewModel};
use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};
use ratatui::{DefaultTerminal, Frame};

/// What the keyboard is doing: choosing a request, or typing a rejection reason.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Browse,
    Reason { id: String, text: String },
}

/// What one key press means, given the view and the client's own state.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Quit,
    Move(isize),
    Send(Event),
    StartReason(String),
    Type(Mode),
    CancelReason,
    Nothing,
}

fn on_key(key: KeyCode, view: &ViewModel, selected: usize, mode: &Mode) -> Action {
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

/// Reads requests from the part of the inbox file after `offset`. Only whole
/// lines count; a line still being written is left for the next read.
/// Returns the requests, the lines that didn't parse, and the new offset.
fn read_new(bytes: &[u8], offset: usize) -> (Vec<Request>, Vec<String>, usize) {
    let fresh = &bytes[offset.min(bytes.len())..];
    let Some(end) = fresh.iter().rposition(|b| *b == b'\n') else {
        return (Vec::new(), Vec::new(), offset);
    };
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for line in String::from_utf8_lossy(&fresh[..=end]).lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<Request>(line) {
            Ok(r) => ok.push(r),
            Err(e) => bad.push(format!("{e}: {}", line.chars().take(60).collect::<String>())),
        }
    }
    (ok, bad, offset + end + 1)
}

fn draw(frame: &mut Frame, view: &ViewModel, selected: usize, mode: &Mode, feed_note: Option<&str>) {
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

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

struct Shell {
    core: Core<Inbox>,
    decisions: PathBuf,
}

impl Shell {
    fn send(&self, e: Event) -> io::Result<()> {
        for effect in self.core.process_event(e) {
            match effect {
                // The screen redraws on every loop.
                Effect::Render(_) => {}
                Effect::Publish(req) => {
                    let mut f = OpenOptions::new().create(true).append(true).open(&self.decisions)?;
                    writeln!(f, "{}", serde_json::to_string(&req.operation.0)?)?;
                }
            }
        }
        Ok(())
    }
}

fn run(terminal: &mut DefaultTerminal, shell: &Shell, inbox: &PathBuf) -> io::Result<()> {
    let (mut selected, mut mode, mut offset) = (0usize, Mode::default(), 0usize);
    let mut feed_note: Option<String> = None;
    let mut last_tick = Instant::now() - Duration::from_secs(1);
    loop {
        if last_tick.elapsed() >= Duration::from_secs(1) {
            shell.send(Event::Tick { now: now() })?;
            last_tick = Instant::now();
        }
        if let Ok(mut f) = std::fs::File::open(inbox) {
            let mut bytes = Vec::new();
            f.seek(SeekFrom::Start(0))?;
            f.read_to_end(&mut bytes)?;
            let (reqs, bad, next) = read_new(&bytes, offset);
            offset = next;
            for r in reqs {
                shell.send(Event::Arrived(r))?;
            }
            if let Some(b) = bad.last() {
                feed_note = Some(format!("Skipped a line in {} that isn't a request ({b})", inbox.display()));
            }
        }
        let view = shell.core.view();
        selected = selected.min(view.pending.len().saturating_sub(1));
        terminal.draw(|f| draw(f, &view, selected, &mode, feed_note.as_deref()))?;
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        let TermEvent::Key(key) = event::read()? else { continue };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match on_key(key.code, &view, selected, &mode) {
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

fn main() -> io::Result<()> {
    let (mut inbox, mut decisions, mut me) = (PathBuf::from("inbox.jsonl"), PathBuf::from("decisions.jsonl"), None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match (a.as_str(), args.next()) {
            ("--inbox", Some(v)) => inbox = v.into(),
            ("--decisions", Some(v)) => decisions = v.into(),
            ("--as", Some(v)) => me = Some(v),
            _ => {
                eprintln!("usage: asgard-tui [--inbox FILE] [--decisions FILE] [--as NAME]");
                std::process::exit(2);
            }
        }
    }
    let shell = Shell { core: Core::new(), decisions };
    if let Some(name) = me {
        shell.send(Event::SignedIn { name })?;
    }
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &shell, &inbox);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn req_line(id: &str, by: &str) -> String {
        format!(r#"{{"id":"{id}","action":"LooseMistletoe","target":"baldr","requested_by":"{by}","on_behalf_of":null,"rule":"asgard/mistletoe-needs-odin","requested_at":100,"expires_at":400}}"#)
    }

    #[test]
    fn reads_only_whole_new_lines() {
        let mut file = format!("{}\n", req_line("r1", "loki"));
        let (reqs, bad, off) = read_new(file.as_bytes(), 0);
        assert_eq!((reqs.len(), bad.len()), (1, 0));
        file.push_str("not json\n");
        file.push_str(&req_line("r2", "loki")[..20]);
        let (reqs, bad, off2) = read_new(file.as_bytes(), off);
        assert_eq!((reqs.len(), bad.len()), (0, 1), "the half-written line waits");
        file.push_str(&format!("{}\n", &req_line("r2", "loki")[20..]));
        let (reqs, _, _) = read_new(file.as_bytes(), off2);
        assert_eq!(reqs[0].id, "r2");
    }

    fn core_with(lines: &[&str], me: &str) -> Shell {
        let shell = Shell { core: Core::new(), decisions: PathBuf::from("/dev/null") };
        shell.send(Event::SignedIn { name: me.into() }).unwrap();
        shell.send(Event::Tick { now: 100 }).unwrap();
        for l in lines {
            let (reqs, _, _) = read_new(format!("{l}\n").as_bytes(), 0);
            shell.send(Event::Arrived(reqs[0].clone())).unwrap();
        }
        shell
    }

    #[test]
    fn keys_offer_only_the_choices_the_core_lists() {
        let shell = core_with(&[&req_line("r1", "loki")], "odin");
        let v = shell.core.view();
        assert_eq!(on_key(KeyCode::Char('a'), &v, 0, &Mode::Browse), Action::Send(Event::Approve { id: "r1".into() }));
        assert_eq!(on_key(KeyCode::Char('r'), &v, 0, &Mode::Browse), Action::StartReason("r1".into()));
        let own = core_with(&[&req_line("r1", "loki")], "loki");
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
        let shell = core_with(&[&req_line("r1", "loki")], "odin");
        let mut t = Terminal::new(TestBackend::new(80, 20)).unwrap();
        t.draw(|f| draw(f, &shell.core.view(), 0, &Mode::Browse, None)).unwrap();
        let screen: String = t.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        for want in ["signed in as odin", "Waiting for you (1)", "LooseMistletoe baldr", "300 s left", "from loki"] {
            assert!(screen.contains(want), "screen lacks {want:?}");
        }
        shell.send(Event::Approve { id: "r1".into() }).unwrap();
        t.draw(|f| draw(f, &shell.core.view(), 0, &Mode::Browse, None)).unwrap();
        let screen: String = t.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(screen.contains("approved by odin") && screen.contains("Waiting for you (0)"));
    }
}
