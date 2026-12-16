//! Parsing for the clients' JSON-lines feeds. Pure: the clients do the file I/O.

use serde::de::DeserializeOwned;

/// Parses the whole lines after `offset`. A line still being written is left
/// for the next read. Returns the items, the lines that didn't parse, and the new offset.
pub fn read_new<T: DeserializeOwned>(bytes: &[u8], offset: usize) -> (Vec<T>, Vec<String>, usize) {
    // A file shorter than what was read has been replaced: start it again from the top.
    let offset = if offset > bytes.len() { 0 } else { offset };
    let fresh = &bytes[offset..];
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

    #[test]
    fn a_replaced_shorter_file_is_read_from_the_top() {
        let (_, _, off) = read_new::<u32>(b"1\n2\n3\n", 0);
        assert_eq!(read_new::<u32>(b"4\n", off), (vec![4], vec![], 2));
    }
}
