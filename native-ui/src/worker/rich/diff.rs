//! Unified hunks. Only number and filter context after validating both counts.
use super::{Gutter, Ink, Line};
use gladterm_plugin::Block;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) struct Hunk {
    pub count: usize,
    old: usize,
    new: usize,
}

pub(crate) fn hunk<'a>(header: &str, body: impl Iterator<Item = &'a str>) -> Option<Hunk> {
    let (ranges, _) = header.strip_prefix("@@ -")?.split_once(" @@")?;
    let (left, right) = ranges.split_once(" +")?;
    let range = |s: &str| {
        let (start, count) = s.split_once(',').unwrap_or((s, "1"));
        let start = start.parse::<usize>().ok()?;
        let count = count.parse::<usize>().ok()?;
        start.checked_add(count)?;
        Some((start, count))
    };
    let (old, mut removed) = range(left)?;
    let (new, mut added) = range(right)?;
    let mut body = body.peekable();
    let mut count = 0;
    while removed != 0 || added != 0 {
        match body.next()?.as_bytes().first() {
            Some(b'-') => removed = removed.checked_sub(1)?,
            Some(b'+') => added = added.checked_sub(1)?,
            Some(b' ') | None => {
                removed = removed.checked_sub(1)?;
                added = added.checked_sub(1)?;
            }
            _ => return None,
        }
        count += 1;
        if body
            .next_if(|next| *next == r"\ No newline at end of file")
            .is_some()
        {
            count += 1;
        }
    }
    (count != 0).then_some(Hunk { count, old, new })
}

// Compare grapheme clusters, not bytes or scalars inside an emoji. Only pair
// unambiguous one-line replacements, never unrelated insertions and deletions.
pub(crate) fn changed(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    fn common<'a>(a: impl Iterator<Item = &'a str>, b: impl Iterator<Item = &'a str>) -> usize {
        a.zip(b)
            .take_while(|(l, r)| l == r)
            .map(|(s, _)| s.len())
            .sum()
    }
    let start = 1 + common(old[1..].graphemes(true), new[1..].graphemes(true));
    let tail = common(
        old[start..].graphemes(true).rev(),
        new[start..].graphemes(true).rev(),
    );
    (start..old.len() - tail, start..new.len() - tail)
}

// Replies often contain just a few +/- lines. Color those in an explicit
// patch fence, but only report file coordinates for complete unified hunks.
pub(super) fn fence(blocks: &[Block], lines: &mut [Line]) {
    for (i, (block, line)) in blocks.iter().zip(lines.iter_mut()).enumerate() {
        let text = &block.text;
        if text.starts_with(['+', '-']) && !text.starts_with("+++ ") && !text.starts_with("--- ") {
            line.gutter = Some(Gutter::Patch {
                line: i + 1,
                added: text.starts_with('+'),
            });
        }
    }
    decorate(blocks, lines);
}

pub(crate) fn decorate(blocks: &[Block], lines: &mut [Line]) {
    let mut i = 0;
    while i < blocks.len() {
        let Some(mut h) = hunk(
            &blocks[i].text,
            blocks[i + 1..].iter().map(|b| b.text.as_str()),
        ) else {
            i += 1;
            continue;
        };
        let start = i + 1;
        let end = start + h.count;
        lines[i].gutter = Some(Gutter::Hunk);
        for n in start..end {
            let (mut old, mut new) = (None, None);
            let text = &blocks[n].text;
            if !text.starts_with(['+', '\\']) {
                old = Some(h.old);
                h.old += 1;
            }
            if !text.starts_with(['-', '\\']) {
                new = Some(h.new);
                h.new += 1;
            }
            lines[n].gutter = Some(Gutter::Diff { old, new });
            if text.starts_with('-')
                && n + 1 < end
                && blocks[n + 1].text.starts_with('+')
                && (n == start || !blocks[n - 1].text.starts_with('-'))
                && (n + 2 == end || !blocks[n + 2].text.starts_with('+'))
            {
                let (removed, added) = changed(text, &blocks[n + 1].text);
                if !removed.is_empty() {
                    lines[n].spans.push((removed, Ink::Deleted));
                }
                if !added.is_empty() {
                    lines[n + 1].spans.push((added, Ink::Inserted));
                }
            }
        }
        i = end;
    }
}
