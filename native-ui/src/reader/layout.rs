//! Visible rows are not PTY coordinates. A header has no selectable text, and
//! a collapsed section contributes no body rows to selection, copy or quote.
use crate::worker::rich::{Gutter, Line};
use gladterm_plugin::{Block, Section, SectionKind};
use std::rc::Rc;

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
    views: Vec<View>,
    lines: Rc<[Line]>,
    rows: Vec<Row>,
}

#[derive(Default, Clone, Copy)]
struct View {
    folded: bool,
    // Diff sections can omit unchanged rows. Markdown cards can show source.
    alternate: bool,
}

impl Layout {
    pub fn project(
        &self,
        before: &[Block],
        blocks: &[Block],
        sections: Vec<Section>,
        lines: Vec<Line>,
    ) -> Self {
        let mut views = vec![View::default(); sections.len()];
        // A plugin can reuse an id after a redraw. Never silently hide new output.
        for (i, section) in self.sections.iter().enumerate() {
            if (self.views[i].folded || self.views[i].alternate)
                && let Some(n) = sections.iter().position(|s| s.id == section.id)
            {
                let next = &sections[n];
                if section.kind == next.kind
                    && section.title == next.title
                    && section.action == next.action
                    && before[section.start..section.start + section.count]
                        == blocks[next.start..next.start + next.count]
                {
                    views[n] = self.views[i];
                }
            }
        }
        let mut layout = Self {
            sections,
            views,
            lines: lines.into(),
            rows: vec![],
        };
        layout.build(blocks.len());
        layout
    }

    fn build(&mut self, len: usize) {
        self.rows.clear();
        if self.sections.is_empty() {
            return;
        }
        let mut next = 0;
        for (index, s) in self.sections.iter().enumerate() {
            self.rows.extend((next..s.start).map(|block| Row::Text {
                block,
                section: None,
            }));
            self.rows.push(Row::Header(index));
            next = s.start + s.count;
            let view = self.views[index];
            if !view.folded {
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

    pub fn folded(&self, index: usize) -> bool {
        self.views[index].folded
    }

    pub fn alternate(&self, index: usize) -> bool {
        self.views[index].alternate
    }

    pub fn section_lines(&self, index: usize) -> &[Line] {
        let s = &self.sections[index];
        &self.lines[s.start..s.start + s.count]
    }

    pub fn line(&self, block: usize, section: Option<usize>) -> Option<&Line> {
        if section
            .is_some_and(|s| self.sections[s].kind == SectionKind::Card && self.views[s].alternate)
        {
            return None;
        }
        self.lines.get(block)
    }

    pub fn visible<'a>(&'a self, blocks: &'a [Block], row: usize) -> Option<&'a Block> {
        let Row::Text { block, section } = self.row(row) else {
            return None;
        };
        Some(
            self.line(block, section)
                .and_then(|line| line.display.as_deref())
                .unwrap_or(&blocks[block]),
        )
    }

    pub fn toggle(&mut self, index: usize, len: usize) {
        self.views[index].folded ^= true;
        self.build(len);
    }

    pub fn switch_view(&mut self, index: usize, len: usize) {
        self.views[index].alternate ^= true;
        self.build(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_plugin::SectionKind;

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
            action: None,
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
            action: None,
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
    }
}
