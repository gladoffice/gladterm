//! Draft a new configuration without running the highlighted program.
use super::{
    Mode, Panel, Tabs,
    plugins::{self, Kind, Selection},
};
use gpui::{Context, Div, FontWeight, ScrollHandle, Window, div, prelude::*, px, rgb};
use std::path::Path;

pub(super) struct Picker {
    files: Vec<(Kind, String)>,
    choice: Selection,
    event_label: Option<String>,
    cursor: usize,
    scroll: ScrollHandle,
    error: Option<String>,
}

impl Picker {
    fn new(
        choice: Selection,
        event_label: Option<String>,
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
            error,
        }
    }

    fn launch(&self) -> bool {
        self.files
            .iter()
            .any(|(kind, file)| *kind == Kind::Adapter && file == &self.choice.plugin)
    }

    fn toggle(&mut self, index: usize) {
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
                "Match foreground app"
            } else if *kind == Kind::Events {
                "Session events"
            } else {
                Path::new(file)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(file)
            };
            let state = if *kind == Kind::Rules {
                match self.choice.rules.iter().position(|f| f == file) {
                    Some(i) => format!("On  ·  {}", i + 1),
                    None => "Off".into(),
                }
            } else if file == &self.choice.plugin {
                "Selected".into()
            } else if *kind == Kind::Adapter {
                "New Chat tab".into()
            } else {
                String::new()
            };
            rows = rows.child(
                div()
                    .id(("plugin", i))
                    .flex()
                    .items_center()
                    .h(px(42.))
                    .px_3()
                    .gap_3()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == self.cursor, |s| s.bg(rgb(0x293d54)))
                    .hover(|s| s.bg(rgb(0x314861)))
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
                            .text_color(rgb(0xa6b8cf))
                            .child(kind.label()),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(name.to_owned()))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(if state == "Off" { 0x9eb3ce } else { crate::SKY }))
                            .child(state),
                    ),
            );
        }
        let button = |label: &'static str| {
            div()
                .id(label)
                .px_3()
                .py_1()
                .rounded_md()
                .bg(rgb(0x24364b))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x304962)))
                .child(label)
        };
        let note = if let Some(error) = &self.error {
            error.as_str()
        } else if self.launch() {
            "Opens a new tab. Only run adapters you trust with your user permissions."
        } else if self.choice.plugin == "events" {
            "Read-only local file. Use F6 for input and permissions."
        } else if self.choice.plugin == "auto" {
            "Uses installed NAME.auto.lua, Codex, Claude Code or Rust Lens."
        } else if self.choice.plugin == "builtin" {
            "Install local files with ./gladterm plugin install FILE"
        } else if self.choice.plugin.ends_with(".lua") {
            "Lua receives the screen and drafts you choose to transform."
        } else {
            "Only apply trusted programs. They run with your full permissions."
        };
        let (kind, file) = &self.files[self.cursor];
        card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(21.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Reader plugins"),
                )
                .child(
                    div()
                        .text_color(rgb(0xa6b8cf))
                        .child(format!("PTY {id}   ·   This tab only")),
                ),
        )
        .child(
            div()
                .text_size(px(14.))
                .text_color(rgb(0xa6b8cf))
                .child("Choose one Reader and toggle rules in the order you want."),
        )
        .child(rows)
        .child(
            div()
                .flex_none()
                .text_size(px(13.))
                .text_color(rgb(0xa6b8cf))
                .child(div().truncate().child(if *kind == Kind::Builtin {
                    "Rust Lens   ·   Runs inside GladTerm".into()
                } else if *kind == Kind::Auto {
                    "Match when opening Reader   ·   F5 to check again".into()
                } else if *kind == Kind::Events {
                    self.event_label.clone().unwrap()
                } else {
                    file.clone()
                }))
                .child(div().text_color(rgb(0xffd69a)).child(note.to_owned())),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap_3()
                .items_center()
                .child(
                    button("Disable")
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.apply_plugins(false, w, cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(rgb(0xa6b8cf))
                        .child("↑ ↓   Move    Space   Select"),
                )
                .child(button("Cancel").on_click(cx.listener(|tabs, _, w, cx| tabs.show(w, cx))))
                .child(
                    button(if self.launch() {
                        "Open Chat tab"
                    } else {
                        "Apply"
                    })
                    .bg(rgb(crate::SKY))
                    .text_color(rgb(0x082439))
                    .hover(|s| s.bg(rgb(0x7dd3fc)))
                    .on_click(cx.listener(|tabs, _, w, cx| tabs.apply_plugins(true, w, cx))),
                ),
        )
    }
}

impl Tabs {
    pub(super) fn pick_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.present(Panel::Busy, window, cx);
        let page = self.pages[self.current].1.read(cx);
        let choice = page.plugins.clone().unwrap_or_default();
        let event_label = page
            .feed
            .as_ref()
            .map(|feed| format!("{}  ·  {}", feed.plugin, feed.path.display()));
        let local = self.launchers.is_some();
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
        self.pages[self.current].1.update(cx, |page, cx| {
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
        let last = p.files.len() - 1;
        match key {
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
