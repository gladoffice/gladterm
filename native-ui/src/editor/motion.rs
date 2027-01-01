//! Move the caret and delete by character, word, line and text.
use super::{Buffer, Text, storage::LONG};
use gpui::Keystroke;
use icu_segmenter::{WordSegmenter, options::WordBreakInvariantOptions};
use unicode_bidi::{Direction, get_base_direction};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Start,
    End,
}

/// What a key does to the caret, and whether it deletes up to there.
pub(super) fn of(k: &Keystroke, mac: bool) -> Option<(Motion, bool)> {
    use Motion::*;
    let (m, key) = (k.modifiers, k.key.as_str());
    let (word, line) = if mac {
        (m.alt && !m.control && !m.platform, m.platform)
    } else {
        (m.control && !m.alt && !m.platform, false)
    };
    let motion = match key {
        "left" | "backspace" if word => WordLeft,
        "right" | "delete" if word => WordRight,
        _ if line && (m.alt || m.control) => return None,
        "left" | "backspace" if line => LineStart,
        "right" if line => LineEnd,
        "up" if line => Start,
        "down" if line => End,
        _ if line || !mac && m.control => return None,
        "left" | "backspace" => Left,
        "right" | "delete" => Right,
        "home" => LineStart,
        "end" => LineEnd,
        _ => return None,
    };
    let delete = matches!(key, "backspace" | "delete");
    // Shift only selects.
    let whole = !matches!(motion, Left | Right);
    (!(delete && whole && m.shift)).then_some((motion, delete))
}

impl Motion {
    /// Left is further on in a line from right to left, also inside its Latin words.
    pub(super) fn mirrored(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::WordLeft => Self::WordRight,
            Self::WordRight => Self::WordLeft,
            other => other,
        }
    }
}

impl Buffer {
    /// The motion of an arrow key. Backspace and Delete follow the text instead.
    pub(super) fn arrow(&self, motion: Motion) -> Motion {
        let line = self.whole_line(self.head);
        let end = self
            .text
            .floor_char_boundary(line.end.min(line.start + LONG));
        match get_base_direction(&*self.text.slice(line.start..end)) {
            Direction::Rtl => motion.mirrored(),
            _ => motion,
        }
    }

    pub(super) fn target(&self, at: usize, motion: Motion) -> usize {
        match motion {
            Motion::Left => self.text.previous(at),
            Motion::Right => self.text.next(at),
            Motion::WordLeft => self.text.word_left(at),
            Motion::WordRight => self.text.word_right(at),
            Motion::LineStart => self.whole_line(at).start,
            Motion::LineEnd => {
                let line = self.whole_line(at);
                let mut end = line.end;
                if end > line.start && self.text.byte(end - 1) == b'\n' {
                    end -= 1;
                    if end > line.start && self.text.byte(end - 1) == b'\r' {
                        end -= 1;
                    }
                }
                end
            }
            Motion::Start => 0,
            Motion::End => self.text.len(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Break,
    Space,
    Word,
    Symbol,
}

fn class(cluster: &str) -> Class {
    match cluster.chars().next() {
        Some('\r' | '\n') => Class::Break,
        Some(ch) if ch.is_whitespace() => Class::Space,
        Some(ch) if ch.is_alphanumeric() || ch == '_' => Class::Word,
        _ => Class::Symbol,
    }
}

/// How far a word reaches in these characters, spaces in front of it included.
/// A line break is a step of its own.
fn step<'a>(clusters: impl Iterator<Item = &'a str>) -> (usize, usize) {
    let (mut spaces, mut length, mut kind) = (0, 0, None);
    for cluster in clusters {
        let next = class(cluster);
        match kind {
            None if next == Class::Space => {
                spaces += cluster.len();
                continue;
            }
            None if next == Class::Break => {
                // Spaces before the break are the first step.
                return (spaces, if spaces == 0 { cluster.len() } else { 0 });
            }
            None => kind = Some(next),
            Some(kind) if kind != next => break,
            Some(_) => {}
        }
        length += cluster.len();
    }
    (spaces, length)
}

/// Chinese, Japanese and some other scripts write no spaces. Only their words
/// need the dictionary.
fn words(run: &str) -> impl Iterator<Item = usize> {
    let segmenter = (!run.is_ascii())
        .then(|| WordSegmenter::new_dictionary(WordBreakInvariantOptions::default()));
    segmenter
        .into_iter()
        .flat_map(|words| words.segment_str(run))
        .chain([run.len()])
        .filter(|&at| at > 0)
}

impl Text {
    fn word_right(&self, at: usize) -> usize {
        let end = self.floor_char_boundary(at + LONG);
        let text = self.slice(at..end);
        let (spaces, length) = step(text.graphemes(true));
        let run = &text[spaces..spaces + length];
        at + spaces + words(run).next().unwrap_or(0)
    }

    fn word_left(&self, at: usize) -> usize {
        let start = self.floor_char_boundary(at.saturating_sub(LONG));
        let text = self.slice(start..at);
        let (spaces, length) = step(text.graphemes(true).rev());
        let end = text.len() - spaces;
        let run = &text[end - length..end];
        let word = words(run).take_while(|&at| at < run.len()).last();
        at - spaces - (length - word.unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stops(text: &str) -> (Vec<usize>, Vec<usize>) {
        let file = Text::File(crop::Rope::from(text));
        let input = Text::Input(text.into());
        let (mut right, mut left) = (vec![0], vec![text.len()]);
        while *right.last().unwrap() < text.len() {
            let at = *right.last().unwrap();
            assert_eq!(file.word_right(at), input.word_right(at));
            assert!(input.word_right(at) > at, "stuck at {at} in {text:?}");
            right.push(input.word_right(at));
        }
        while *left.last().unwrap() > 0 {
            let at = *left.last().unwrap();
            assert_eq!(file.word_left(at), input.word_left(at));
            assert!(input.word_left(at) < at, "stuck at {at} in {text:?}");
            left.push(input.word_left(at));
        }
        left.reverse();
        (right, left)
    }

    #[test]
    fn words_stop_at_symbols_and_line_breaks() {
        let (right, left) = stops("let a_b = src/main.rs;\r\n  x");
        assert_eq!(right, [0, 3, 7, 9, 13, 14, 18, 19, 21, 22, 24, 27]);
        assert_eq!(left, [0, 4, 8, 10, 13, 14, 18, 19, 21, 22, 24, 26, 27]);
        for text in ["", "  ", "\n\n", "a "] {
            stops(text);
        }
    }

    #[test]
    fn left_crosses_a_joined_emoji_split_between_rope_chunks() {
        let emoji = "abc👩‍💻";
        let buf = Buffer {
            text: Text::File(crop::Rope::from(emoji)),
            ..Default::default()
        };
        assert_eq!(buf.target(emoji.len(), Motion::Left), 3);
    }

    /// Chrome goes by the direction of the paragraph, also inside Latin words.
    #[test]
    fn left_goes_on_in_a_hebrew_paragraph() {
        let moved = |at| {
            let buf = file("שלום abc\nabc שלום", &[at]);
            let to = |motion| buf.target(at, buf.arrow(motion));
            (to(Motion::Left), to(Motion::Right))
        };
        assert_eq!((moved(2), moved(10)), ((4, 0), (11, 9)));
        assert_eq!((moved(14), moved(19)), ((13, 15), (17, 21)));
    }

    #[test]
    fn chinese_moves_by_words_and_no_character_is_split() {
        // 我们|使用|Rust|编写|终端|。
        let text = "我们使用Rust编写终端。";
        let (right, left) = stops(text);
        assert_eq!(right, left);
        let words: Vec<_> = right.windows(2).map(|w| &text[w[0]..w[1]]).collect();
        assert_eq!(words, ["我们", "使用", "Rust", "编写", "终端", "。"]);
        let family = "👨\u{200d}👩\u{200d}👧";
        let text = format!("e\u{301}te\u{301} {family}東京に行く 한국어 ไทย");
        let (right, left) = stops(&text);
        let clusters: Vec<_> = text.grapheme_indices(true).map(|(at, _)| at).collect();
        for at in right.iter().chain(&left).filter(|&&at| at < text.len()) {
            assert!(clusters.contains(at), "{at} is inside a character");
        }
    }

    #[test]
    fn keys_follow_each_system() {
        use Motion::*;
        let key = |text| Keystroke::parse_with_os(text, gpui::OperatingSystem::Mac).unwrap();
        for (text, linux, mac) in [
            ("left", Some((Left, false)), Some((Left, false))),
            ("backspace", Some((Left, true)), Some((Left, true))),
            ("shift-backspace", Some((Left, true)), Some((Left, true))),
            ("shift-end", Some((LineEnd, false)), Some((LineEnd, false))),
            ("ctrl-left", Some((WordLeft, false)), Some((Left, false))),
            (
                "ctrl-shift-right",
                Some((WordRight, false)),
                Some((Right, false)),
            ),
            ("ctrl-backspace", Some((WordLeft, true)), Some((Left, true))),
            ("ctrl-delete", Some((WordRight, true)), Some((Right, true))),
            ("ctrl-shift-delete", None, Some((Right, true))),
            ("ctrl-alt-left", None, Some((Left, false))),
            ("alt-left", Some((Left, false)), Some((WordLeft, false))),
            (
                "alt-shift-right",
                Some((Right, false)),
                Some((WordRight, false)),
            ),
            ("alt-backspace", Some((Left, true)), Some((WordLeft, true))),
            ("alt-delete", Some((Right, true)), Some((WordRight, true))),
            ("cmd-left", Some((Left, false)), Some((LineStart, false))),
            (
                "cmd-shift-right",
                Some((Right, false)),
                Some((LineEnd, false)),
            ),
            ("cmd-up", None, Some((Start, false))),
            ("cmd-shift-down", None, Some((End, false))),
            ("cmd-backspace", Some((Left, true)), Some((LineStart, true))),
            ("cmd-alt-left", Some((Left, false)), None),
            ("up", None, None),
            ("ctrl-home", None, Some((LineStart, false))),
        ] {
            assert_eq!(of(&key(text), false), linux, "{text} on Linux");
            assert_eq!(of(&key(text), true), mac, "{text} on macOS");
        }
    }

    fn file(text: &str, cursors: &[usize]) -> Buffer {
        let mut b = Buffer {
            text: Text::File(crop::Rope::from(text)),
            ..Default::default()
        };
        b.set_selection(cursors[0]..cursors[0]);
        for &at in &cursors[1..] {
            b.toggle_cursor(at);
        }
        b
    }

    #[test]
    fn every_cursor_deletes_its_own_word_or_line_start() {
        let text = "one two\n我们 终端\nabc";
        let end = text.len();
        // The last two cursors share a word.
        let mut b = file(text, &[7, 21, end - 1, end]);
        assert!(b.delete(Motion::WordLeft));
        assert_eq!(b.text.file(), "one \n我们 \n");
        assert_eq!(b.extra.len(), 2);
        assert!(b.undo());
        assert_eq!(b.text.file(), text);
        let mut b = file(text, &[0, 8]);
        assert!(b.delete(Motion::WordRight));
        assert_eq!(b.text.file(), " two\n 终端\nabc");
        let mut b = file(text, &[4, 15]);
        assert!(b.delete(Motion::LineStart));
        assert_eq!(b.text.file(), "two\n终端\nabc");
        // The deleted text reaches around a selection.
        let mut b = file("a wonderful day", &[11]);
        b.toggle_cursor(5);
        b.set_selection(5..7);
        assert!(b.delete(Motion::WordLeft));
        assert_eq!(b.text.file(), "a  day");
        assert!(b.extra.is_empty());
    }

    #[test]
    fn a_long_line_moves_in_bounded_steps() {
        let text = Text::File(crop::Rope::from("x".repeat(3 * LONG)));
        assert_eq!(text.word_right(5), 5 + LONG);
        assert_eq!(text.word_left(2 * LONG), LONG);
        assert_eq!(text.word_right(3 * LONG), 3 * LONG);
        assert_eq!(text.word_left(0), 0);
    }
}
