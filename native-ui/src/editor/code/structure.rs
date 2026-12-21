//! Build the delimiter index in the syntax job's existing 128 KiB window.
//! Only cursor lookups and the visible indentation are handled at paint time.
use crate::theme::syntax::Ink;
use std::ops::Range;

pub(super) struct Structure {
    // Sorted byte offsets relative to the syntax window, not the whole file.
    pairs: Vec<(u32, u32)>,
    pub(super) indent: usize,
}

impl Default for Structure {
    fn default() -> Self {
        Self {
            pairs: Vec::new(),
            indent: 4,
        }
    }
}

impl Structure {
    pub(super) fn parse(text: &str, spans: &[(Range<usize>, Ink)]) -> Self {
        let mut pairs = Vec::new();
        let mut stack = Vec::new();
        let mut ignored = spans
            .iter()
            .filter_map(|(range, ink)| matches!(ink, Ink::Comment | Ink::String).then_some(range))
            .peekable();
        for (i, ch) in text.char_indices() {
            let close = match ch {
                '(' => Some(')'),
                '[' => Some(']'),
                '{' => Some('}'),
                '（' => Some('）'),
                '【' => Some('】'),
                '「' => Some('」'),
                '『' => Some('』'),
                '《' => Some('》'),
                ')' | ']' | '}' | '）' | '】' | '」' | '』' | '》' => None,
                _ => continue,
            };
            while ignored.peek().is_some_and(|span| span.end <= i) {
                ignored.next();
            }
            if ignored.peek().is_some_and(|span| span.contains(&i)) {
                continue;
            }
            let at = i as u32;
            if let Some(close) = close {
                stack.push((close, pairs.len()));
                pairs.push((at, at));
            } else if let Some((expected, opener)) = stack.pop() {
                if expected != ch {
                    // A crossing pair like ([)] has no unambiguous partner.
                    stack.clear();
                    continue;
                }
                pairs[opener].1 = at;
                pairs.push((at, pairs[opener].0));
            }
        }
        pairs.retain(|(pos, mate)| pos != mate);
        Self {
            pairs,
            indent: indent_width(text),
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.pairs.clear();
    }

    pub(super) fn matching(
        &self,
        source: &str,
        base: usize,
        caret: usize,
    ) -> Option<[Range<usize>; 2]> {
        let at = caret.checked_sub(base)?;
        let before = source.get(..at)?;
        let (pos, other) = match self.pairs.binary_search_by_key(&(at as u32), |p| p.0) {
            Ok(i) => self.pairs[i],
            Err(i) => {
                let &(p, other) = self.pairs.get(i.checked_sub(1)?)?;
                if before[p as usize..].chars().next()?.len_utf8() + p as usize != at {
                    return None;
                }
                (p, other)
            }
        };
        let width = source[pos as usize..].chars().next()?.len_utf8();
        let span = |p: u32| base + p as usize..base + p as usize + width;
        Some([span(pos.min(other)), span(pos.max(other))])
    }
}

// Infer the most frequent step, rather than treating alignment spaces in
// continuation lines or a single indented comment as another nesting level.
fn indent_width(text: &str) -> usize {
    let (mut two, mut four, mut previous) = (0, 0, 0);
    for line in text.lines() {
        let rest = line.trim_start_matches(' ');
        if rest.is_empty() || rest.starts_with('\t') {
            continue;
        }
        let indent = line.len() - rest.len();
        match indent.abs_diff(previous) {
            2 => two += 1,
            4 => four += 1,
            _ => {}
        }
        previous = indent;
    }
    if two > four { 2 } else { 4 }
}

pub(super) fn guides(text: &str, indent: usize) -> impl Iterator<Item = usize> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let start = i;
        let rest = &text.as_bytes()[i..];
        if rest.first() == Some(&b'\t') {
            i += 1;
        } else if rest.get(..indent)?.iter().all(|&b| b == b' ') {
            i += indent;
        } else {
            return None;
        }
        Some(start)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::data::syntax;

    #[test]
    fn pairs_skip_rust_strings_comments_and_invalid_nesting() {
        let text = "fn 例() {\n  println!(\"}}\", [1]); // }\n}\n([)]";
        let parsed = Structure::parse(text, &syntax::spans("例.rs", text));
        let (a, b) = (text.find('{').unwrap(), text.rfind('}').unwrap());
        for at in [a, a + 1, b, b + 1] {
            assert_eq!(parsed.matching(text, 0, at), Some([a..a + 1, b..b + 1]));
        }
        for at in [text.find('}').unwrap(), text.len() - 3, text.len() - 1] {
            assert_eq!(parsed.matching(text, 0, at), None);
        }
    }

    #[test]
    fn passes_utf8_byte_ranges_across_viewport_blocks() {
        let text = format!("门（{}）", "🙂".repeat(900));
        let parsed = Structure::parse(&text, &[]);
        let base = 131_072;
        let start = base + 3;
        let end = base + text.len();
        assert_eq!(
            parsed.matching(&text, base, end),
            Some([start..start + 3, end - 3..end])
        );
        assert_eq!(parsed.matching(&text, base, start - 3), None);
        assert_eq!(parsed.matching(&text, base, end + 1), None);
    }

    #[test]
    fn only_complete_leading_indent_steps_get_guides() {
        assert_eq!(indent_width("a\n  b\n    c\n  d"), 2);
        assert_eq!(indent_width("a\n    b\n        c"), 4);
        assert_eq!(guides("\t    \t  门", 4).collect::<Vec<_>>(), [0, 1, 5]);
        assert_eq!(guides("    .   ", 2).collect::<Vec<_>>(), [0, 2]);
        assert!(guides("foo()", 2).next().is_none());
    }
}
