//! Parsing for the clients' JSON-lines feeds. Pure: the clients do the file I/O.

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
