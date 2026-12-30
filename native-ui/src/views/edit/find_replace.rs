//! Single-line patterns use the same matcher as project search. Scan a rope
//! snapshot, leaving the live buffer (including undo) untouched until commit.
use crate::project_search::{check_groups, pattern};
use crop::Rope;
use std::{
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

/// Every later keystroke edits the text at each cursor.
pub(super) const MAX_CURSORS: usize = 10_000;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Next,
    Previous,
    Replace,
    ReplaceAll,
    SelectAll,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Options {
    pub ignore_case: bool,
    pub word: bool,
    pub regex: bool,
}

impl Options {
    pub fn literal(&self) -> bool {
        !self.ignore_case && !self.word && !self.regex
    }
}

pub(super) struct Search {
    pub query: String,
    pub options: Options,
    pub action: Action,
    pub replacement: String,
    pub scope: Range<usize>,
    pub selection: Range<usize>,
    pub skip_empty: bool,
}

#[derive(Default)]
pub(super) struct Hit {
    pub selection: Range<usize>,
    /// The new text, the part of the old one that has all edits, and their size.
    pub change: Option<(Rope, Range<usize>, usize)>,
    pub extra: Option<Vec<Range<usize>>>,
    /// More matches follow the first `MAX_CURSORS`.
    pub limited: bool,
    /// Replaced matches.
    pub replaced: usize,
}

/// Why a search did not start.
#[derive(Debug)]
pub(super) enum Refused {
    Pattern(regex::Error),
    /// The replacement names a group that the pattern does not have.
    Group(String),
}

impl Search {
    pub fn scan(&self, file: &Rope, cancel: &AtomicBool) -> Result<Option<Hit>, Refused> {
        let options = self.options;
        let re = pattern(
            &self.query,
            !options.ignore_case,
            options.word,
            options.regex,
        )
        .map_err(Refused::Pattern)?;
        if options.regex && matches!(self.action, Action::Replace | Action::ReplaceAll) {
            check_groups(&re, &self.replacement).map_err(Refused::Group)?;
        }
        let mut tree = file.clone();
        let mut touched = 0;
        let mut span = file.byte_len()..0;
        let mut replaced = 0;
        let mut first = None;
        let mut extra = (self.action == Action::SelectAll).then(Vec::new);
        let all = self.action == Action::ReplaceAll || extra.is_some();
        let prev = self.action == Action::Previous;
        let cursor = match self.action {
            Action::Next => self.selection.end,
            Action::Previous | Action::Replace => self.selection.start,
            Action::ReplaceAll | Action::SelectAll => self.scope.start,
        };
        let row = |offset| file.line_of_byte(offset);
        let at = row(cursor.clamp(self.scope.start, self.scope.end));
        let start = row(self.scope.start);
        let end = row(self.scope.end);
        // Revisit the cursor line only after wrapping to the other end.
        let mut line = String::new();
        let mut replacement = String::new();
        for wrap in [false, true] {
            let (low, high) = if prev == wrap { (at, end) } else { (start, at) };
            for i in low..=high {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                let index = if prev { high - (i - low) } else { i };
                let base = file.byte_of_line(index);
                line.clear();
                if index < file.line_len() {
                    line.extend(file.line(index).chunks());
                }
                let mut previous = None;
                for caps in re.captures_iter(&line) {
                    let matched = caps.get(0).unwrap();
                    let range = base + matched.start()..base + matched.end();
                    if range.start < self.scope.start || range.end > self.scope.end {
                        continue;
                    }
                    if !all {
                        let in_direction = if prev {
                            range.end <= cursor
                        } else {
                            range.start >= cursor
                        };
                        if in_direction == wrap {
                            continue;
                        }
                        if self.skip_empty && range.is_empty() && range == self.selection {
                            // If this is the only occurrence, wrapping still finds it.
                            first = Some(range);
                            continue;
                        }
                    }
                    match self.action {
                        Action::SelectAll => {
                            let others = extra.as_mut().unwrap();
                            if first.is_none() {
                                first = Some(range);
                            } else if others.len() + 1 < MAX_CURSORS {
                                others.push(range);
                            } else {
                                return Ok(first.map(|selection| Hit {
                                    selection,
                                    extra,
                                    limited: true,
                                    ..Default::default()
                                }));
                            }
                        }
                        Action::Next => {
                            return Ok(Some(Hit {
                                selection: range,
                                ..Default::default()
                            }));
                        }
                        Action::Previous => previous = Some(range),
                        Action::Replace | Action::ReplaceAll => {
                            if cancel.load(Ordering::Relaxed) {
                                return Ok(None);
                            }
                            replaced += 1;
                            replacement.clear();
                            if options.regex {
                                caps.expand(&self.replacement, &mut replacement);
                            } else {
                                replacement.push_str(&self.replacement);
                            }
                            let pos = tree.byte_len() - (file.byte_len() - range.start);
                            first.get_or_insert(pos..pos + replacement.len());
                            if replacement != matched.as_str() {
                                touched += range.len() + replacement.len();
                                span = span.start.min(range.start)..span.end.max(range.end);
                                tree.replace(pos..pos + range.len(), &replacement);
                            }
                            if !all {
                                let caret = pos + replacement.len();
                                return Ok(Some(Hit {
                                    selection: caret..caret,
                                    change: (touched > 0).then_some((tree, span, touched)),
                                    replaced,
                                    ..Default::default()
                                }));
                            }
                        }
                    }
                }
                if let Some(selection) = previous {
                    return Ok(Some(Hit {
                        selection,
                        ..Default::default()
                    }));
                }
            }
            if all {
                break;
            }
        }
        Ok(first.map(|selection| Hit {
            extra,
            selection,
            change: (touched > 0).then_some((tree, span, touched)),
            limited: false,
            replaced,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(text: &str, query: &str, replacement: &str) -> Search {
        Search {
            query: query.into(),
            replacement: replacement.into(),
            selection: 0..0,
            scope: 0..text.len(),
            options: Options::default(),
            action: Action::ReplaceAll,
            skip_empty: false,
        }
    }

    fn result(search: &Search, text: &str) -> Hit {
        search
            .scan(&Rope::from(text), &AtomicBool::new(false))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn select_all_matches_respects_case_word_regex_and_scope() {
        let text = "a0 猫 a1 a2
A3 a4a a5";
        let mut s = sample(text, r"a\d", "");
        s.action = Action::SelectAll;
        s.options = Options {
            ignore_case: true,
            regex: true,
            word: true,
        };
        s.scope = text.find("a1").unwrap()..text.find("a5").unwrap();
        let hit = result(&s, text);
        assert!(hit.change.is_none());
        assert_eq!(&text[hit.selection], "a1");
        assert_eq!(
            hit.extra
                .unwrap()
                .into_iter()
                .map(|r| &text[r])
                .collect::<Vec<_>>(),
            ["a2", "A3"]
        );
    }

    #[test]
    fn select_all_stops_at_the_cursor_limit() {
        for (matches, limited) in [(MAX_CURSORS, false), (MAX_CURSORS + 1, true)] {
            let text = "a ".repeat(matches);
            let mut s = sample(&text, "a", "");
            s.action = Action::SelectAll;
            let hit = result(&s, &text);
            assert_eq!(hit.extra.unwrap().len() + 1, MAX_CURSORS);
            assert_eq!(hit.limited, limited);
        }
    }

    #[test]
    fn captures_keep_line_endings_and_obey_selection() {
        let text = "猫 a1 a2\r\nA3 a4a a5\r\n";
        let mut s = sample(text, r"a(\d)", "猫$1");
        s.options = Options {
            ignore_case: true,
            regex: true,
            word: true,
        };
        s.scope = text.find("a2").unwrap()..text.find("a5").unwrap();
        let hit = result(&s, text);
        let changed = hit.change.unwrap().0.to_string();
        assert_eq!(changed, "猫 a1 猫2\r\n猫3 a4a a5\r\n");
        assert_eq!(&changed[hit.selection], "猫2");
        assert_eq!(hit.replaced, 2);
        assert_eq!(
            result(&sample(text, "a", "$1"), text)
                .change
                .unwrap()
                .0
                .to_string(),
            text.replace('a', "$1")
        );
    }

    #[test]
    fn regex_wraps_backwards_and_skips_an_empty_match() {
        let text = "猫\nb\nc";
        let mut s = sample(text, "^", "!");
        s.options.regex = true;
        s.action = Action::Previous;
        s.skip_empty = true;
        assert_eq!(result(&s, text).selection, 6..6);
        s.action = Action::Next;
        assert_eq!(result(&s, text).selection, 4..4);
        assert_eq!(result(&Search { scope: 0..3, ..s }, text).selection, 0..0);
        let mut s = sample(text, "^", "!");
        s.options.regex = true;
        assert_eq!(
            result(&s, text).change.unwrap().0.to_string(),
            "!猫\n!b\n!c"
        );
    }

    #[test]
    fn canceled_and_invalid_replacements_leave_the_file_untouched() {
        let text = "a".repeat(200_000);
        let file = Rope::from(text.as_str());
        let mut s = sample(&text, "a", "foo");
        assert!(s.scan(&file, &AtomicBool::new(true)).unwrap().is_none());
        s.options.regex = true;
        s.query = "(".to_string();
        assert!(s.scan(&file, &AtomicBool::new(false)).is_err());
        assert_eq!(file.to_string(), text);
    }

    #[test]
    fn a_replacement_with_an_unknown_group_is_refused() {
        let text = "item_17 item_18";
        let file = Rope::from(text);
        let mut s = sample(text, r"item_(\d+)", "$1_item");
        s.options.regex = true;
        for action in [Action::Replace, Action::ReplaceAll] {
            s.action = action;
            let refused = s.scan(&file, &AtomicBool::new(false)).err().unwrap();
            assert!(matches!(refused, Refused::Group(m) if m.contains("${1}_item")));
        }
        // The replacement field does not matter while only searching.
        s.action = Action::Next;
        assert_eq!(result(&s, text).selection, 0..7);
        s.action = Action::ReplaceAll;
        s.replacement = "${1}_item$$".into();
        let changed = result(&s, text).change.unwrap().0.to_string();
        assert_eq!(changed, "17_item$ 18_item$");
    }

    #[test]
    fn replace_one_changes_the_current_match_and_advances() {
        let text = "abc abcd abc";
        let mut s = sample(text, "abc", "ok");
        s.options.word = true;
        s.action = Action::Replace;
        s.selection = 0..3;
        let hit = result(&s, text);
        let after = hit.change.unwrap().0.to_string();
        assert_eq!(after, "ok abcd abc");
        s.selection = hit.selection;
        s.scope = 0..after.len();
        assert_eq!(
            result(&s, &after).change.unwrap().0.to_string(),
            "ok abcd ok"
        );
    }
}
