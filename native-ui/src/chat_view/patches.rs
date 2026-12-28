use super::{ChatView, Client, Layout, form::patch_line, tr};
use crate::{platform::transcript::patch, theme::Preferences};
use gpui::{AnyElement, Context, Div, Stateful, Task, div, prelude::*, px, rgb};
use std::collections::HashMap;

struct Open {
    _reader: Task<()>,
    result: Option<Result<patch::Patch, &'static str>>,
}

#[derive(Default)]
pub(super) struct Patches {
    source: Option<String>,
    calls: HashMap<usize, String>,
    open: HashMap<String, Open>,
}

impl Patches {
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

impl ChatView {
    pub(crate) fn edit_calls(&mut self, source: Option<String>, calls: HashMap<usize, String>) {
        if self.patches.source != source {
            self.patches.open.clear();
        }
        self.patches.source = source;
        self.patches.calls = calls;
        self.patches.retain_visible(&self.layout);
    }

    fn toggle_patch(&mut self, group: Option<u32>, id: String, cx: &mut Context<Client>) {
        let Some(session) = self.patches.source.clone() else {
            return;
        };
        self.rows.pause_following_tail();
        if self.patches.open.remove(&id).is_none() {
            let call = id.clone();
            // Folding drops the task as well as any displayed text.
            let task = cx.spawn(async move |this, cx| {
                let key = call.clone();
                let result = cx
                    .background_spawn(async move { patch::read(group, &session, &call) })
                    .await;
                let _ = this.update(cx, |page, cx| {
                    let view = &mut page.conversation;
                    if let Some(open) = view.patches.open.get_mut(&key) {
                        open.result = Some(result);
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
        index: usize,
        line: Stateful<Div>,
        cx: &Context<Client>,
    ) -> AnyElement {
        let Some(id) = self
            .patches
            .calls
            .get(&index)
            .filter(|_| self.patches.source.is_some())
        else {
            return line.into_any_element();
        };
        let open = self.patches.open.get(id);
        let id = id.clone();
        let prefs = cx.global::<Preferences>();
        let ui = prefs.colors().ui();
        let line = line
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(crate::tabs::tip(if open.is_some() {
                tr("Hide changes")
            } else {
                tr("Show changes")
            }))
            .on_click(cx.listener(move |page, _, _, cx| {
                let group = match &page.mode {
                    crate::Mode::Chat(crate::Projection::Events { target, .. }) => target
                        .as_ref()
                        .filter(|t| t.program == "claude")
                        .map(|t| t.group),
                    _ => None,
                };
                let view = &mut page.conversation;
                if view.patches.calls.get(&index) == Some(&id)
                    && view.selection.as_ref().is_none_or(|s| s.anchor == s.head)
                {
                    view.toggle_patch(group, id.clone(), cx);
                }
            }));
        let Some(open) = open else {
            return line.into_any_element();
        };
        let body = div()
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
            None => body.child(tr("Loading…")),
            Some(Err(reason)) => body.child(tr(reason)),
            Some(Ok(patch)) => body
                .children(patch.lines.iter().map(|line| patch_line(line)))
                .when(patch.cut, |s| s.child(tr("Patch truncated."))),
        };
        div().w_full().child(line).child(body).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_plugin::{ActivityState, Block, Section, SectionKind};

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
