//! asgard-tui [--role inbox|review|oaths] [--feed FILE] [--out FILE] [--as NAME] [--secret-file FILE]
//!
//! A live terminal client for the people in the labs, over `asgard-core`:
//! - `inbox` (default): Odin's approval inbox. Feed: requests. Out: decisions.
//! - `review`: Heimdall's read-only review of the evidence ledger. Feed: records.
//! - `oaths`: Frigg's to-dos and secret. Feed: posted to-dos and secret
//!   requests. Out: completions and brokered grants.
//!
//! Each feed is a JSON-lines file the client tails, so a line appended from
//! another terminal shows up within a fraction of a second. The screen redraws
//! on every loop. All decisions are the core's: a client only offers the choices
//! the view lists. `--inbox` and `--decisions` are kept as names for `--feed`
//! and `--out` with the inbox role.

mod feed;
mod inbox;
mod oaths;
mod review;

use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asgard_core::Core;
use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind};

use crate::feed::Tail;

pub struct Key(pub KeyCode);

/// Waits up to 200 ms for a key press.
pub fn next_key() -> io::Result<Option<Key>> {
    if !event::poll(Duration::from_millis(200))? {
        return Ok(None);
    }
    Ok(match event::read()? {
        TermEvent::Key(k) if k.kind == KeyEventKind::Press => Some(Key(k.code)),
        _ => None,
    })
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Renders into an in-memory 100x30 terminal and returns the text, for tests.
#[cfg(test)]
pub fn screen(draw: impl FnOnce(&mut ratatui::Frame)) -> String {
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    t.draw(draw).unwrap();
    t.backend().buffer().content().iter().map(ratatui::buffer::Cell::symbol).collect()
}

fn usage() -> ! {
    eprintln!("usage: asgard-tui [--role inbox|review|oaths] [--feed FILE] [--out FILE] [--as NAME] [--secret-file FILE]");
    std::process::exit(2);
}

fn main() -> io::Result<()> {
    let (mut role, mut feed, mut out, mut me, mut secret_file) = (String::from("inbox"), None, None, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let Some(v) = args.next() else { usage() };
        match a.as_str() {
            "--role" => role = v,
            "--feed" | "--inbox" => feed = Some(PathBuf::from(v)),
            "--out" | "--decisions" => out = Some(PathBuf::from(v)),
            "--as" => me = Some(v),
            "--secret-file" => secret_file = Some(PathBuf::from(v)),
            _ => usage(),
        }
    }
    let (default_feed, default_out) = match role.as_str() {
        "inbox" => ("inbox.jsonl", "decisions.jsonl"),
        "review" => ("ledger.jsonl", ""),
        "oaths" => ("oaths.jsonl", "frigg-out.jsonl"),
        _ => usage(),
    };
    let feed = Tail::new(feed.unwrap_or_else(|| default_feed.into()));
    let out = out.unwrap_or_else(|| default_out.into());

    // Read before the terminal goes raw. An unreadable or empty file would switch the hiding off, so it stops here.
    let secret = match (role.as_str(), secret_file) {
        ("oaths", Some(p)) => match std::fs::read_to_string(&p)?.trim() {
            "" => return Err(io::Error::other(format!("{} is empty", p.display()))),
            s => s.to_string(),
        },
        _ => oaths::fresh_secret(),
    };

    let mut terminal = ratatui::init();
    // A closure, so an early error still reaches `restore` below.
    let result = (|| match role.as_str() {
        "inbox" => {
            let shell = inbox::Shell { core: Core::new(), out };
            if let Some(name) = me {
                shell.send(asgard_core::Event::SignedIn { name })?;
            }
            inbox::run(&mut terminal, &shell, feed)
        }
        "review" => review::run(&mut terminal, &Core::new(), feed),
        _ => {
            let shell = oaths::Shell { core: Core::new(), out };
            shell.send(asgard_core::frigg::Event::Provisioned { secret })?;
            oaths::run(&mut terminal, &shell, feed)
        }
    })();
    ratatui::restore();
    result
}
