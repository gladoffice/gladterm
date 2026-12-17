//! Draft a new configuration without running the highlighted program.
mod install;
use super::{
    Mode, Panel, Tabs,
    plugins::{self, Kind, Selection},
};
use crate::i18n::{msg, tr};
use gpui::{Context, Div, FontWeight, Role, ScrollHandle, Window, div, prelude::*, px, rgb};
use std::path::Path;

pub(super) struct Picker {
    files: Vec<(Kind, String)>,
    choice: Selection,
    event_label: Option<(String, &'static str)>,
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

    fn new(
        choice: Selection,
        event_label: Option<(String, &'static str)>,
        files: anyhow::Result<Vec<(Kind, String)>>,
        local: bool,
    ) -> Self {
        let (mut files, error) = match files {
            Ok(files) => (files, None),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        // A launch adapter needs the log of its own PTY, never the active grid.
        files.retain(|(kind, name)| {
            *kind != Kind::Adapter || (local && name.ends_with(".chat.lua"))
        });
        files.insert(0, (Kind::Builtin, "builtin".into()));
        files.insert(1, (Kind::Auto, "auto".into()));
        if event_label.is_some() {
            files.insert(1, (Kind::Events, "events".into()));
        }
        // Explicit --plugin and --rules paths can live outside the catalog.
        if !files
            .iter()
            .any(|(k, f)| *k != Kind::Rules && f == &choice.plugin)
        {
            let kind = if choice.plugin.ends_with(".lua") {
                Kind::Lua
            } else {
                Kind::Program
            };
            files.push((kind, choice.plugin.clone()));
        }
        for rule in &choice.rules {
            if !files.iter().any(|(k, f)| *k == Kind::Rules && f == rule) {
                files.push((Kind::Rules, rule.clone()));
            }
        }
        let cursor = files
            .iter()
            .position(|(k, f)| *k != Kind::Rules && f == &choice.plugin)
            .unwrap();
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(cursor);
        Self {
            files,
            event_label,
            choice,
            cursor,
            scroll,
            notice: error,
            preview: None,
            inspect: None,
        }
    }

    fn launch(&self) -> bool {
        self.files
            .iter()
            .any(|(kind, file)| *kind == Kind::Adapter && file == &self.choice.plugin)
    }

    fn toggle(&mut self, index: usize) {
        self.notice = None;
        self.cursor = index;
        let (kind, file) = &self.files[index];
        if *kind != Kind::Rules {
            self.choice.plugin.clone_from(file);
        } else if self.choice.rules.contains(file) {
            self.choice.rules.retain(|p| p != file);
        } else {
            self.choice.rules.push(file.clone());
        }
    }

    pub(super) fn render(&self, card: Div, id: u64, cx: &Context<Tabs>) -> Div {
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
        for (i, (kind, file)) in self.files.iter().enumerate() {
            let name = if *kind == Kind::Builtin {
                "Rust Lens"
            } else if *kind == Kind::Auto {
                tr("Match foreground app")
            } else if *kind == Kind::Events {
                tr("Session events")
            } else {
                Path::new(file)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(file)
            };
            let chosen = if *kind == Kind::Rules {
                self.choice.rules.contains(file)
            } else {
                file == &self.choice.plugin
            };
            let mut color = ui.link;
            let state = if *kind == Kind::Rules {
                match self.choice.rules.iter().position(|f| f == file) {
                    Some(i) => msg("On  ·  {}", &[&(i + 1)]),
                    None => {
                        color = ui.muted;
                        tr("Off").into()
                    }
                }
            } else if file == &self.choice.plugin {
                tr("Selected").into()
            } else if *kind == Kind::Adapter {
                tr("New Chat tab").into()
            } else {
                String::new()
            };
            rows = rows.child(
                div()
                    .id(("plugin", i))
                    .role(if *kind == Kind::Rules {
                        Role::CheckBox
                    } else {
                        Role::RadioButton
                    })
                    .aria_label(name.to_owned())
                    .aria_description(tr(kind.label()))
                    .aria_toggled(chosen.into())
                    .when(i == self.cursor, |s| s.aria_active_descendant())
                    .flex()
                    .items_center()
                    .h(px(42.))
                    .px_3()
                    .gap_3()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == self.cursor, |s| s.bg(rgb(ui.selected)))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Plugins(picker)) = &mut tabs.panel {
                            picker.toggle(i);
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .w(px(76.))
                            .text_size(px(13.))
                            .text_color(rgb(ui.muted))
                            .child(tr(kind.label())),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(name.to_owned()))
                    .child(div().text_size(px(13.)).text_color(rgb(color)).child(state)),
            );
        }
        let note = if self.inspect.is_some() {
            tr("Choose a local Lua or JSON file. Press Esc to cancel.")
        } else if let Some(error) = &self.notice {
            error.as_str()
        } else if self.launch() {
            tr("Opens a new tab. Only run adapters you trust with your user permissions.")
        } else if self.choice.plugin == "events" {
            self.event_label.as_ref().unwrap().1
        } else if self.choice.plugin == "auto" {
            tr("Uses installed NAME.auto.lua, Codex, Claude Code or Rust Lens.")
        } else if self.choice.plugin == "builtin" {
            tr("To update a plugin, choose a local file with the same name.")
        } else if self.choice.plugin.ends_with(".lua") {
            tr("Lua receives the screen and drafts you choose to transform.")
        } else {
            tr("Only apply trusted programs. They run with your full permissions.")
        };
        let (kind, file) = &self.files[self.cursor];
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
                        .child(tr("Reader plugins")),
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
        .child(
            div()
                .text_size(px(14.))
                .text_color(rgb(ui.muted))
                .child(msg(
                    "PTY {}   ·   Choose a Reader and toggle rules for this tab.",
                    &[&id],
                )),
        )
        .child(rows)
        .child(
            div()
                .flex_none()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(rgb(ui.muted))
                .child(div().truncate().child(if *kind == Kind::Builtin {
                    tr("Rust Lens   ·   Runs inside GladTerm").into()
                } else if *kind == Kind::Auto {
                    tr("Match when opening Reader   ·   F5 to check again").into()
                } else if *kind == Kind::Events {
                    self.event_label.as_ref().unwrap().0.clone()
                } else {
                    file.clone()
                }))
                .child(
                    div()
                        .id("plugin-notice")
                        .max_h(px(36.))
                        .overflow_y_scroll()
                        .text_color(rgb(ui.warning))
                        .child(note.to_owned()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap_3()
                .items_center()
                .child(
                    button(ui, "Disable")
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.apply_plugins(false, w, cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(rgb(ui.muted))
                        .child(tr("Up/Down   Move    Space   Select")),
                )
                .child(
                    button(ui, "Cancel").on_click(cx.listener(|tabs, _, w, cx| tabs.show(w, cx))),
                )
                .child(
                    button(
                        ui,
                        if self.launch() {
                            "Open Chat tab"
                        } else {
                            "Apply"
                        },
                    )
                    .bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .hover(|s| s.bg(rgb(ui.accent_hover)))
                    .on_click(cx.listener(|tabs, _, w, cx| tabs.apply_plugins(true, w, cx))),
                ),
        )
    }
}

impl Tabs {
    pub(super) fn pick_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.present(Panel::Busy, window, cx);
        let page = self.terminal().1.read(cx);
        let choice = page.plugins.clone().unwrap_or_default();
        let event_label = page.feed.as_ref().map(|feed| {
            let note = if page.observe || page.view.watching() {
                "Read-only. Reattach with control to send messages."
            } else if page.chat.as_ref().is_some_and(|c| c.harness.is_acp()) {
                "ACP · Send messages and review tool requests in Chat. F6 opens diagnostics."
            } else if page.chat.is_some() {
                "Check input status in Chat. F6 opens the original terminal for permissions."
            } else {
                "Local events. Use F6 for terminal input and permissions."
            };
            (
                format!(
                    "{}  ·  {}",
                    feed.plugin,
                    feed.local_path()
                        .map_or_else(|| "SSH".to_owned(), |path| path.display().to_string())
                ),
                tr(note),
            )
        });
        let local = self.launchers.is_some() && page.route.host().is_none();
        let files = cx.background_spawn(async { plugins::installed() });
        cx.spawn_in(window, async move |this, cx| {
            let picker = Picker::new(choice, event_label, files.await, local);
            let _ = this.update_in(cx, |this, w, cx| {
                this.finish_pending(Some(Panel::Plugins(picker)), w, cx)
            });
        })
        .detach();
    }

    fn apply_plugins(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Plugins(picker)) = self.panel.take() else {
            return;
        };
        if enabled && picker.launch() {
            return self.connect(
                None,
                super::Placement::Chat(picker.choice.plugin),
                window,
                cx,
            );
        }
        self.terminal().1.update(cx, |page, cx| {
            if matches!(page.mode, Mode::Disconnected) {
                return;
            }
            page.plugins = enabled.then_some(picker.choice);
            if enabled {
                page.switch(Mode::Sleeping, window, cx);
            } else {
                page.terminal(window, cx);
            }
        });
        self.show(window, cx);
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
        let last = p.files.len() - 1;
        match key {
            "p" | "i" => return self.choose_plugin(key == "p", window, cx),
            "up" => p.cursor = p.cursor.saturating_sub(1),
            "down" => p.cursor = (p.cursor + 1).min(last),
            "home" => p.cursor = 0,
            "end" => p.cursor = last,
            "space" => p.toggle(p.cursor),
            "enter" => return self.apply_plugins(true, window, cx),
            "delete" => return self.apply_plugins(false, window, cx),
            _ => return,
        }
        p.scroll.scroll_to_item(p.cursor);
        cx.notify();
    }
}
