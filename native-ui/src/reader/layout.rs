//! Visible rows are not PTY coordinates. A header has no selectable text, and
//! a collapsed section contributes no body rows to selection, copy or quote.
use gladterm_plugin::{Block, Section};

#[derive(Clone, Copy)]
pub(super) enum Row {
    Header(usize),
    Text {
        block: usize,
        section: Option<usize>,
    },
}

impl Row {
    pub fn block(self) -> Option<usize> {
        match self {
            Self::Header(_) => None,
            Self::Text { block, .. } => Some(block),
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Layout {
    pub sections: Vec<Section>,
    folded: Vec<bool>,
    rows: Vec<Row>,
}

impl Layout {
    pub fn project(&self, before: &[Block], blocks: &[Block], sections: Vec<Section>) -> Self {
        if sections.is_empty() {
            return Self::default();
        }
        let mut folded = vec![false; sections.len()];
        // A plugin can reuse an id after a redraw. Never silently hide new output.
        for (i, section) in self.sections.iter().enumerate() {
            if self.folded[i]
                && let Some(n) = sections.iter().position(|s| s.id == section.id)
            {
                let next = &sections[n];
                folded[n] = section.kind == next.kind
                    && section.title == next.title
                    && section.action == next.action
                    && before[section.start..section.start + section.count]
                        == blocks[next.start..next.start + next.count];
            }
        }
        let mut layout = Self {
            sections,
            folded,
            rows: Vec::with_capacity(blocks.len()),
        };
        layout.build(blocks.len());
        layout
    }

    fn build(&mut self, len: usize) {
        self.rows.clear();
        let mut next = 0;
        for (index, s) in self.sections.iter().enumerate() {
            self.rows.extend((next..s.start).map(|block| Row::Text {
                block,
                section: None,
            }));
            self.rows.push(Row::Header(index));
            next = s.start + s.count;
            if !self.folded[index] {
                self.rows.extend((s.start..next).map(|block| Row::Text {
                    block,
                    section: Some(index),
                }));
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
        self.folded[index]
    }

    pub fn toggle(&mut self, index: usize, len: usize) {
        self.folded[index] = !self.folded[index];
        self.build(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_plugin::SectionKind;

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
        let mut layout = Layout::default().project(&[], &old, vec![section(1)]);
        layout.toggle(0, old.len());
        let next = [block("Compiling"), block("More")];
        let moved = layout.project(&old, &next, vec![section(0)]);
        assert!(moved.folded(0));
        assert_eq!(moved.len(next.len()), 2);
        assert!(matches!(moved.row(0), Row::Header(0)));
        assert_eq!(moved.row(1).block(), Some(1));
        let changed = [block("Error"), block("More")];
        let updated = moved.project(&next, &changed, vec![section(0)]);
        assert!(!updated.folded(0));
        assert_eq!(updated.row(1).block(), Some(0));
    }
}
