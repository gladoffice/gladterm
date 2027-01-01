//! Visible rows are not PTY coordinates. A header has no selectable text, and
//! a collapsed section contributes no body rows to selection, copy or quote.
use crate::worker::rich::{Gutter, Line};
use gladterm_plugin::{Block, Section, SectionKind};
use std::{cell::OnceCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy)]
pub(super) enum Row {
    Header(usize),
    Text {
        block: usize,
        section: Option<usize>,
    },
}

#[derive(Default, Clone)]
pub(super) struct Layout {
    pub sections: Vec<Section>,
    /// Lines of the first message that are missing above its first row.
    pub hidden: usize,
    views: Vec<View>,
    lines: Rc<[Line]>,
    /// The document has this many blocks. Higher numbers are lines of `Preview`.
    count: usize,
    rows: Vec<Row>,
    /// The first block of each preview and its message, in order.
    previews: Vec<(usize, usize)>,
    /// How many code lines are below the header of a fence.
    code: HashMap<usize, usize>,
}

/// The lines of a message of the user as Markdown. The document holds only what
/// was typed, as one block.
pub(super) type Preview = Rc<[(Block, Line)]>;

fn same_view(before: &Section, after: &Section) -> bool {
    before.kind == after.kind && before.title == after.title && before.count == after.count
}

/// Whether two rows show the same. Only the newest links keep their buttons, so
/// an old row can lose them.
pub(super) fn same_text(a: &Block, b: &Block) -> bool {
    a.text == b.text && a.style == b.style
}

/// How a message looks after the user changed it, for a Chat that was hidden.
pub(super) struct KeptView {
    section: Section,
    text: u64,
    view: View,
}

fn hash(blocks: &[Block]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    for block in blocks {
        block.text.hash(&mut hasher);
    }
    hasher.finish()
}

/// Note the length of each fence below its header. The opener and the closing line
/// have several spellings, so follow what the parser marked.
fn count_code<'a>(
    code: &mut HashMap<usize, usize>,
    first: usize,
    lines: impl Iterator<Item = &'a Line>,
) {
    let mut below = 0;
    let mut header = first;
    let mut note = |header, below| {
        if below > 0 {
            code.insert(header, below);
        }
    };
    for (i, line) in lines.enumerate() {
        if line.code {
            below += 1;
        } else {
            note(header, std::mem::take(&mut below));
            header = first + i;
        }
    }
    note(header, below);
}

fn is_work(section: &Section) -> bool {
    section.id.starts_with(crate::worker::calls::ID)
}

/// A row of a message that updates and a reload can find again. A long message
/// can lose its first rows, and a reply grows at its end.
#[derive(Clone)]
pub(super) struct Place {
    section: String,
    /// Zero is the header. The rest counts every line of the message.
    from_start: usize,
    from_end: usize,
    text: String,
}

#[derive(Default, Clone, PartialEq)]
struct View {
    folded: bool,
    // Diff sections can omit unchanged rows. Markdown cards can show source.
    alternate: bool,
    /// What a message of the user shows instead of its source.
    preview: Option<Preview>,
    /// Whether the text of the user looks different as Markdown, once its buttons
    /// were needed. It stays with the same text, as the rest of the view does.
    markdown: OnceCell<bool>,
}

impl View {
    fn first(section: &Section) -> Self {
        Self {
            // The program shows the output of a command in full too.
            folded: section.id.starts_with(crate::worker::notice::ID)
                && !(section.id.starts_with(crate::worker::notice::OUTPUT) && section.count > 1)
                || is_work(section),
            ..Self::default()
        }
    }
}

impl Layout {
    pub fn kept_views(&self, blocks: &[Block]) -> Vec<KeptView> {
        let changed = self.sections.iter().zip(&self.views);
        changed
            .filter(|(section, view)| **view != View::first(section))
            .map(|(section, view)| KeptView {
                section: section.clone(),
                text: hash(&blocks[section.start..section.start + section.count]),
                view: view.clone(),
            })
            .collect()
    }

    /// Show every message as at first. Tells whether this changed the rows.
    pub fn forget_views(&mut self, len: usize) -> bool {
        let first: Vec<_> = self.sections.iter().map(View::first).collect();
        let changed = self.views != first;
        if changed {
            self.views = first;
            self.build(len);
        }
        changed
    }

    /// Like `project`, for a document that was loaded again.
    pub fn restore_views(&mut self, blocks: &[Block], kept: &[KeptView]) {
        for old in kept {
            if let Some(i) = self.sections.iter().position(|s| s.id == old.section.id) {
                let s = &self.sections[i];
                if is_work(s)
                    || same_view(&old.section, s)
                        && old.text == hash(&blocks[s.start..s.start + s.count])
                {
                    self.views[i] = old.view.clone();
                }
            }
        }
        self.build(blocks.len());
    }

    pub fn project(
        &self,
        before: &[Block],
        blocks: &[Block],
        sections: Vec<Section>,
        lines: Vec<Line>,
    ) -> Self {
        let mut views: Vec<_> = sections.iter().map(View::first).collect();
        // A plugin can reuse an id after a redraw. Never silently hide new output.
        for (i, section) in self.sections.iter().enumerate() {
            if self.views[i] != View::first(section)
                && let Some(n) = sections.iter().position(|s| s.id == section.id)
            {
                let next = &sections[n];
                // A run of calls grows while it is open. Its title stays visible.
                if is_work(section)
                    || same_view(section, next)
                        && before[section.start..section.start + section.count]
                            .iter()
                            .zip(&blocks[next.start..next.start + next.count])
                            .all(|(a, b)| same_text(a, b))
                {
                    views[n] = self.views[i].clone();
                }
            }
        }
        let mut layout = Self {
            sections,
            views,
            lines: lines.into(),
            ..Self::default()
        };
        layout.build(blocks.len());
        layout
    }

    fn build(&mut self, len: usize) {
        self.rows.clear();
        self.count = len;
        self.previews.clear();
        self.code.clear();
        count_code(&mut self.code, 0, self.lines.iter());
        if self.sections.is_empty() {
            return;
        }
        let mut next = 0;
        let mut previews = len;
        for (index, s) in self.sections.iter().enumerate() {
            self.rows.extend((next..s.start).map(|block| Row::Text {
                block,
                section: None,
            }));
            self.rows.push(Row::Header(index));
            next = s.start + s.count;
            let view = &self.views[index];
            if let Some(preview) = &view.preview {
                let blocks = previews..previews + preview.len();
                self.previews.push((previews, index));
                count_code(
                    &mut self.code,
                    previews,
                    preview.iter().map(|(_, line)| line),
                );
                previews = blocks.end;
                if !view.folded {
                    self.rows.extend(blocks.map(|block| Row::Text {
                        block,
                        section: Some(index),
                    }));
                }
            } else if !view.folded {
                for block in s.start..next {
                    if view.alternate
                        && s.kind == SectionKind::Diff
                        && matches!(
                            self.lines[block].gutter,
                            Some(Gutter::Diff {
                                old: Some(_),
                                new: Some(_)
                            })
                        )
                    {
                        continue;
                    }
                    self.rows.push(Row::Text {
                        block,
                        section: Some(index),
                    });
                }
            }
        }
        self.rows.extend((next..len).map(|block| Row::Text {
            block,
            section: None,
        }));
    }

    pub fn row(&self, index: usize) -> Row {
        if self.sections.is_empty() {
            Row::Text {
                block: index,
                section: None,
            }
        } else {
            self.rows[index]
        }
    }

    pub fn len(&self, blocks: usize) -> usize {
        if self.sections.is_empty() {
            blocks
        } else {
            self.rows.len()
        }
    }

    /// Whether nothing changed. Equal lines can still move up in a message that
    /// loses its first ones.
    pub fn shows(
        &self,
        before: &[Block],
        blocks: &[Block],
        sections: &[Section],
        hidden: usize,
    ) -> bool {
        before == blocks && self.sections == sections && self.hidden == hidden
    }

    /// Whether a row stays when Chat goes back to one page. That one ends at
    /// the size of its text too, and folded lines count. A run of short calls
    /// counts for more than it shows, but never for the other half.
    pub fn on_last_page(&self, blocks: &[Block], row: usize) -> bool {
        let first = match self.row(row) {
            Row::Text { block, .. } if block < self.count => block,
            Row::Header(section)
            | Row::Text {
                section: Some(section),
                ..
            } => self.sections[section].start,
            Row::Text { block, .. } => block,
        };
        let rest = &blocks[first..];
        let size: usize = rest.iter().map(|b| b.text.len() + 1).sum();
        rest.len() <= crate::worker::MAX_BLOCKS && size <= crate::worker::MAX_TEXT / 2
    }

    /// The rows of a section with its header.
    pub fn span(&self, section: usize) -> std::ops::Range<usize> {
        let header = |row: &Row| matches!(row, Row::Header(i) if *i == section);
        let start = self.rows.iter().position(header).unwrap();
        let body = self.rows[start + 1..].iter();
        let count = body
            .take_while(|row| matches!(row, Row::Text { section: Some(i), .. } if *i == section))
            .count();
        start..start + 1 + count
    }

    fn hidden_in(&self, section: usize) -> usize {
        if section == 0 { self.hidden } else { 0 }
    }

    /// The title of a run of calls changes with every call, so a header has no text.
    fn source<'a>(&'a self, blocks: &'a [Block], row: usize) -> &'a str {
        match self.rows[row] {
            Row::Header(_) => "",
            Row::Text { block, .. } => &self.block(blocks, block).text,
        }
    }

    pub fn place(&self, blocks: &[Block], row: usize) -> Option<Place> {
        let (Row::Header(section)
        | Row::Text {
            section: Some(section),
            ..
        }) = *self.rows.get(row)?
        else {
            return None;
        };
        let span = self.span(section);
        let from_start = match row - span.start {
            0 => 0,
            line => line + self.hidden_in(section),
        };
        Some(Place {
            section: self.sections[section].id.clone(),
            from_start,
            from_end: span.end - row,
            text: self.source(blocks, row).to_owned(),
        })
    }

    pub fn find(&self, blocks: &[Block], place: &Place) -> Option<usize> {
        let section = self.index(place)?;
        let span = self.span(section);
        if place.from_start == 0 {
            return Some(span.start);
        }
        let same = |row: &usize| {
            *row > span.start && *row < span.end && self.source(blocks, *row) == place.text
        };
        let below = Some(span.end.saturating_sub(place.from_end));
        let last = (span.start + place.from_start).saturating_sub(self.hidden_in(section));
        // Only the last message still grows. Rows above can go away or return.
        Some(last)
            .filter(same)
            .or_else(|| below.filter(|row| span.end < self.rows.len() && same(row)))
            .or_else(|| (span.start + 1..last).rev().find(same))
            .or(self.folded(section).then_some(span.start))
    }

    /// As `find`, but a row of the last message can have grown.
    pub fn follow(&self, blocks: &[Block], place: &Place) -> Option<usize> {
        let span = self.span(self.index(place)?);
        let hidden = self.hidden_in(self.index(place)?);
        let row = (span.start + place.from_start).checked_sub(hidden);
        row.filter(|&row| place.from_start > 0 && row > span.start && row < span.end)
            .filter(|&row| self.source(blocks, row).starts_with(&place.text))
            .or_else(|| self.find(blocks, place))
    }

    /// The message of a place.
    pub fn index(&self, place: &Place) -> Option<usize> {
        self.sections.iter().position(|s| s.id == place.section)
    }

    pub fn folded(&self, index: usize) -> bool {
        self.views[index].folded
    }

    pub fn alternate(&self, index: usize) -> bool {
        self.views[index].alternate
    }

    /// Whether a message has another view to switch to.
    pub fn has_views(&self, blocks: &[Block], index: usize) -> bool {
        let (section, view) = (&self.sections[index], &self.views[index]);
        let markdown = || {
            let text = &blocks[section.start].text;
            // The preview shows more of a cut one.
            crate::worker::is_cut(text) || crate::worker::rich::has_markdown(text)
        };
        section.id.starts_with("message-")
            || section.id.starts_with("user-")
                && (view.alternate || *view.markdown.get_or_init(markdown))
    }

    /// Whether a Markdown card shows its source as code.
    pub fn raw(&self, index: usize) -> bool {
        self.views[index].alternate && self.views[index].preview.is_none()
    }

    fn preview(&self, block: usize) -> Option<&(Block, Line)> {
        let after = self.previews.partition_point(|(start, _)| *start <= block);
        let (start, section) = self.previews[after.checked_sub(1)?];
        self.views[section].preview.as_ref()?.get(block - start)
    }

    /// A block of the document or of a preview.
    pub fn block<'a>(&'a self, blocks: &'a [Block], block: usize) -> &'a Block {
        self.preview(block)
            .map_or_else(|| &blocks[block], |(block, _)| block)
    }

    /// The blocks that an open message shows.
    pub fn shown(&self, section: usize) -> std::ops::Range<usize> {
        let s = &self.sections[section];
        let Some(preview) = &self.views[section].preview else {
            return s.start..s.start + s.count;
        };
        let at = self.previews.binary_search_by_key(&section, |(_, i)| *i);
        let (start, _) = self.previews[at.unwrap()];
        start..start + preview.len()
    }

    pub fn line(&self, block: usize, section: Option<usize>) -> Option<&Line> {
        if let Some((_, line)) = self.preview(block) {
            return Some(line);
        }
        if section.is_some_and(|s| {
            matches!(
                self.sections[s].kind,
                SectionKind::Card | SectionKind::Activity { .. }
            ) && self.views[s].alternate
        }) {
            return None;
        }
        self.lines.get(block)
    }

    /// The number of code lines below the header of a fence.
    pub fn code_below(&self, block: usize) -> usize {
        self.code.get(&block).copied().unwrap_or_default()
    }

    pub fn visible<'a>(&'a self, blocks: &'a [Block], row: usize) -> Option<&'a Block> {
        let Row::Text { block, section } = self.row(row) else {
            return None;
        };
        Some(
            self.line(block, section)
                .and_then(|line| line.display.as_deref())
                .unwrap_or_else(|| self.block(blocks, block)),
        )
    }

    pub fn toggle(&mut self, index: usize, len: usize) {
        self.views[index].folded ^= true;
        self.build(len);
    }

    pub fn switch_view(&mut self, index: usize, len: usize) {
        self.views[index].alternate ^= true;
        self.views[index].preview = None;
        self.build(len);
    }

    /// Show a message of the user as Markdown.
    pub fn show_preview(&mut self, index: usize, preview: Preview, len: usize) {
        self.views[index].alternate = true;
        self.views[index].preview = Some(preview);
        self.build(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_plugin::{ActivityState, SectionKind};

    #[test]
    fn copying_code_includes_every_line_of_a_diff() {
        use crate::worker::rich::Gutter;
        let line = |code, gutter| Line {
            code,
            gutter,
            ..Line::default()
        };
        let lines = vec![
            line(false, None),
            line(true, Some(Gutter::Code(1))),
            line(true, Some(Gutter::Hunk)),
            line(
                true,
                Some(Gutter::Diff {
                    old: Some(1),
                    new: None,
                }),
            ),
            line(false, None),
        ];
        let blocks = ["```diff", "--- a", "@@ -1 +0,0 @@", "-old", "```"].map(|text| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        });
        let layout = Layout::default().project(&[], &blocks, vec![], lines);
        assert_eq!(layout.code_below(0), 3);
        assert_eq!(layout.code_below(4), 0);
    }

    #[test]
    fn previews_keep_their_lines_and_fences_apart() {
        let block = |text: &str| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        };
        let section = |i: usize| Section {
            id: format!("user-{i}"),
            title: "You".into(),
            kind: SectionKind::Card,
            start: i,
            count: 1,
        };
        let code = format!("```rust\n{}```", "let a = 1;\n".repeat(2000));
        let blocks = [block("**one**\ntwo"), block("plain"), block(&code)];
        let sections = (0..3).map(section).collect();
        let lines = vec![Line::default(); 3];
        let mut layout = Layout::default().project(&[], &blocks, sections, lines);
        // In the order of the messages, whichever opened first.
        for i in [2, 0] {
            layout.show_preview(i, crate::worker::rich::preview(&blocks[i].text), 3);
        }
        assert_eq!((layout.shown(0), layout.shown(1)), (3..5, 1..2));
        let shown = layout.shown(2);
        assert_eq!(shown.start, 5);
        assert_eq!(layout.block(&blocks, 4).text, "two");
        assert_eq!(layout.block(&blocks, 5).text, "```rust");
        assert_eq!(layout.code_below(4), 0);
        assert!(layout.code_below(5) >= 2000);
        assert_eq!(layout.code_below(6), 0);
    }

    #[test]
    fn filtering_keeps_new_and_old_lines_and_resets_on_edit() {
        let mut blocks = ["@@ -1,2 +1,2 @@", " context", "-old", "+new"].map(|text| Block {
            text: text.into(),
            style: "code".into(),
            links: vec![],
        });
        let section = Section {
            id: "diff".into(),
            title: "Changes".into(),
            kind: SectionKind::Diff,
            start: 0,
            count: 4,
        };
        let mut lines: [Line; 4] = Default::default();
        crate::worker::rich::diff::decorate(&blocks, &mut lines);
        let mut layout =
            Layout::default().project(&[], &blocks, vec![section.clone()], lines.into());
        layout.switch_view(0, blocks.len());
        assert_eq!(layout.len(blocks.len()), 4);
        assert_eq!(layout.visible(&blocks, 2).unwrap().text, "-old");
        assert_eq!(layout.visible(&blocks, 3).unwrap().text, "+new");
        let old = blocks.clone();
        blocks[3].text = "+changed".into();
        let mut lines: [Line; 4] = Default::default();
        crate::worker::rich::diff::decorate(&blocks, &mut lines);
        let changed = layout.project(&old, &blocks, vec![section], lines.into());
        assert!(!changed.alternate(0));
        assert_eq!(changed.visible(&blocks, 2).unwrap().text, " context");
    }

    #[test]
    fn a_message_of_the_user_shows_its_markdown_on_request() {
        let block = |text: &str| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        };
        let section = |id: &str, start| Section {
            id: id.into(),
            title: "Title".into(),
            kind: SectionKind::Card,
            start,
            count: 1,
        };
        let typed = "# Plan\n- **one**\n```sh\nls\npwd\n```";
        let blocks = [block(typed), block("Done"), block("| a |\n|---|\n| b |")];
        let sections = vec![
            section("user-0", 0),
            section("message-1", 1),
            section("user-1", 2),
        ];
        let lines = || vec![Line::default(); 3];
        let mut layout = Layout::default().project(&[], &blocks, sections.clone(), lines());
        for i in [2, 0] {
            let preview = crate::worker::rich::preview(&blocks[i].text);
            layout.show_preview(i, preview, blocks.len());
        }
        let text = |layout: &Layout, row| layout.visible(&blocks, row).unwrap().text.clone();
        assert_eq!(layout.len(3), 3 + 6 + 1 + 3);
        assert_eq!(text(&layout, 1), "Plan");
        assert_eq!(text(&layout, 2), "•  one");
        assert_eq!(layout.shown(0), 3..9);
        assert_eq!(layout.shown(1), 1..2);
        assert_eq!(layout.shown(2), 9..12);
        assert_eq!(layout.code_below(5), 2);
        assert_eq!(text(&layout, 8 + 2), "a");
        assert!(layout.alternate(0) && !layout.raw(0));
        // The next message leaves the previews as they are.
        let mut more = blocks.to_vec();
        more.push(block("Next"));
        let mut next = sections;
        next.push(section("message-2", 3));
        let layout = layout.project(&blocks, &more, next, vec![Line::default(); 4]);
        assert_eq!(layout.visible(&more, 1).unwrap().text, "Plan");
        assert_eq!(layout.shown(2), 10..13);
        // Without them the text is there as it was typed.
        let mut layout = layout;
        layout.switch_view(0, 4);
        assert_eq!(layout.visible(&more, 1).unwrap().text, typed);
        assert_eq!(layout.shown(2), 4..7);
    }

    #[test]
    fn a_prompt_has_a_view_button_for_markdown_a_cut_or_the_way_back() {
        let block = |text: &str| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        };
        let cut = crate::worker::prompt_text(&("a".repeat(65000) + "\n# Plan"));
        let blocks = ["Plain", "# Plan", &cut].map(block);
        let sections: Vec<_> = (0..3)
            .map(|i| Section {
                id: format!("user-{i}"),
                title: "You".into(),
                kind: SectionKind::Card,
                start: i,
                count: 1,
            })
            .collect();
        let load = |layout: &Layout, blocks: &[Block]| {
            layout.project(blocks, blocks, sections.clone(), vec![Line::default(); 3])
        };
        let mut layout = load(&Layout::default(), &blocks);
        // Nothing is formatted before its buttons are needed.
        assert!(
            layout
                .views
                .iter()
                .all(|view| view.markdown.get().is_none())
        );
        assert_eq!(
            [0, 1, 2].map(|i| layout.has_views(&blocks, i)),
            [false, true, true]
        );
        // The same text keeps the answer, also after a return to the tab.
        let known = |layout: &Layout| layout.views.iter().filter_map(|v| v.markdown.get()).count();
        assert_eq!(known(&load(&layout, &blocks)), 3);
        let mut back = load(&Layout::default(), &blocks);
        back.restore_views(&blocks, &layout.kept_views(&blocks));
        assert_eq!(known(&back), 3);
        // A late preview can meet other text.
        layout.show_preview(0, crate::worker::rich::preview("# Plan"), 3);
        assert!(layout.has_views(&blocks, 0));
        layout.switch_view(0, 3);
        assert!(!layout.has_views(&blocks, 0));
    }

    #[test]
    fn only_the_output_of_a_command_starts_open() {
        let blocks = ["a", "b"].map(|text| Block {
            text: text.into(),
            style: "code".into(),
            links: vec![],
        });
        for (id, count, folded) in [
            ("notice-output-3", 2, false),
            ("notice-output-3", 1, true),
            ("notice-3", 2, true),
        ] {
            let section = Section {
                id: id.into(),
                title: "Command output".into(),
                kind: SectionKind::Card,
                start: 0,
                count,
            };
            let lines = (0..count).map(|_| Line::default()).collect();
            let layout = Layout::default().project(&[], &blocks[..count], vec![section], lines);
            assert_eq!(layout.folded(0), folded, "{id} {count}");
        }
    }

    #[test]
    fn a_page_ends_at_its_lines_or_the_size_of_its_text() {
        let page = |rows: usize, size: usize| {
            let block = Block {
                text: "x".repeat(size),
                style: "body".into(),
                links: vec![],
            };
            (vec![block; rows], Layout::default())
        };
        let (short, layout) = page(300, 20);
        assert!(layout.on_last_page(&short, 150) && !layout.on_last_page(&short, 50));
        // Fewer rows than a page has, but more text.
        let (long, layout) = page(150, 1000);
        assert!(layout.on_last_page(&long, 140) && !layout.on_last_page(&long, 20));
        // Folded lines take their part of a page.
        let section = |id: &str, start, count| Section {
            id: id.into(),
            title: "Title".into(),
            kind: SectionKind::Card,
            start,
            count,
        };
        let sections = vec![section("message-1", 0, 150), section("message-2", 150, 150)];
        let lines = vec![Line::default(); 300];
        let mut layout = Layout::default().project(&[], &short, sections, lines);
        layout.toggle(1, 300);
        assert!(layout.len(300) < 200);
        assert!(layout.on_last_page(&short, 120) && !layout.on_last_page(&short, 90));
    }

    #[test]
    fn equal_lines_that_move_up_are_a_change() {
        let blocks = ["same", "same"].map(|text| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        });
        let mut layout = Layout::default();
        assert!(layout.shows(&blocks, &blocks, &[], 0));
        layout.hidden = 3;
        assert!(!layout.shows(&blocks, &blocks, &[], 4));
    }

    #[test]
    fn a_growing_run_of_calls_stays_as_the_user_left_it() {
        let blocks = ["Read · a", "Read · b"].map(|text| Block {
            text: text.into(),
            style: "code".into(),
            links: vec![],
        });
        let section = |count| Section {
            id: "work-4".into(),
            title: format!("Read {count} files"),
            kind: SectionKind::Activity {
                state: ActivityState::Running,
            },
            start: 0,
            count,
        };
        let lines = |n| (0..n).map(|_| Line::default()).collect();
        let first = Layout::default().project(&[], &blocks[..1], vec![section(1)], lines(1));
        assert!(first.folded(0));
        let mut grown = first.project(&blocks[..1], &blocks, vec![section(2)], lines(2));
        assert!(grown.folded(0));
        grown.toggle(0, 2);
        let next = grown.project(&blocks, &blocks[..1], vec![section(1)], lines(1));
        assert!(!next.folded(0));
    }

    #[test]
    fn folds_follow_unchanged_sections_when_the_viewport_moves() {
        let block = |text: &str| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        };
        let section = |start| Section {
            id: "work".into(),
            title: "Build".into(),
            kind: SectionKind::Card,

            start,
            count: 1,
        };
        let old = [block("Start"), block("Compiling")];
        let empty = || vec![Line::default(), Line::default()];
        let mut layout = Layout::default().project(&[], &old, vec![section(1)], empty());
        layout.toggle(0, old.len());
        let next = [block("Compiling"), block("More")];
        let moved = layout.project(&old, &next, vec![section(0)], empty());
        assert!(moved.folded(0));
        assert_eq!(moved.len(next.len()), 2);
        assert!(matches!(moved.row(0), Row::Header(0)));
        assert!(matches!(moved.row(1), Row::Text { block: 1, .. }));
        let changed = [block("Error"), block("More")];
        let updated = moved.project(&next, &changed, vec![section(0)], empty());
        assert!(!updated.folded(0));
        assert!(matches!(updated.row(1), Row::Text { block: 0, .. }));
        // Newer links took the buttons of this one.
        let mut linked = old.clone();
        linked[1].links = vec![gladterm_plugin::Link::Copy(0, 9)];
        assert!(
            layout
                .project(&linked, &old, vec![section(1)], empty())
                .folded(0)
        );
    }

    #[test]
    fn a_hidden_chat_gets_its_folds_and_sources_back() {
        let block = |text: &str| Block {
            text: text.into(),
            style: "body".into(),
            links: vec![],
        };
        let section = |id: &str, start| Section {
            id: id.into(),
            title: "Title".into(),
            kind: SectionKind::Card,
            start,
            count: 1,
        };
        let ids = ["message-1", "message-2", "work-3", "message-4"];
        let sections: Vec<_> = (0..).zip(ids).map(|(i, id)| section(id, i)).collect();
        let empty = || ids.map(|_| Line::default()).into();
        let load =
            |blocks: &[Block]| Layout::default().project(&[], blocks, sections.clone(), empty());
        let old = ["# A", "B", "Read", "C"].map(block);
        let mut layout = load(&old);
        layout.switch_view(0, old.len());
        layout.toggle(1, old.len());
        layout.toggle(2, old.len());
        layout.toggle(3, old.len());
        let kept = layout.kept_views(&old);
        assert_eq!(kept.len(), 4);
        // The last reply grew and the calls changed while Chat was hidden.
        let new = ["# A", "B", "Read more", "C and more"].map(block);
        let mut back = load(&new);
        back.restore_views(&new, &kept);
        assert!(back.alternate(0) && back.folded(1));
        assert!(!back.folded(2) && !back.folded(3));
        assert_eq!(back.len(new.len()), 7);
        assert!(load(&new).kept_views(&new).is_empty());
        // Another conversation can use the same numbers.
        assert!(back.forget_views(new.len()) && !back.forget_views(new.len()));
        assert!(back.kept_views(&new).is_empty());
        assert_eq!(back.len(new.len()), 7);
    }
}
