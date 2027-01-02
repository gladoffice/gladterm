use super::{ChatView, Client, Control, Layout, Row, form::patch_line, tr};
use crate::{
    platform::transcript::{
        edits::{self, Origin},
        patch,
    },
    theme::Preferences,
    worker::calls::SHORT_EDIT,
};
use gpui::{AnyElement, Context, Div, Stateful, Task, div, prelude::*, px, rgb};
use std::collections::HashMap;

type Found = Result<patch::Patch, &'static str>;

struct Open {
    _reader: Task<()>,
    result: Option<Found>,
}

#[derive(Default)]
pub(super) struct Patches {
    source: Option<String>,
    calls: HashMap<usize, String>,
    open: HashMap<String, Open>,
    /// What the user folded or opened.
    chosen: HashMap<String, bool>,
    /// Too long to show at once, or not readable. A call that ends gets another
    /// text, and then a new look.
    folded: HashMap<String, String>,
    /// Those on screen that nobody has read yet.
    wanted: HashMap<String, String>,
    reader: Option<Task<()>>,
}

impl Patches {
    /// Note a call on screen. Its changes show if they are short or if the user
    /// opened them before.
    fn want(&mut self, id: &str, text: &str) -> bool {
        let known = self.open.contains_key(id)
            || self.chosen.get(id) == Some(&false)
            || self.folded.get(id).is_some_and(|before| before == text);
        if !known {
            self.wanted.insert(id.to_owned(), text.to_owned());
        }
        !known
    }

    /// Returns whether it shows now.
    fn found(&mut self, id: String, text: String, result: Found) -> bool {
        let chosen = self.chosen.get(&id).copied();
        let short = matches!(&result, Ok(p) if !p.cut && p.lines.len() <= SHORT_EDIT);
        if self.open.contains_key(&id) || chosen == Some(false) {
            return false;
        }
        if chosen.is_none() && !short {
            self.folded.insert(id, text);
            return false;
        }
        let open = Open {
            _reader: Task::ready(()),
            result: Some(result),
        };
        self.open.insert(id, open);
        true
    }

    fn call(&self, index: usize) -> Option<(&String, &String)> {
        Some((self.source.as_ref()?, self.calls.get(&index)?))
    }

    pub(super) fn control(&self, index: usize) -> Option<Control> {
        self.call(index).map(|_| Control::Patch)
    }

    pub(super) fn retain_visible(&mut self, layout: &Layout) {
        if self.open.is_empty() {
            return;
        }
        self.open.retain(|id, _| {
            layout.sections.iter().enumerate().any(|(i, section)| {
                !layout.folded(i)
                    && (section.start..section.start + section.count)
                        .any(|block| self.calls.get(&block) == Some(id))
            })
        });
    }
}

/// The program that this Chat belongs to.
fn origin(mode: &crate::Mode) -> Option<Origin> {
    let crate::Mode::Chat(crate::Projection::Events { target, .. }) = mode else {
        return None;
    };
    Origin::new(target.as_ref()?)
}

impl Client {
    /// Read the changes of an edit that is on screen now. One task reads all
    /// that a redraw asks for, because each look goes through the transcript.
    pub(super) fn want_patch(&mut self, row: usize, cx: &mut Context<Self>) {
        let origin = origin(&self.mode);
        let view = &mut self.conversation;
        if view.patches.calls.is_empty() {
            return;
        }
        let Row::Text { block, .. } = view.layout.row(row) else {
            return;
        };
        let Some((_, id)) = view.patches.call(block) else {
            return;
        };
        let id = id.clone();
        if !view.patches.want(&id, &view.blocks[block].text) || view.patches.reader.is_some() {
            return;
        }
        view.patches.reader = Some(cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |page, _| {
                    let patches = &mut page.conversation.patches;
                    let wanted: Vec<_> = patches.wanted.drain().collect();
                    if wanted.is_empty() {
                        patches.reader = None;
                    }
                    Some((patches.source.clone()?, wanted)).filter(|next| !next.1.is_empty())
                });
                let Ok(Some((session, wanted))) = next else {
                    return;
                };
                let (ids, texts): (Vec<_>, Vec<_>) = wanted.into_iter().unzip();
                let (ids, found) = cx
                    .background_spawn(async move {
                        let found = edits::read(origin, &session, &ids).await;
                        (ids, found)
                    })
                    .await;
                let _ = this.update(cx, |page, cx| {
                    let view = &mut page.conversation;
                    let mut shows = false;
                    for ((id, text), result) in ids.into_iter().zip(texts).zip(found) {
                        shows |= view.patches.found(id, text, result);
                    }
                    if shows {
                        view.remeasure();
                        cx.notify();
                    }
                });
            }
        }));
    }
}

impl ChatView {
    pub(super) fn edit_calls(&mut self, source: Option<String>, calls: HashMap<usize, String>) {
        if self.patches.source != source {
            self.patches = Patches::default();
        }
        self.patches.source = source;
        self.patches.calls = calls;
        self.patches.retain_visible(&self.layout);
    }

    pub(super) fn toggle_patch(
        &mut self,
        index: usize,
        mode: &crate::Mode,
        cx: &mut Context<Client>,
    ) {
        let Some((session, id)) = self.patches.call(index) else {
            return;
        };
        let session = session.clone();
        let id = id.clone();
        let origin = origin(mode);
        self.rows.pause_following_tail();
        let open = self.patches.open.remove(&id).is_none();
        self.patches.chosen.insert(id.clone(), open);
        if open {
            let call = id.clone();
            // Folding drops the task as well as any displayed text.
            let task = cx.spawn(async move |this, cx| {
                let key = call.clone();
                let result = cx
                    .background_spawn(
                        async move { edits::read(origin, &session, &[call]).await.pop() },
                    )
                    .await;
                let _ = this.update(cx, |page, cx| {
                    let view = &mut page.conversation;
                    if let Some(open) = view.patches.open.get_mut(&key) {
                        open.result = result;
                        // The list follows the end again while a short text is there.
                        view.rows.pause_following_tail();
                        view.remeasure();
                        cx.notify();
                    }
                });
            });
            self.patches.open.insert(
                id,
                Open {
                    _reader: task,
                    result: None,
                },
            );
        }
        self.remeasure();
        cx.notify();
    }

    pub(super) fn edit_row(
        &self,
        row: usize,
        index: usize,
        line: Stateful<Div>,
        cx: &Context<Client>,
    ) -> AnyElement {
        let Some((_, id)) = self.patches.call(index) else {
            return line.into_any_element();
        };
        let open = self.patches.open.get(id);
        let id = id.clone();
        let prefs = cx.global::<Preferences>();
        let ui = prefs.colors().ui();
        let action = if open.is_some() {
            tr("Hide changes")
        } else {
            tr("Show changes")
        };
        let source = self.layout.clone();
        let line = line
            .role(gpui::Role::Button)
            .aria_label(format!("{action}: {}", self.blocks[index].text))
            .aria_expanded(open.is_some())
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(crate::tabs::tip(action))
            .on_click(cx.listener(move |page, _, w, cx| {
                let view = &page.conversation;
                if view.patches.calls.get(&index) == Some(&id)
                    && view.selection.as_ref().is_none_or(|s| s.anchor == s.head)
                {
                    page.press_control(&source, row, Control::Patch, w, cx);
                }
            }));
        let line = self.control(line, row, Control::Patch, cx);
        let Some(open) = open else {
            return line.into_any_element();
        };
        let body = div()
            .id(("patch", row))
            .w_full()
            .px_3()
            .py_1()
            .font(crate::fonts::Face::Terminal.font(prefs))
            .whitespace_normal()
            .line_height(crate::theme::terminal_text(cx) + px(5.))
            .text_size(crate::theme::terminal_text(cx))
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text));
        let body = match &open.result {
            None => body.child(crate::speech::text(tr("Loading…"))),
            Some(Err(reason)) => body.child(crate::speech::news(tr(reason))),
            Some(Ok(patch)) => body
                .children(patch.lines.iter().map(|line| patch_line(line)))
                .when(patch.cut, |s| {
                    s.child(crate::speech::text(tr("Patch truncated.")))
                }),
        };
        div().w_full().child(line).child(body).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_plugin::{ActivityState, Block, Section, SectionKind};

    #[test]
    fn tab_reaches_available_changes_and_returns_to_the_group_header() {
        use super::super::{Cursor, buttons::next};

        let mut patches = Patches::default();
        for index in [0, 2, 3] {
            patches.calls.insert(index, format!("call-{index}"));
        }
        assert_eq!(patches.control(0), None);
        patches.source = Some("session".into());
        let rows = ["Edit", "Read", "MultiEdit", "Write"];
        let mut controls = vec![(0, Control::Fold), (0, Control::Copy)];
        controls.extend((0..rows.len()).filter_map(|i| patches.control(i).map(|c| (i + 1, c))));
        let mut cursor = Cursor {
            row: 0,
            control: Some(Control::Copy),
        };
        for name in ["Edit", "MultiEdit", "Write"] {
            cursor = next(&controls, cursor, false).unwrap();
            assert_eq!(cursor.control, Some(Control::Patch));
            assert_eq!(rows[cursor.row - 1], name);
        }
        let header = next(&controls, cursor, false).unwrap();
        assert_eq!(header.control, Some(Control::Fold));
        assert_eq!(next(&controls, header, true), Some(cursor));
    }

    #[test]
    fn short_changes_show_at_once_and_a_choice_stays() {
        let patch = |lines: usize| {
            Ok(patch::Patch {
                lines: vec!["+one".into(); lines],
                cut: false,
            })
        };
        let mut patches = Patches::default();
        assert!(patches.want("a", "Edit"));
        assert!(patches.found("a".into(), "Edit".into(), patch(SHORT_EDIT)));
        assert!(!patches.want("a", "Edit"));
        assert!(!patches.found("b".into(), "Edit".into(), patch(SHORT_EDIT + 1)));
        assert!(!patches.want("b", "Edit"));
        // A call that still ran gets another look at its end.
        assert!(!patches.found("c".into(), "Edit".into(), Err("none")));
        assert!(!patches.want("c", "Edit"));
        assert!(patches.want("c", "Edit +1"));

        patches.open.clear();
        patches.chosen = HashMap::from([("a".into(), false), ("b".into(), true)]);
        patches.folded.clear();
        assert!(!patches.want("a", "Edit"));
        assert!(patches.want("b", "Edit"));
        assert!(patches.found("b".into(), "Edit".into(), patch(SHORT_EDIT + 1)));
    }

    #[test]
    fn a_group_with_an_edit_opens_unless_the_user_folded_it() {
        let block = |text: &str| Block {
            text: text.into(),
            style: "code".into(),
            links: vec![],
        };
        let section = |count| Section {
            id: "work-1".into(),
            title: "Work".into(),
            kind: SectionKind::Activity {
                state: ActivityState::Finished,
            },
            start: 0,
            count,
        };
        let edits = HashMap::from([(1, "edit".to_owned())]);
        let show = |before: &Layout, count: usize| {
            let blocks: Vec<_> = ["Read", "Edit"][..count].iter().map(|t| block(t)).collect();
            let mut layout = before.project(&blocks, &blocks, vec![section(count)], vec![]);
            layout.open_edits(&edits, count);
            layout
        };
        let read = show(&Layout::default(), 1);
        assert!(read.folded(0));
        let mut edited = show(&read, 2);
        assert!(!edited.folded(0));
        edited.toggle(0, 2);
        assert!(show(&edited, 2).folded(0));
    }

    #[test]
    fn claude_chat_folding_a_group_discards_the_displayed_patch() {
        let blocks = [Block {
            text: "Edit".into(),
            style: "code".into(),
            links: vec![],
        }];
        let section = Section {
            id: "work-1".into(),
            title: "Edit".into(),
            kind: SectionKind::Activity {
                state: ActivityState::Finished,
            },
            start: 0,
            count: 1,
        };
        let mut layout = Layout::default().project(&[], &blocks, vec![section], vec![]);
        layout.toggle(0, 1);
        let mut patches = Patches::default();
        patches.calls.insert(0, "edit".into());
        patches.open.insert(
            "edit".into(),
            Open {
                _reader: Task::ready(()),
                result: Some(Ok(patch::Patch {
                    lines: vec!["+one".into()],
                    cut: false,
                })),
            },
        );
        patches.retain_visible(&layout);
        assert!(patches.open.contains_key("edit"));
        layout.toggle(0, 1);
        patches.retain_visible(&layout);
        assert!(patches.open.is_empty());
    }
}
