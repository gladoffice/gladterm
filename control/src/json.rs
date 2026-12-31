//! JSON that other programs write.
use serde::de::DeserializeOwned;

/// Read a line that an agent wrote. A JavaScript program can cut a text inside
/// a character, which leaves half of a UTF-16 pair. No Rust string can hold it,
/// so replace such halves, but look for them only in a line that fails.
/// This is for text to display. Use `repair` where an answer depends on it.
pub fn parse<T: DeserializeOwned>(json: &[u8]) -> serde_json::Result<T> {
    repair(json).map(|(value, _)| value)
}

/// What stands where half a character was.
pub const LOST: char = '\u{fffd}';

/// Like `parse`. The second value says whether this is not exactly what the
/// agent wrote. The user must not approve or answer such a request.
pub fn repair<T: DeserializeOwned>(json: &[u8]) -> serde_json::Result<(T, bool)> {
    match serde_json::from_slice(json) {
        Ok(value) => Ok((value, false)),
        Err(_) => serde_json::from_slice(&mend(json)).map(|value| (value, true)),
    }
}

fn mend(json: &[u8]) -> Vec<u8> {
    let unit = |at: usize| {
        let digits = json.get(at..at + 6)?.strip_prefix(b"\\u")?;
        u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    };
    let mut out = Vec::with_capacity(json.len());
    let mut at = 0;
    while at < json.len() {
        let len = match unit(at) {
            Some(0xd800..0xdc00) if matches!(unit(at + 6), Some(0xdc00..0xe000)) => 12,
            Some(0xd800..0xe000) => {
                out.extend_from_slice(b"\\ufffd");
                at += 6;
                continue;
            }
            // Step over an escaped backslash as a whole.
            _ if json[at] == b'\\' => 2,
            _ => 1,
        };
        let end = (at + len).min(json.len());
        out.extend_from_slice(&json[at..end]);
        at = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn half_a_character_costs_only_itself() {
        let line =
            br#"{"a":"\ud83d a \ude00 \ud83d\ude00 \\ud83d \ud83d\ud83d\ude00 \ud83d","\udc00":1}"#;
        assert!(serde_json::from_slice::<Value>(line).is_err());
        let (row, damaged): (Value, bool) = repair(line).unwrap();
        assert!(damaged);
        let whole = br#"{"a":"\ufffd"}"#;
        assert!(!repair::<Value>(whole).unwrap().1);
        let text = "\u{fffd} a \u{fffd} 😀 \\ud83d \u{fffd}😀 \u{fffd}";
        assert_eq!(row["a"], text);
        assert_eq!(row["\u{fffd}"], 1);
        // Any other error stays one.
        for broken in [&br#"{"a":"\ud83d"#[..], br#"{"a":"\ud8"}"#, b""] {
            assert!(parse::<Value>(broken).is_err());
        }
    }
}
