//! Draft a new configuration without running the highlighted program.
mod install;
use super::{
    plugins::{self, Kind},
    settings_window::SettingsWindow,
};
use crate::i18n::tr;
use gpui::{Context, Div, FontWeight, ScrollHandle, Window, div, prelude::*, rgb};
use std::path::Path;

pub(super) struct Picker {
    pub(super) files: Vec<(Kind, String)>,

    cursor: usize,
    scroll: ScrollHandle,
    notice: Option<String>,
    preview: Option<Box<install::Preview>>,
    inspect: Option<gpui::Task<()>>,
}

pub(super) fn button(ui: crate::theme::UiColors, label: &'static str) -> gpui::Stateful<Div> {
    action(ui, label, false)
}

pub(super) fn action(
    ui: crate::theme::UiColors,
    label: &'static str,
    primary: bool,
) -> gpui::Stateful<Div> {
    crate::button::colors(frame(label, tr(label)), ui, primary).child(tr(label))
}

pub(super) fn control(
    ui: crate::theme::UiColors,
    id: &'static str,
    label: impl Into<gpui::SharedString>,
) -> gpui::Stateful<Div> {
    crate::button::colors(frame(id, label), ui, false)
}

pub(super) fn frame(id: &'static str, label: impl Into<gpui::SharedString>) -> gpui::Stateful<Div> {
    crate::button::button(id, label).px_3().py_1().rounded_md()
}

/// A click leaves the keyboard where it was.
pub(super) fn page_button(
    ui: crate::theme::UiColors,
    label: &'static str,
    primary: bool,
) -> gpui::Stateful<Div> {
    action(ui, label, primary).on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
}

impl Picker {
    pub(super) fn select(&mut self, i: usize) {
        self.cursor = i;
        self.scroll.scroll_to_item(i);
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

    pub(super) fn render(&self, card: Div, cx: &Context<SettingsWindow>) -> Div {
        if let Some(preview) = &self.preview {
            return preview.render(card, cx);
        }
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div()
            .id("plugin-list")
            .map(crate::tabs::settings_window::scroll_gutter)
            .min_h_0()
            .flex_1()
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
                    .role(gpui::Role::ListBoxOption)
                    .aria_label(name.clone())
                    .aria_selected(i == self.cursor)
                    .when(i == self.cursor, |s| s.aria_active_descendant())
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == self.cursor, |s| s.bg(rgb(ui.control)))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(picker) = &mut tabs.plugins {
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
                        .text_size(crate::theme::ui_text(cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Plugins")),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(crate::theme::ui_text(cx))
                        .child(
                            page_button(ui, "Install / update…", false)
                                .text_color(rgb(ui.link))
                                .on_click(
                                    cx.listener(|tabs, _, w, cx| tabs.choose_plugin(false, w, cx)),
                                ),
                        )
                        .child(page_button(ui, "Paste path", false).on_click(
                            cx.listener(|tabs, _, w, cx| tabs.choose_plugin(true, w, cx)),
                        )),
                ),
        )
        .child(rows)
        .children(crate::scrollbar::vertical(&self.scroll, cx))
        .child(
            div()
                .text_size(crate::theme::ui_text(cx))
                .text_color(rgb(ui.muted))
                .child(note.to_owned()),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .justify_end()
                .child(
                    page_button(ui, "Cancel", false)
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.close(w, cx))),
                )
                .when(!self.files.is_empty(), |bar| {
                    bar.child(
                        page_button(ui, "Open Chat tab", false)
                            .bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .on_click(cx.listener(|tabs, _, w, cx| tabs.launch_adapter(w, cx))),
                    )
                }),
        )
    }
}

impl SettingsWindow {
    pub(super) fn open_plugins_folder(&mut self, cx: &mut Context<Self>) {
        let result = crate::plugin_paths::directory().and_then(|path| {
            std::fs::create_dir_all(&path)?;
            cx.open_with_system(&path);
            Ok(())
        });
        if let Err(e) = result
            && let Some(p) = self.plugins.as_mut()
        {
            p.notice = Some(e.to_string());
            cx.notify();
        }
    }

    pub(super) fn pick_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files = cx.background_spawn(async { plugins::installed() });
        self.plugin_load = Some(cx.spawn_in(window, async move |this, cx| {
            let files = files.await;
            let _ = this.update_in(cx, |this, _, cx| {
                // This starts while drawing, which must not read the tabs.
                this.plugins = Some(Picker::new(files, this.local(cx)));
                cx.notify();
            });
        }));
    }

    fn launch_adapter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.plugins else {
            return;
        };
        let Some((_, file)) = p.files.get(p.cursor) else {
            return;
        };
        if !self.local(cx) {
            self.plugins.as_mut().unwrap().notice = Some(tr("Requires a local launcher").into());
            cx.notify();
            return;
        }
        let placement = super::Placement::Chat(file.clone());
        self.workspace(w, cx, |tabs, w, cx| tabs.connect(None, placement, w, cx));
    }

    pub(super) fn plugin_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &mut self.plugins else {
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
