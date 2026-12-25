//! Every match of the open Find bar. Only the lines on the screen are searched.
use super::{Context, Draft, Range};
use crop::Rope;
use regex::Regex;

/// How far around a block a longer line is searched.
const NEAR: usize = 4096;

pub(crate) struct Found {
    pub pattern: Regex,
    /// Only matches inside these bytes count.
    pub scope: Option<Range<usize>>,
    /// The version of the text that `scope` belongs to.
    pub revision: u64,
}

impl Found {
    /// The matches that touch `block`, cut to it, and whether each is `selected`.
    pub(super) fn within(
        &self,
        text: &Rope,
        block: Range<usize>,
        selected: &Range<usize>,
    ) -> Vec<(Range<usize>, bool)> {
        let mut found = Vec::new();
        // The last block ends with a space that the file does not contain.
        let block = block.start..block.end.min(text.byte_len());
        if block.is_empty() {
            return found;
        }
        let floor = |mut at: usize| {
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            at
        };
        for row in text.line_of_byte(block.start)..=text.line_of_byte(floor(block.end - 1)) {
            let start = text.byte_of_line(row);
            let line = start..start + text.line(row).byte_len();
            let from = floor(block.start.saturating_sub(NEAR)).max(line.start);
            let to = floor((block.end + NEAR).min(text.byte_len())).min(line.end);
            if from >= to {
                continue;
            }
            let part = text.byte_slice(from..to).to_string();
            for hit in self.pattern.find_iter(&part) {
                let hit = from + hit.start()..from + hit.end();
                let inside =
                    |scope: &Range<usize>| hit.start >= scope.start && hit.end <= scope.end;
                let shown = hit.start.max(block.start)..hit.end.min(block.end);
                if !shown.is_empty() && self.scope.as_ref().is_none_or(inside) {
                    found.push((shown, hit == *selected));
                }
            }
        }
        found
    }
}

impl Draft {
    /// Show all matches, or none after the Find bar closed.
    pub(crate) fn show_found(&mut self, found: Option<Found>, cx: &mut Context<Self>) {
        if let Some(code) = &mut self.code
            && (code.found.is_some() || found.is_some())
        {
            code.found = found;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(pattern: &str, scope: Option<Range<usize>>) -> Found {
        let pattern = Regex::new(pattern).unwrap();
        Found {
            pattern,
            scope,
            revision: 0,
        }
    }

    #[test]
    fn the_end_of_a_file_has_no_line_of_its_own() {
        let find = |text: &str| {
            let block = 0..text.len() + 1;
            found("o", None).within(&Rope::from(text), block, &(0..0))
        };
        assert_eq!(find("foo\n"), [(1..2, false), (2..3, false)]);
        assert_eq!(find("\r\nfoo\r\n\r\n"), [(3..4, false), (4..5, false)]);
        assert_eq!(find("no"), [(1..2, false)]);
        assert_eq!(find("o猫"), [(0..1, false)]);
        assert!(find("").is_empty());
        let text = "foo\n";
        let end = found("o", None).within(&Rope::from(text), 4..5, &(0..0));
        assert!(end.is_empty());
    }

    #[test]
    fn all_matches_of_the_visible_lines_are_marked() {
        let text = "foo 猫\r\n猫 foo foo\r\nfoo";
        let rope = Rope::from(text);
        let at: Vec<_> = text.match_indices("foo").map(|(i, _)| i..i + 3).collect();
        let shown = found("foo", None).within(&rope, 0..text.len(), &at[1]);
        let expected: Vec<_> = at.iter().map(|r| (r.clone(), *r == at[1])).collect();
        assert_eq!(shown, expected);
        // Below the first line, and only inside a selection.
        let below = text.find('\n').unwrap() + 1..text.len();
        let some = found("foo", Some(at[1].start..at[2].end));
        assert_eq!(some.within(&rope, below, &(0..0)).len(), 2);
        // A match without text leaves no mark, and none runs over a line break.
        assert!(
            found("^", None)
                .within(&rope, 0..text.len(), &(0..0))
                .is_empty()
        );
        assert!(
            found(r"foo\s猫 foo", None)
                .within(&rope, 0..text.len(), &(0..0))
                .is_empty()
        );
    }

    #[test]
    fn a_match_across_two_blocks_is_marked_in_both() {
        let text = format!("{}needle{}", "猫".repeat(5000), "犬".repeat(5000));
        let rope = Rope::from(text.as_str());
        let at = text.find("needle").unwrap();
        let find = |block| found("needle", None).within(&rope, block, &(0..0));
        assert_eq!(find(at - 3..at + 2), [(at..at + 2, false)]);
        assert_eq!(find(at + 2..at + 9), [(at + 2..at + 6, false)]);
        // The start of the searched part is not the start of the line.
        let first = found("^猫", None);
        assert!(first.within(&rope, at - 3..at, &(0..0)).is_empty());
    }
}
