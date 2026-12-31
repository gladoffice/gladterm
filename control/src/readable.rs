//! Text of programs in a question to the user. Nothing in it may hide.

/// More spaces in a row than any indentation needs could push text away.
const SPACES: usize = 32;

/// Show line breaks as they are and everything else that has no shape as an
/// escape. Only a break before a blank line is an escape too, so that no gap
/// can hide what follows it. Refuse a text that still `reorders`.
pub fn readable(text: &str) -> String {
    let empty = |c: char| c.is_control() || c.is_whitespace() || invisible(c);
    let mut shown = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            shown.push_str(if line.chars().all(empty) { "\\n" } else { "\n" });
        }
        let mut spaces = 0;
        for c in line.chars() {
            if !empty(c) {
                spaces = 0;
            }
            match c {
                ' ' => {
                    spaces += 1;
                    shown.push_str(if spaces > SPACES { "\\x20" } else { " " });
                }
                _ if reorders(c) => shown.push(c),
                _ if invisible(c) => shown.extend(c.escape_unicode()),
                _ if empty(c) => shown.extend(c.escape_debug()),
                _ => shown.push(c),
            }
        }
    }
    shown
}

/// The same for a place that cannot refuse a text.
pub fn escaped(text: &str) -> String {
    let mut shown = String::new();
    for c in readable(text).chars() {
        if reorders(c) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    shown
}

/// Characters that change the order in which the others appear.
pub fn reorders(c: char) -> bool {
    matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}

/// What Unicode calls Default_Ignorable_Code_Point, and other characters that
/// draw a blank or nothing. Emoji with a variation selector show it as well.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}'
        | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
        | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
        | '\u{13441}' | '\u{13442}' | '\u{16fe4}' | '\u{1bca0}'..='\u{1bca3}'
        | '\u{1d159}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blanks_hide_nothing_and_other_text_stays() {
        let text = "git add .\n    fn main() {}\n字 é 👍 -- \"a  b\"";
        assert_eq!(readable(text), text);
        let padded = format!("true{}; rm x", " ".repeat(500));
        let shown = readable(&padded);
        assert!(shown.starts_with("true ") && shown.ends_with("\\x20; rm x"));
        assert_eq!(readable("a\u{3164}b\u{ffa0}"), "a\\u{3164}b\\u{ffa0}");
        assert_eq!(readable("a\n\u{3164}\nb"), "a\\n\\u{3164}\nb");
        assert!(readable("a\u{202e}b").contains(reorders));
        assert_eq!(escaped("a\u{202e}b c"), "a\\u{202e}b c");
    }
}
