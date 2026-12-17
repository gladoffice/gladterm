//! Draft a new configuration without running the highlighted program.
mod install;
use super::{
    Panel, Tabs,
    plugins::{self, Kind},
};
use crate::i18n::tr;
use gpui::{Context, Div, FontWeight, Role, ScrollHandle, Window, div, prelude::*, px, rgb};
use std::path::Path;

pub(super) struct Picker {
    files: Vec<(Kind, String)>,

    cursor: usize,
    scroll: ScrollHandle,
    notice: Option<String>,
    preview: Option<Box<install::Preview>>,
    inspect: Option<gpui::Task<()>>,
}

pub(super) fn button(ui: crate::theme::UiColors, label: &'static str) -> gpui::Stateful<Div> {
    control(ui, label).aria_label(tr(label)).child(tr(label))
}

fn control(ui: crate::theme::UiColors, label: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(label)
        .role(Role::Button)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(ui.control))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(ui.hover)))
}

impl Picker {
    pub(super) fn can_navigate(&self) -> bool {
        self.preview.is_none() && self.inspect.is_none()
    }

    fn new(files: anyhow::Result<Vec<(Kind, String)>>, local: bool) -> Self {
        let (files, notice) = match files {
            Ok(files) if local => (files, None),
            Ok(_) => (vec![], Some(tr("Requires a local launcher").to_owned())),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        Self {
            files,
            cursor: 0,
            notice,
            preview: None,
            inspect: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn render(&self, card: Div, _id: u64, cx: &Context<Tabs>) -> Div {
        if let Some(preview) = &self.preview {
            return preview.render(card, cx);
        }
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div()
            .id("plugin-list")
            .min_h_0()
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (i, (_, file)) in self.files.iter().enumerate() {
            let name = Path::new(file)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            rows = rows.child(
                div()
                    .id(("adapter", i))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == self.cursor, |s| s.bg(rgb(ui.control)))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Plugins(picker)) = &mut tabs.panel {
                            picker.cursor = i;
                            cx.notify();
                        }
                    }))
                    .child(name),
            );
        }
        let note = self.notice.as_deref().unwrap_or_else(|| {
            tr("Opens a new tab. Only run adapters you trust with your user permissions.")
        });
        let card = card.py_4().gap_2();
        card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(21.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Plugins")),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(px(14.))
                        .child(
                            button(ui, "Install / update…")
                                .text_color(rgb(ui.link))
                                .on_click(
                                    cx.listener(|tabs, _, w, cx| tabs.choose_plugin(false, w, cx)),
                                ),
                        )
                        .child(button(ui, "Paste path").on_click(
                            cx.listener(|tabs, _, w, cx| tabs.choose_plugin(true, w, cx)),
                        ))
                        .child(Tabs::panel_close(cx)),
                ),
        )
        .child(rows)
        .children(crate::scrollbar::vertical(&self.scroll, cx))
        .child(
            div()
                .text_size(px(14.))
                .text_color(rgb(ui.muted))
                .child(note.to_owned()),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .justify_end()
                .child(
                    button(ui, "Cancel").on_click(cx.listener(|tabs, _, w, cx| tabs.show(w, cx))),
                )
                .when(!self.files.is_empty(), |bar| {
                    bar.child(
                        button(ui, "Open Chat tab")
                            .bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .on_click(cx.listener(|tabs, _, w, cx| tabs.launch_adapter(w, cx))),
                    )
                }),
        )
    }
}

impl Tabs {
    pub(super) fn pick_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.present(Panel::Busy, window, cx);
        let page = self.terminal().1.read(cx);
        let local = self.launchers.is_some() && page.route.host().is_none();
        let files = cx.background_spawn(async { plugins::installed() });
        cx.spawn_in(window, async move |this, cx| {
            let picker = Picker::new(files.await, local);
            let _ = this.update_in(cx, |this, w, cx| {
                this.finish_pending(Some(Panel::Plugins(picker)), w, cx)
            });
        })
        .detach();
    }

    fn launch_adapter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Plugins(p)) = &self.panel else {
            return;
        };
        let Some((_, file)) = p.files.get(p.cursor) else {
            return;
        };
        self.connect(None, super::Placement::Chat(file.clone()), w, cx);
    }

    pub(super) fn plugin_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Plugins(p)) = &mut self.panel else {
            return;
        };
        if p.preview.is_some() {
            match key {
                "y" => return self.confirm_install(window, cx),
                "backspace" => {
                    p.preview = None;
                    cx.notify();
                }
                _ => {}
            }
            return;
        }
        let last = p.files.len().saturating_sub(1);
        match key {
            "p" | "i" => return self.choose_plugin(key == "p", window, cx),
            "up" => p.cursor = p.cursor.saturating_sub(1),
            "down" => p.cursor = (p.cursor + 1).min(last),
            "home" => p.cursor = 0,
            "end" => p.cursor = last,

            "enter" => return self.launch_adapter(window, cx),

            _ => return,
        }
        if !p.files.is_empty() {
            p.scroll.scroll_to_item(p.cursor);
        }
        cx.notify();
    }
}
