//! Which lines fold. One pass over a file finds all of its blocks. Markdown
//! has headings, fences and lists. Every other language uses indentation.
use crop::Rope;
use std::{cmp::Reverse, ops::Range};

/// Whole hidden lines below their header, as bytes of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fold {
    pub header: usize,
    pub hidden: Range<usize>,
}

impl Fold {
    pub fn hides(&self, at: usize, eof: usize) -> bool {
        self.hidden.contains(&at) || at == eof && self.hidden.end == at
    }
}

pub(super) struct Block {
    pub fold: Fold,
    /// The level of a Markdown heading, or how deep a block of code is nested,
    /// from 1. Other parts of Markdown have none.
    pub level: usize,
}

fn indent(bytes: impl Iterator<Item = u8>) -> Option<usize> {
    let mut column = 0;
    for byte in bytes {
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            b'\n' | b'\r' => column = 0,
            _ => return Some(column),
        }
    }
    None
}

/// Whether a line of code shows an arrow. This reads only the line and the
/// first one below it, so a click can still find that a region has no end.
pub(super) fn candidate(text: &Rope, row: usize) -> bool {
    // Limit hover work even when the remaining file is all whitespace.
    const LOOKAHEAD: usize = 2048;
    if row + 1 >= text.line_len() {
        return false;
    }
    let line = text.line(row).bytes().take(LOOKAHEAD);
    let below = text.line_slice(row + 1..).bytes().take(LOOKAHEAD);
    let Some(depth) = indent(line.clone()) else {
        return false;
    };
    if indent(below.clone()).is_some_and(|next| next > depth) {
        return true;
    }
    let read = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
    let first = below.clone().find(|b| !b.is_ascii_whitespace());
    if matches!(first, Some(b'#' | b'/')) && !comment(read(line.clone().collect()).trim()) {
        // Skip comments with less indentation.
        let below = read(below.collect());
        let mut lines = below.lines().filter(|line| !comment(line.trim()));
        if lines
            .find_map(|line| indent(line.bytes()))
            .is_some_and(|next| next > depth)
        {
            return true;
        }
    }
    let mut start = line.clone().filter(|b| !b.is_ascii_whitespace());
    if !matches!(start.next(), Some(b'#' | b'/' | b'<' | b'-')) {
        return false;
    }
    let line = read(line.collect());
    let line = line.trim();
    region(line) == Some(true) || opens_comment(line, "/*", "*/")
}

/// A comment or a line for a preprocessor. CSS selectors also start with a
/// hash, but end with a bracket.
fn comment(line: &str) -> bool {
    (line.starts_with('#') || line.starts_with("//")) && !line.ends_with(['(', '[', '{'])
}

/// The start or the end of a region, such as `#region`, `// #region` or
/// `#pragma endregion`.
fn region(line: &str) -> Option<bool> {
    let line = line
        .trim_start_matches(['/', '*', '<', '!', '-', ' '])
        .strip_prefix('#')?
        .trim_start();
    let line = line.strip_prefix("pragma ").unwrap_or(line);
    let (starts, rest) = match line.strip_prefix("end") {
        Some(rest) => (false, rest),
        None => (true, line),
    };
    let rest = rest.strip_prefix("region")?;
    (!rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')).then_some(starts)
}

fn opens_comment(line: &str, open: &str, close: &str) -> bool {
    line.starts_with(open) && !line.contains(close)
}

/// All blocks in the order of their headers. No two have the same one.
pub(super) fn blocks(text: &Rope, markdown: bool) -> Vec<Block> {
    let mut blocks = if markdown {
        Markdown::default().scan(text)
    } else {
        Code::default().scan(text, 0, false)
    };
    // A list item can start with a fence. Keep the longer block.
    blocks.sort_unstable_by_key(|b| (b.fold.header, Reverse(b.fold.hidden.end)));
    blocks.dedup_by_key(|b| b.fold.header);
    if !markdown {
        let mut ends = Vec::new();
        for block in &mut blocks {
            while ends.pop_if(|end| *end <= block.fold.header).is_some() {}
            ends.push(block.fold.hidden.end);
            block.level = ends.len();
        }
    }
    blocks
}

/// The block that starts at a line. Code needs nothing above that line.
pub(super) fn block_at(text: &Rope, row: usize, markdown: bool) -> Option<Fold> {
    let header = text.byte_of_line(row);
    let blocks = if markdown {
        blocks(text, true)
    } else {
        Code::default().scan(text, row, true)
    };
    let mut folds = blocks.into_iter().map(|b| b.fold);
    folds.find(|fold| fold.header == header)
}

/// The innermost open block around a position.
pub(super) fn block_around(
    text: &Rope,
    at: usize,
    markdown: bool,
    folded: &[Fold],
) -> Option<Fold> {
    let folds = blocks(text, markdown).into_iter().map(|b| b.fold);
    folds
        .take_while(|fold| fold.header <= at)
        .filter(|fold| at < fold.hidden.start || fold.hides(at, text.byte_len()))
        .filter(|fold| {
            folded
                .binary_search_by_key(&fold.header, |f| f.header)
                .is_err()
        })
        .last()
}

/// Visit whole lines from a row with their place in the file. Stop on false.
fn each_line(text: &Rope, row: usize, mut visit: impl FnMut(&str, Range<usize>) -> bool) {
    let mut start = text.byte_of_line(row);
    // A line can continue in the next chunk.
    let mut part = String::new();
    for chunk in text.byte_slice(start..).chunks() {
        for piece in chunk.split_inclusive('\n') {
            if !part.is_empty() || !piece.ends_with('\n') {
                part.push_str(piece);
            }
            if !piece.ends_with('\n') {
                continue;
            }
            let line = if part.is_empty() { piece } else { &part };
            let end = start + line.len();
            if !visit(line, start..end) {
                return;
            }
            start = end;
            part.clear();
        }
    }
    if !part.is_empty() {
        visit(&part, start..start + part.len());
    }
}

/// The end of the first line from a position that passes a test.
fn find_line(text: &Rope, from: usize, test: impl Fn(&str) -> bool) -> Option<usize> {
    let mut found = None;
    if from < text.byte_len() {
        each_line(text, text.line_of_byte(from), |line, span| {
            if test(line) {
                found = Some(span.end);
            }
            found.is_none()
        });
    }
    found
}

fn emit(found: &mut Vec<Block>, header: usize, hidden: Range<usize>, level: usize) {
    if hidden.start < hidden.end {
        let fold = Fold { header, hidden };
        found.push(Block { fold, level });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Line,
    Comment,
    Region,
}

/// A line whose block can still grow.
struct Open {
    kind: Kind,
    header: usize,
    /// Where the next line starts.
    body: usize,
    depth: usize,
    /// The end of the last deeper line.
    last: usize,
    /// The end if no bracket closes this block.
    cut: Option<usize>,
    /// Whether the line ends with an opening bracket.
    bracket: bool,
}

impl Open {
    fn new(kind: Kind, depth: usize, span: &Range<usize>) -> Self {
        Self {
            kind,
            header: span.start,
            body: span.end,
            depth,
            last: span.end,
            cut: None,
            bracket: false,
        }
    }
}

/// End an open block and all blocks inside it. Lines after its end stay open.
fn close(stack: &mut Vec<Open>, i: usize, end: Option<usize>, found: &mut Vec<Block>) {
    let after = |open: &Open| end.or(open.cut).unwrap_or(open.last);
    let first = stack.get(i).map_or(0, after);
    let mut index = i;
    for k in i..stack.len() {
        let open = &stack[index];
        if k > i && open.header >= first {
            index += 1;
            continue;
        }
        let open = stack.remove(index);
        let end = if k == i {
            first
        } else {
            open.cut.unwrap_or(open.last)
        };
        emit(found, open.header, open.body..end, 0);
    }
}

fn grow(stack: &mut [Open], depth: usize, end: usize) {
    for open in stack {
        if open.kind != Kind::Region && open.depth < depth {
            open.last = end;
        }
    }
}

/// A block has the deeper lines below its header. Three things can have less
/// indentation inside it: comments, regions, and any text before the bracket
/// that closes the header.
#[derive(Default)]
struct Code {
    stack: Vec<Open>,
    found: Vec<Block>,
    /// The end of the last line that is not blank.
    previous: usize,
    /// The end of a comment over several lines.
    skip: usize,
    /// No comment ends below.
    unclosed: bool,
}

impl Code {
    fn scan(mut self, text: &Rope, row: usize, only: bool) -> Vec<Block> {
        let first = text.byte_of_line(row);
        each_line(text, row, |line, span| {
            if span.start >= self.skip {
                self.line(text, line, span);
            }
            !only || self.stack.first().is_some_and(|open| open.header == first)
        });
        close(&mut self.stack, 0, None, &mut self.found);
        self.found
    }

    fn line(&mut self, text: &Rope, line: &str, span: Range<usize>) {
        let Some(depth) = indent(line.bytes()) else {
            return;
        };
        let line = line.trim();
        let previous = std::mem::replace(&mut self.previous, span.end);
        if let Some(starts) = region(line) {
            if starts {
                grow(&mut self.stack, depth, span.end);
                self.stack.push(Open::new(Kind::Region, depth, &span));
            } else {
                let open = self.stack.iter().rposition(|o| o.kind == Kind::Region);
                if let Some(i) = open {
                    close(&mut self.stack, i, Some(span.end), &mut self.found);
                }
                grow(&mut self.stack, depth, span.end);
            }
            return;
        }
        if !self.unclosed && opens_comment(line, "/*", "*/") {
            if let Some(end) = find_line(text, span.end, |line| line.contains("*/")) {
                emit(&mut self.found, span.start, span.end..end, 0);
                grow(&mut self.stack, depth, end);
                (self.skip, self.previous) = (end, end);
                return;
            }
            self.unclosed = true;
        }
        let bracket = line.ends_with(['(', '[', '{']);
        let kind = if comment(line) {
            Kind::Comment
        } else {
            Kind::Line
        };
        if line.starts_with([')', ']', '}'])
            && let Some(i) = self
                .stack
                .iter()
                .rposition(|open| open.bracket && open.depth == depth)
        {
            close(&mut self.stack, i, Some(previous), &mut self.found);
        }
        // A line that opens or closes a bracket of its own starts something
        // new. The missing bracket of the header will not follow.
        let ends = |open: &Open| {
            open.kind != Kind::Region
                && depth <= open.depth
                && (kind == Kind::Line || open.kind == Kind::Comment)
                && !(open.bracket && open.last > open.body && balanced(line))
        };
        while let Some(i) = self.stack.iter().position(ends) {
            close(&mut self.stack, i, None, &mut self.found);
        }
        grow(&mut self.stack, depth, span.end);
        for open in &mut self.stack {
            if kind == Kind::Line && open.kind != Kind::Region && depth <= open.depth {
                open.cut.get_or_insert(open.last);
            }
        }
        self.stack.push(Open {
            bracket,
            ..Open::new(kind, depth, &span)
        });
    }
}

fn balanced(line: &str) -> bool {
    let count = |set: [char; 3]| line.matches(set).count();
    count(['(', '[', '{']) == count([')', ']', '}'])
}

/// Code between two lines of backticks or tildes.
struct Fence {
    header: usize,
    body: usize,
    last: usize,
    mark: char,
    length: usize,
    depth: usize,
    /// The column of the list item around it. The fence ends with the item.
    item: usize,
}

/// What a line of `=` or `-` below the last line means.
#[derive(Default)]
enum Above {
    /// A new paragraph can start.
    #[default]
    Nothing,
    /// The first line of a paragraph and the end of the text before it.
    Paragraph(Range<usize>, usize),
    /// A list, a table or a quote.
    Other,
}

#[derive(Default)]
struct Markdown {
    /// Level, header and body of the open headings.
    headings: Vec<(usize, usize, usize)>,
    /// Lines with deeper lines below, and the column of the text of an item.
    stack: Vec<Open>,
    items: Vec<usize>,
    fence: Option<Fence>,
    above: Above,
    found: Vec<Block>,
    previous: usize,
    skip: usize,
    unclosed: bool,
}

impl Markdown {
    fn scan(mut self, text: &Rope) -> Vec<Block> {
        each_line(text, 0, |line, span| {
            if span.start >= self.skip {
                self.line(text, line, span);
            }
            true
        });
        if let Some(fence) = self.fence.take() {
            self.end_fence(&fence, fence.last);
        }
        self.end_lines(0);
        self.end_headings(1, self.previous);
        self.found
    }

    fn line(&mut self, text: &Rope, line: &str, span: Range<usize>) {
        let Some(depth) = indent(line.bytes()) else {
            self.above = Above::Nothing;
            return;
        };
        if span.start == 0 {
            let mark = line.trim_end();
            if matches!(mark, "---" | "+++")
                && let Some(end) = find_line(text, span.end, |line| {
                    let line = line.trim_end();
                    line == mark || mark == "---" && line == "..."
                })
            {
                emit(&mut self.found, 0, span.end..end, 0);
                (self.skip, self.previous) = (end, end);
                return;
            }
        }
        let line = line.trim();
        let previous = std::mem::replace(&mut self.previous, span.end);
        if let Some(mut fence) = self.fence.take() {
            if depth >= fence.item {
                fence.last = span.end;
                let closes = depth < fence.item + 4
                    && line.len() >= fence.length
                    && line.chars().all(|c| c == fence.mark);
                if closes {
                    self.end_fence(&fence, span.end);
                } else {
                    self.fence = Some(fence);
                }
                return;
            }
            self.end_fence(&fence, fence.last);
        }
        if let Some(i) = self.stack.iter().position(|open| depth <= open.depth) {
            // The first line of a paragraph stays known in `above`.
            self.end_lines(i);
        }
        grow(&mut self.stack, depth, span.end);
        let item = self.items.iter().rev().find(|&&column| column <= depth);
        let item = item.copied().unwrap_or(0);
        if !self.unclosed && opens_comment(line, "<!--", "-->") {
            if let Some(end) = find_line(text, span.end, |line| line.contains("-->")) {
                emit(&mut self.found, span.start, span.end..end, 0);
                grow(&mut self.stack, depth, end);
                (self.skip, self.previous) = (end, end);
                self.above = Above::Nothing;
                return;
            }
            self.unclosed = true;
        }
        if item == 0 && depth < 4 {
            if let Above::Paragraph(first, before) = &self.above
                && let Some(level) = underline(line)
            {
                let (first, before) = (first.clone(), *before);
                return self.heading(level, first, before);
            }
            if let Some(level) = heading(line) {
                return self.heading(level, span, previous);
            }
        }
        let (mut column, mut rest) = (depth, line);
        while let Some(width) = marker(rest) {
            column += width;
            rest = rest.get(width..).unwrap_or("").trim_start();
        }
        let inside = if column > depth { column } else { item };
        self.stack.push(Open::new(Kind::Line, depth, &span));
        self.items.push(if column > depth { column } else { 0 });
        if column < inside + 4
            && let Some((mark, length)) = fence(rest)
        {
            self.fence = Some(Fence {
                header: span.start,
                body: span.end,
                last: span.end,
                mark,
                length,
                depth: column,
                item: inside,
            });
            self.above = Above::Nothing;
            return;
        }
        let plain = inside == 0 && depth < 4 && !line.starts_with(['>', '|', '<']);
        self.above = match std::mem::take(&mut self.above) {
            // A thematic break ends before the next paragraph.
            _ if underline(line).is_some() => Above::Nothing,
            Above::Nothing if plain => Above::Paragraph(span, previous),
            above @ Above::Paragraph(..) if inside == 0 => above,
            _ => Above::Other,
        };
    }

    fn heading(&mut self, level: usize, line: Range<usize>, before: usize) {
        self.end_lines(0);
        self.end_headings(level, before);
        self.headings.push((level, line.start, line.end));
        self.above = Above::Nothing;
    }

    fn end_headings(&mut self, level: usize, end: usize) {
        while let Some((level, header, body)) = self.headings.pop_if(|open| open.0 >= level) {
            emit(&mut self.found, header, body..end, level);
        }
    }

    fn end_lines(&mut self, i: usize) {
        close(&mut self.stack, i, None, &mut self.found);
        self.items.truncate(i);
    }

    fn end_fence(&mut self, fence: &Fence, end: usize) {
        emit(&mut self.found, fence.header, fence.body..end, 0);
        grow(&mut self.stack, fence.depth, end);
    }
}

fn heading(line: &str) -> Option<usize> {
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    ((1..=6).contains(&level) && (rest.is_empty() || rest.starts_with([' ', '\t'])))
        .then_some(level)
}

/// The level of the heading that this line makes of the paragraph above it.
fn underline(line: &str) -> Option<usize> {
    if line.bytes().all(|b| b == b'=') {
        Some(1)
    } else {
        line.bytes().all(|b| b == b'-').then_some(2)
    }
}

fn fence(line: &str) -> Option<(char, usize)> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = line.trim_start_matches(mark);
    let length = line.len() - rest.len();
    (length >= 3 && (mark == '~' || !rest.contains('`'))).then_some((mark, length))
}

/// The width of a list marker with the spaces after it.
fn marker(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let sign = match line.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' => digits == 0,
        b'.' | b')' => (1..10).contains(&digits),
        _ => false,
    };
    let rest = line.get(digits + 1..).filter(|_| sign)?;
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    (spaces > 0 || rest.is_empty())
        .then_some(digits + 1 + if (1..5).contains(&spaces) { spaces } else { 1 })
}

/// Keep the folds that an edit does not touch. `starts` tells whether the edit
/// starts a line, `line` whether the text after it does.
pub(super) fn shift(
    folds: &mut Vec<Fold>,
    range: &Range<usize>,
    inserted: usize,
    starts: bool,
    line: bool,
) {
    folds.retain_mut(|f| {
        if range.end < f.header || line && range.end == f.header {
            let shift = |at: usize| at - range.len() + inserted;
            f.header = shift(f.header);
            f.hidden = shift(f.hidden.start)..shift(f.hidden.end);
            true
        } else {
            // At the end of the file, the last hidden line can lack its break.
            range.start > f.hidden.end || starts && range.start == f.hidden.end
        }
    });
}

/// Keep the folds before the first and after the last difference between two
/// versions of a file.
pub(super) fn follow(folds: &mut Vec<Fold>, old: &Rope, new: &Rope) {
    if folds.is_empty() {
        return;
    }
    let (from, to) = (old.byte_len(), new.byte_len());
    let start = common(old.chunks(), new.chunks(), false);
    if start == from && start == to {
        return;
    }
    let end = common(old.chunks().rev(), new.chunks().rev(), true).min(from.min(to) - start);
    let starts = start == 0 || old.byte(start - 1) == b'\n';
    let line = to == end || new.byte(to - end - 1) == b'\n';
    shift(folds, &(start..from - end), to - end - start, starts, line);
}

/// The number of equal bytes at the start, or at the end with `back`.
fn common<'a>(
    mut a: impl Iterator<Item = &'a str>,
    mut b: impl Iterator<Item = &'a str>,
    back: bool,
) -> usize {
    let (mut x, mut y): (&[u8], &[u8]) = (&[], &[]);
    let mut total = 0;
    loop {
        for (rest, more) in [
            (&mut x, &mut a as &mut dyn Iterator<Item = _>),
            (&mut y, &mut b),
        ] {
            while rest.is_empty() {
                let Some(next) = more.next() else {
                    return total;
                };
                *rest = next.as_bytes();
            }
        }
        let n = x.len().min(y.len());
        let ((p, x_rest), (q, y_rest)) = if back {
            let (x, y) = (x.split_at(x.len() - n), y.split_at(y.len() - n));
            ((x.1, x.0), (y.1, y.0))
        } else {
            (x.split_at(n), y.split_at(n))
        };
        if p != q {
            let same = |(a, b): &(&u8, &u8)| a == b;
            return total
                + if back {
                    p.iter().rev().zip(q.iter().rev()).take_while(same).count()
                } else {
                    p.iter().zip(q).take_while(same).count()
                };
        }
        total += n;
        (x, y) = (x_rest, y_rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Header and last hidden line of each block, from 1, and its level.
    fn rows(source: &str, markdown: bool) -> Vec<(usize, usize, usize)> {
        let text = Rope::from(source);
        let row = |at| text.line_of_byte(at) + 1;
        let found = blocks(&text, markdown);
        for block in &found {
            let hidden = &block.fold.hidden;
            assert_eq!(text.byte_of_line(row(hidden.start) - 1), hidden.start);
            assert_eq!(hidden.start, text.byte_of_line(row(block.fold.header)));
        }
        found
            .iter()
            .map(|b| (row(b.fold.header), row(b.fold.hidden.end - 1), b.level))
            .collect()
    }

    fn markdown(source: &str) -> Vec<(usize, usize, usize)> {
        let found = rows(source, true);
        // Line ends must not matter.
        assert_eq!(rows(&source.replace('\n', "\r\n"), true), found);
        found
    }

    /// Code also has to give the same block for a click on its header.
    fn code(source: &str) -> Vec<(usize, usize, usize)> {
        let found = rows(source, false);
        assert_eq!(rows(&source.replace('\n', "\r\n"), false), found);
        let text = Rope::from(source);
        for block in blocks(&text, false) {
            let row = text.line_of_byte(block.fold.header);
            assert_eq!(block_at(&text, row, false), Some(block.fold));
            assert!(candidate(&text, row), "line {}", row + 1);
        }
        found
    }

    #[test]
    fn headings_end_at_the_same_or_a_higher_level() {
        let source = "intro\n# 一\ntext\n## 二\n### 三🙂\ndeep\n\n## Four ##\nx\n#five\n# Six\n####### no\nend";
        assert_eq!(
            markdown(source),
            [(2, 10, 1), (4, 6, 2), (5, 6, 3), (8, 10, 2), (11, 13, 1)]
        );
        // Nothing but blank lines or a deeper heading at the end.
        assert_eq!(markdown("# a\n\n\n# b\n## c\n"), [(4, 5, 1)]);
        assert_eq!(markdown("# only"), []);
        assert_eq!(markdown(""), []);
        assert_eq!(markdown("#\n#\ttab\n    # code\n"), [(2, 3, 1)]);
    }

    #[test]
    fn setext_headings_start_with_their_paragraph() {
        assert_eq!(
            markdown("Title\n=====\ntext\n\nlong\nname\n---\nmore\n\nNext\n===\n"),
            [(1, 8, 1), (5, 8, 2), (10, 11, 1)]
        );
        // Breaks, lists, tables and quotes are not headings.
        for source in [
            "text\n\n---\nmore",
            "- item\n---\nmore",
            "- item\nlazy\n---\nmore",
            "| a |\n---\nmore",
            "> quote\n---\nmore",
        ] {
            assert_eq!(markdown(source), [], "{source}");
        }
    }

    #[test]
    fn fences_hide_headings_and_end_with_their_list_item() {
        assert_eq!(
            markdown("# a\n```sh\n# no\n~~~\n``\n```\n~~~~\n~~~\n# no\n~~~~  \n# b\nx"),
            [(1, 10, 1), (2, 6, 0), (7, 10, 0), (11, 12, 1)]
        );
        assert_eq!(
            markdown("1. one\n\n   ```\n   # no\n\n   ```\n   text\n2. two\n# b\nx"),
            [(1, 7, 0), (3, 6, 0), (9, 10, 1)]
        );
        // The marker and the fence share a line. The item hides more.
        assert_eq!(
            markdown("- ```\n  # no\n  ```\n  text\n- ~~~\n  # no\n# b\nx"),
            [(1, 4, 0), (5, 6, 0), (7, 8, 1)]
        );
        // Without an end, code goes on to the end of the file.
        assert_eq!(markdown("# a\n```\n# no\n\nx"), [(1, 5, 1), (2, 5, 0)]);
        assert_eq!(markdown("```a`b\n# yes\nx"), [(2, 3, 1)]);
    }

    #[test]
    fn front_matter_comments_and_lists_fold() {
        assert_eq!(
            markdown("---\ntitle: 你好\n# no\n---\n# yes\n<!--\n# no\n-->\nx"),
            [(1, 4, 0), (5, 9, 1), (6, 8, 0)]
        );
        assert_eq!(markdown("+++\na = 1\n+++\nx"), [(1, 3, 0)]);
        assert_eq!(markdown("---\n# yes\n<!-- open\nx"), [(2, 4, 1)]);
        assert_eq!(
            markdown("- a\n  - b\n    - c\n\n      more\n  - d\n- e\n"),
            [(1, 6, 0), (2, 5, 0), (3, 5, 0)]
        );
    }

    #[test]
    fn code_folds_by_indentation_and_keeps_the_closing_line() {
        let source = "first\nparent:\n\tchild:\n\n\t\t你好🙂\n\tnext\n\nend";
        assert_eq!(code(source), [(2, 6, 1), (3, 5, 2)]);
        let text = Rope::from(source);
        assert!(!candidate(&text, 3));
        assert!(!candidate(&text, 4));
        assert_eq!(
            code("if a {\n    b\n} else {\n    c\n}\n"),
            [(1, 2, 1), (3, 4, 1)]
        );
    }

    #[test]
    fn comments_and_brackets_reach_past_lines_without_indentation() {
        let source = "fn a() {\n    x\n#ifdef Y\n    y\n#endif\nraw\n// z\n    z\n}\nend";
        assert_eq!(code(source)[0], (1, 8, 1));
        // A comment after a block belongs to the next one.
        assert_eq!(
            code("def a():\n    x\n# c\n    y\n\n# d\ndef b():\n    z"),
            [(1, 4, 1), (3, 4, 2), (7, 8, 1)]
        );
        // This bracket belongs to another line.
        assert_eq!(
            code("a = f(\n    x)\nb = 1\nc = [1,\n    2\n]\n"),
            [(1, 2, 1), (4, 5, 1)]
        );
        assert_eq!(code("a = f(\n    x)\nb = 1\n"), [(1, 2, 1)]);
        assert_eq!(code("a {\n  b\n}\n#id {\n  c\n}\n"), [(1, 2, 1), (4, 5, 1)]);
    }

    #[test]
    fn regions_and_comments_fold_without_indentation() {
        assert_eq!(
            code("#region A\nx\n// #region B\ny\n// #endregion\n#pragma endregion\nz"),
            [(1, 6, 1), (3, 5, 2)]
        );
        assert_eq!(code("#region open\nx\n#regions\ny"), []);
        assert_eq!(code("/*\nx\ny */\nz\n/* a */\nb"), [(1, 3, 1)]);
        assert_eq!(code("/*\nx\n/**\ny"), []);
        assert_eq!(code("a {\n  b\n/*\nc\n*/\n  d\n}"), [(1, 6, 1), (3, 5, 2)]);
    }

    #[test]
    fn the_innermost_open_block_folds_first() {
        let text = Rope::from("# a\nx\n## b\ny\n");
        let at = text.byte_of_line(3);
        let inner = block_around(&text, at, true, &[]).unwrap();
        assert_eq!(inner.header, text.byte_of_line(2));
        let outer = block_around(&text, inner.header, true, &[inner]).unwrap();
        assert_eq!(outer.header, 0);
        assert_eq!(block_around(&text, 0, true, &[outer]), None);
        assert_eq!(block_at(&text, 1, true), None);
    }

    #[test]
    fn folds_follow_another_version_of_the_file() {
        let all = |text: &Rope| -> Vec<Fold> {
            blocks(text, false).into_iter().map(|b| b.fold).collect()
        };
        let source = "a:\n  1\nb:\n  2\nc:\n  3\n";
        let old = Rope::from(source);
        for (new, kept) in [
            (source.to_owned(), vec!["a:", "b:", "c:"]),
            (source.replace("  2", "  20"), vec!["a:", "c:"]),
            (source.replace("b:", "你好\nb:"), vec!["a:", "b:", "c:"]),
            (source.replace("a:\n  1\n", ""), vec!["b:", "c:"]),
            (format!("{source}d"), vec!["a:", "b:", "c:"]),
            (String::new(), vec![]),
        ] {
            let mut folds = all(&old);
            let new = Rope::from(new);
            follow(&mut folds, &old, &new);
            let names: Vec<_> = folds
                .iter()
                .map(|f| new.byte_slice(f.header..f.hidden.start - 1).to_string())
                .collect();
            assert_eq!(names, kept);
            assert!(folds.iter().all(|fold| all(&new).contains(fold)));
        }
    }

    #[test]
    fn a_fold_ends_with_a_whole_line() {
        let after = |old: &str, new: &str| {
            let (old, new) = (Rope::from(old), Rope::from(new));
            let mut folds: Vec<_> = blocks(&old, true).into_iter().map(|b| b.fold).collect();
            follow(&mut folds, &old, &new);
            folds.len()
        };
        assert_eq!(
            after("# a\none\n# c\nthree", "# a\none\n# c\nthree\nfour"),
            1
        );
        assert_eq!(after("# c\nthree", "# c\nthree more"), 0);
        assert_eq!(after("# c\nthree\n", "# c\nthree\n# d\n"), 1);
    }

    /// Run with `--ignored --nocapture` and a release build.
    #[test]
    #[ignore = "a measurement"]
    fn measure_five_megabytes() {
        use std::time::Instant;
        let mut md = String::new();
        for i in 0.. {
            if md.len() > 5_000_000 {
                break;
            }
            md += &format!(
                "# Part {i}\n\nSome text about 折叠 and more words in a line.\n\n## Use\n\n- one\n  - two\n\n```sh\n# no heading\nls\n```\n\n### Notes\n\n{}\n\n",
                "A paragraph with ordinary words. ".repeat(6)
            );
        }
        let mut rs = String::new();
        for i in 0.. {
            if rs.len() > 5_000_000 {
                break;
            }
            rs += &format!(
                "/// Call number {i}.\nfn call_{i}(value: usize) -> usize {{\n    if value > {i} {{\n        return value * 2;\n    }}\n    match value {{\n        0 => 1,\n        _ => value,\n    }}\n}}\n\n"
            );
        }
        for (name, source, markdown) in [("Markdown", md, true), ("Rust", rs, false)] {
            let text = Rope::from(source);
            let start = Instant::now();
            let found = blocks(&text, markdown);
            let all = start.elapsed();
            let mut folds: Vec<_> = found.iter().map(|b| b.fold.clone()).collect();
            println!(
                "{name}: {} lines, {} blocks in {all:?}, folds {} KiB",
                text.line_len(),
                found.len(),
                folds.len() * size_of::<Fold>() / 1024
            );
            let last = text.line_len() - 11;
            let start = Instant::now();
            block_at(&text, last, markdown);
            println!("  one block near the end {:?}", start.elapsed());
            let headers: Vec<_> = folds.iter().map(|f| f.header as u32).collect();
            let start = Instant::now();
            let mut arrows = 0;
            for row in last - 60..last {
                arrows += usize::from(if markdown {
                    let at = text.byte_of_line(row) as u32;
                    headers.binary_search(&at).is_ok()
                } else {
                    candidate(&text, row)
                });
            }
            println!(
                "  {arrows} arrows in 60 visible lines {:?}",
                start.elapsed()
            );
            let start = Instant::now();
            shift(&mut folds, &(0..0), 1, true, true);
            println!("  one typed character {:?}", start.elapsed());
            let mut other = text.clone();
            other.insert(text.byte_len() / 2, "x");
            let start = Instant::now();
            follow(&mut folds, &text, &other);
            println!("  undo {:?}", start.elapsed());
        }
    }
}
