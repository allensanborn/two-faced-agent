//! The client's file I/O: tail a JSON-lines feed, append JSON lines.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;

use asgard_core::feed::read_new;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A JSON-lines file read from where the last poll stopped.
pub struct Tail {
    pub path: PathBuf,
    offset: usize,
}

impl Tail {
    pub fn new(path: PathBuf) -> Self {
        Self { path, offset: 0 }
    }

    /// New items since the last poll, and a note about the last line that didn't parse.
    pub fn poll<T: DeserializeOwned>(&mut self) -> (Vec<T>, Option<String>) {
        let Ok(bytes) = std::fs::read(&self.path) else { return (Vec::new(), None) };
        let (items, bad, next) = read_new(&bytes, self.offset);
        self.offset = next;
        let note = bad.last().map(|b| format!("Skipped a line in {} ({b})", self.path.display()));
        (items, note)
    }
}

pub fn append(path: &PathBuf, item: &impl Serialize) -> io::Result<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(item)?)
}
