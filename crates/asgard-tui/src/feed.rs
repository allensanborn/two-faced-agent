//! The client's file I/O: tail a JSON-lines feed, append JSON lines.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Parses the whole lines after `offset`. A line still being written is left
/// for the next read. Returns the items, the lines that didn't parse, and the new offset.
pub fn read_new<T: DeserializeOwned>(bytes: &[u8], offset: usize) -> (Vec<T>, Vec<String>, usize) {
    let fresh = &bytes[offset.min(bytes.len())..];
    let Some(end) = fresh.iter().rposition(|b| *b == b'\n') else {
        return (Vec::new(), Vec::new(), offset);
    };
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for line in String::from_utf8_lossy(&fresh[..=end]).lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<T>(line) {
            Ok(t) => ok.push(t),
            Err(e) => bad.push(format!("{e}: {}", line.chars().take(60).collect::<String>())),
        }
    }
    (ok, bad, offset + end + 1)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_whole_new_lines() {
        let mut file = "1\n".to_string();
        let (items, bad, off) = read_new::<u32>(file.as_bytes(), 0);
        assert_eq!((items, bad.len()), (vec![1], 0));
        file.push_str("x\n2");
        let (items, bad, off2) = read_new::<u32>(file.as_bytes(), off);
        assert_eq!((items.len(), bad.len()), (0, 1), "the half-written line waits");
        file.push_str("3\n");
        assert_eq!(read_new::<u32>(file.as_bytes(), off2).0, vec![23]);
    }
}
