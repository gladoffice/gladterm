//! Compare what a dialog shows with what the program recorded. Every
//! character must be on screen, so nothing is approved unseen.
use super::{Line, dense};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_width::UnicodeWidthStr;

/// Whether these rows hold exactly this text. A terminal hides spaces at the
/// end of a line and can move those at a break, but nothing else.
pub fn holds(rows: &[&str], text: &str) -> bool {
    let end = rows.iter().rposition(|row| !row.trim().is_empty());
    let mut rest = text;
    for (i, row) in rows[..end.map_or(0, |end| end + 1)].iter().enumerate() {
        let row = row.trim_end();
        if i > 0 {
            let after = rest.trim_start_matches(' ');
            if let Some(next) = after.strip_prefix('\n') {
                rest = next;
            } else if !rest.starts_with(row) {
                rest = after;
            }
        }
        let Some(next) = rest.strip_prefix(row) else {
            return false;
        };
        rest = next;
    }
    rest.trim_end_matches([' ', '\n']).is_empty()
}

/// Whether a terminal shows every character of this text.
pub fn visible(text: &str) -> bool {
    !text.contains(hidden)
}

pub fn hidden(c: char) -> bool {
    use GeneralCategory::*;
    // Marks and fillers that Unicode does not class as invisible.
    if matches!(
        c,
        '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{3164}' | '\u{ffa0}'
    ) {
        return true;
    }
    !matches!(c, '\n' | '\t')
        && matches!(
            get_general_category(c),
            Control | Format | LineSeparator | ParagraphSeparator | PrivateUse | Unassigned
        )
}

/// A backslash before a space at the end of a line does not continue it.
pub fn visible_command(text: &str) -> bool {
    let misleading = |line: &str| line.trim_end().ends_with('\\') && line != line.trim_end();
    visible(text) && !text.lines().any(misleading)
}

/// Two rows can be one long word as well as two words.
pub fn torn(line: &Line, next: &str, room: usize) -> bool {
    let apart = |c: char| c.is_whitespace() || dense(c);
    let last = line.text.rsplit(apart).next().unwrap_or_default();
    let first = next.split(apart).next().unwrap_or_default();
    !last.is_empty() && !first.is_empty() && last.width() + first.width() >= room
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_rows_hold_the_whole_text() {
        let text = "first && second\n\n  third  \nend\n";
        assert!(holds(&["first &&", " second", "", "  third", "end"], text));
        assert!(holds(&["first &&", "second", "", "  third", "end"], text));
        assert!(holds(
            &["first && sec", "ond", "", "  third", "end", ""],
            text
        ));
        for rows in [
            &["first && second", "", "  third"][..],
            &["first && second", "  third", "end"],
            &["first && second", "", "third", "end"],
            &["first && second", "", "  third", "end", "more"],
            &["first && second", "", "  third …"],
        ] {
            assert!(!holds(rows, text), "{rows:?}");
        }
        assert!(holds(&[], "") && !holds(&[], "a") && !holds(&["a"], ""));
    }

    #[test]
    fn characters_that_a_terminal_hides_are_found() {
        for c in [
            '\u{34f}', '\u{115f}', '\u{1160}', '\u{17b4}', '\u{3164}', '\u{ffa0}',
        ] {
            assert!(!visible(&format!("rm co{c}py")), "{c:?}");
        }
        assert!(visible("a\tb\n你好 é 👍"));
        for text in ["a\u{200b}b", "a\u{202e}b", "a\x1bb", "a\rb", "\u{e0041}"] {
            assert!(!visible(text), "{text:?}");
        }
        assert!(visible_command("a \\\n b") && !visible_command("a \\ \n b"));
    }
}
