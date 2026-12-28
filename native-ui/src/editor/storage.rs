//! Small prompts stay contiguous. Files use a persistent tree indexed by
//! byte, line break and UTF-16 offset. All selection endpoints are byte offsets.
use super::{from_utf16, word_at};
use crop::Rope;
use std::{borrow::Cow, ops::Range};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete, UnicodeSegmentation};

/// Segment at most this many bytes to either side of a position in a long line.
pub(super) const LONG: usize = 32 * 1024;

#[derive(Debug)]
pub(super) enum Text {
    Input(String),
    File(Rope),
}

impl Default for Text {
    fn default() -> Self {
        Self::Input(String::new())
    }
}

impl Text {
    pub fn input(&self) -> &str {
        match self {
            Self::Input(s) => s,
            Self::File(_) => unreachable!("file access uses the rope"),
        }
    }

    pub fn file(&self) -> &Rope {
        match self {
            Self::File(r) => r,
            Self::Input(_) => unreachable!("only files have a code editor"),
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Input(s) => s.len(),
            Self::File(r) => r.byte_len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        match self {
            Self::Input(s) => Cow::Borrowed(&s[range]),
            Self::File(r) => Cow::Owned(r.byte_slice(range).to_string()),
        }
    }

    pub fn replace_range(&mut self, range: Range<usize>, value: &str) {
        match self {
            Self::Input(s) => s.replace_range(range, value),
            Self::File(r) => r.replace(range, value),
        }
    }

    pub fn floor_char_boundary(&self, mut offset: usize) -> usize {
        offset = offset.min(self.len());
        match self {
            Self::Input(s) => s.floor_char_boundary(offset),
            Self::File(r) => {
                while !r.is_char_boundary(offset) {
                    offset -= 1;
                }
                offset
            }
        }
    }

    pub fn byte(&self, i: usize) -> u8 {
        match self {
            Self::Input(s) => s.as_bytes()[i],
            Self::File(r) => r.byte(i),
        }
    }

    pub fn line(&self, at: usize) -> usize {
        match self {
            Self::Input(s) => s[..at].matches('\n').count(),
            Self::File(r) => r.line_of_byte(at),
        }
    }

    pub fn line_start(&self, row: usize) -> Option<usize> {
        match self {
            Self::Input(s) if row > 0 => s.match_indices('\n').nth(row - 1).map(|(i, _)| i + 1),
            Self::Input(_) => Some(0),
            Self::File(r) => (row <= r.line_of_byte(r.byte_len())).then(|| r.byte_of_line(row)),
        }
    }

    pub fn whole_line(&self, at: usize) -> Range<usize> {
        let row = self.line(at);
        self.line_start(row).unwrap()..self.line_start(row + 1).unwrap_or(self.len())
    }

    pub fn previous(&self, at: usize) -> usize {
        match self {
            Self::Input(s) => s[..at]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i),
            Self::File(r) => {
                // A joined emoji can need context before the current chunk.
                // Keep the chunk start fixed while the cursor looks back.
                let mut cursor = GraphemeCursor::new(at, at, true);
                let mut start = at;
                for chunk in r.byte_slice(..at).chunks().rev() {
                    start -= chunk.len();
                    loop {
                        match cursor.prev_boundary(chunk, start) {
                            Ok(boundary) => return boundary.unwrap_or(0),
                            Err(GraphemeIncomplete::PrevChunk) => break,
                            Err(GraphemeIncomplete::PreContext(end)) => {
                                let context = r.byte_slice(..end).chunks().next_back().unwrap();
                                cursor.provide_context(context, end - context.len());
                            }
                            Err(_) => unreachable!(),
                        }
                    }
                }
                0
            }
        }
    }

    pub fn next(&self, at: usize) -> usize {
        match self {
            Self::Input(s) => at + s[at..].graphemes(true).next().map_or(0, str::len),
            Self::File(r) => at + r.byte_slice(at..).graphemes().next().map_or(0, |g| g.len()),
        }
    }

    pub fn word(&self, at: usize) -> Range<usize> {
        let line = self.whole_line(at);
        let start = self
            .floor_char_boundary(at.saturating_sub(LONG))
            .max(line.start);
        let end = self.floor_char_boundary(at + LONG).min(line.end);
        let word = word_at(&self.slice(start..end), at - start);
        start + word.start..start + word.end
    }

    pub fn utf16(&self, at: usize) -> usize {
        match self {
            Self::Input(s) => s[..at].encode_utf16().count(),
            Self::File(r) => r.utf16_code_unit_of_byte(at),
        }
    }

    pub fn bytes_for_utf16(&self, range: Range<usize>) -> Range<usize> {
        let Self::File(r) = self else {
            return from_utf16(self.input(), range);
        };
        // A platform can request the middle of a surrogate pair. Round up
        // just as the contiguous input does, using only valid scalar boundaries.
        let byte = |units: usize| {
            if units >= r.utf16_len() {
                return r.byte_len();
            }
            let mut lo = 0;
            let mut hi = r.byte_len();
            while lo < hi {
                let mid = self.floor_char_boundary(lo + (hi - lo) / 2);
                if r.utf16_code_unit_of_byte(mid) < units {
                    lo = mid + 1;
                    while !r.is_char_boundary(lo) {
                        lo += 1;
                    }
                } else {
                    hi = mid;
                }
            }
            lo
        };
        byte(range.start)..byte(range.end.max(range.start))
    }
}
