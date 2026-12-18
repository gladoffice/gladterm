//! Commands, shortcut recording and contextual help use the same search field.
use super::{Panel, Tabs, settings_window::SettingsWindow};
use crate::chat_view::Draft;
use crate::i18n::{msg, tr};
use anyhow::{Context as _, Result, ensure};
use gladterm_control::{Action as Cmd, Spec};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    OperatingSystem, Role, ScrollHandle, Subscription, Window, div, prelude::*, px, rgb,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{ErrorKind, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

// Keep the file's entries verbatim so a save never drops one GladTerm cannot use.
type Entries = BTreeMap<String, serde_json::Value>;

pub(super) struct Bindings {
    index: HashMap<Modifiers, HashMap<String, Cmd>>,
    labels: HashMap<Cmd, String>,
    entries: Entries,
    os: OperatingSystem,
    error: Option<String>,
}

fn pretty(s: &str) -> String {
    let mut label = String::new();
    let mut rest = s;
    while let Some((modifier, key)) = rest.split_once('-').filter(|(m, _)| !m.is_empty()) {
        label.push_str(match modifier {
            "ctrl" => "Ctrl+",
            "alt" => "Alt+",
            "shift" => tr("Shift+"),
            "cmd" => "Cmd+",
            _ => "Super+",
        });
        rest = key;
    }
    label.push_str(&match rest {
        "pageup" => tr("PgUp").into(),
        "pagedown" => tr("PgDn").into(),
        "left" => tr("Left").into(),
        "right" => tr("Right").into(),
        "up" => tr("Up").into(),
        "down" => tr("Down").into(),
        "space" => tr("Space").into(),
        "insert" => "Ins".into(),
        "tab" => "Tab".into(),
        "home" => tr("HOME").into(),
        "end" => tr("END").into(),
        "enter" => tr("ENTER").into(),
        "backspace" => tr("BACKSPACE").into(),
        "delete" => tr("DELETE").into(),
        _ => rest.to_uppercase(),
    });
    label
}

impl Bindings {
    // Overrides claim their keys first. Defaults fill whatever is left.
    fn build(entries: Entries, os: OperatingSystem) -> Self {
        let mut keys = Self {
            index: HashMap::new(),
            labels: HashMap::new(),
            entries: Entries::new(),
            os,
            error: None,
        };
        let mut skipped: Vec<_> = entries
            .keys()
            .filter(|id| Cmd::named(id).is_none())
            .map(|id| msg("Unknown action {}.", &[id]))
            .collect();
        let mut custom = HashSet::new();
        for row in Cmd::ALL {
            let id = row.action.id();
            let Some(value) = entries.get(id) else {
                continue;
            };
            let claim = match value.as_str() {
                Some("") => Ok(()),
                Some(key) => keys
                    .check(row.action, key)
                    .map(|k| keys.insert(row.action, key, k)),
                None => Err(anyhow::anyhow!(msg("Invalid shortcut {}", &[value]))),
            };
            match claim {
                Ok(()) => {
                    custom.insert(row.action);
                }
                Err(e) => skipped.push(format!("{id}: {e}")),
            }
        }
        for row in Cmd::ALL.iter().filter(|r| !custom.contains(&r.action)) {
            for key in row.keys {
                let k = Keystroke::parse_with_os(key, os).unwrap();
                if keys.lookup(&k).is_none() {
                    keys.insert(row.action, key, k);
                }
            }
        }
        if !skipped.is_empty() {
            keys.error = Some(msg("Check keys.json. {}", &[&skipped.join("\n")]));
        }
        keys.entries = entries;
        keys
    }

    fn insert(&mut self, cmd: Cmd, key: &str, k: Keystroke) {
        self.index
            .entry(k.modifiers)
            .or_default()
            .insert(k.key, cmd);
        self.labels.entry(cmd).or_insert_with(|| key.to_owned());
    }

    fn check(&self, cmd: Cmd, key: &str) -> Result<Keystroke> {
        let k = Keystroke::parse_with_os(key, self.os)
            .map_err(|_| anyhow::anyhow!(msg("Invalid shortcut {}", &[&key])))?;
        let m = k.modifiers;
        ensure!(
            !k.key.is_empty()
                && (m.control || m.alt)
                && !m.platform
                && !m.function
                && !k.key.contains(char::is_control),
            tr("Use Ctrl or Alt with a key.")
        );
        ensure!(
            !(m.alt && !m.shift && matches!(k.key.as_bytes(), [b'1'..=b'9']))
                && !(k.key == "e" && m == Modifiers::control() | Modifiers::shift())
                && !matches!(k.key.as_str(), "escape" | "f5" | "f6"),
            tr("Reserved shortcut. Choose another combination.")
        );
        self.unassigned(cmd, key, &k)?;
        Ok(k)
    }

    fn unassigned(&self, cmd: Cmd, key: &str, k: &Keystroke) -> Result<()> {
        if let Some(other) = self.lookup(k).filter(|&other| other != cmd) {
            anyhow::bail!(msg(
                "{} is assigned to {}. Clear it there first.",
                &[&pretty(key), &tr(other.spec().title)],
            ));
        }
        Ok(())
    }

    fn path() -> Result<PathBuf> {
        Ok(crate::plugin_paths::config_dir()?.join("keys.json"))
    }

    fn read(os: OperatingSystem) -> Result<Self> {
        let entries = match fs::read(Self::path()?) {
            Ok(data) => serde_json::from_slice(&data).context(tr("Fix JSON in keys.json"))?,
            Err(e) if e.kind() == ErrorKind::NotFound => Entries::new(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self::build(entries, os))
    }

    pub(super) fn load(os: OperatingSystem) -> Self {
        let keys = Self::read(os).unwrap_or_else(|e| {
            let mut keys = Self::build(Entries::new(), os);
            keys.error = Some(msg("Check keys.json. {}", &[&format_args!("{e:#}")]));
            keys
        });
        if let Some(message) = &keys.error {
            eprintln!("{message}");
        }
        keys
    }

    pub(super) fn lookup(&self, k: &Keystroke) -> Option<Cmd> {
        self.index.get(&k.modifiers)?.get(&k.key).copied()
    }
    pub(super) fn label(&self, cmd: Cmd) -> String {
        pretty(self.labels.get(&cmd).map_or("", String::as_str))
    }

    fn change(&self, cmd: Cmd, shortcut: Option<String>) -> Result<Self> {
        let mut entries = self.entries.clone();
        if let Some(key) = shortcut {
            if !key.is_empty() {
                self.check(cmd, &key)?;
            }
            entries.insert(cmd.id().to_owned(), key.into());
        } else {
            for key in cmd.spec().keys {
                let k = Keystroke::parse_with_os(key, self.os).unwrap();
                self.unassigned(cmd, key, &k)?;
            }
            entries.remove(cmd.id());
        }
        Ok(Self::build(entries, self.os))
    }

    fn save(&mut self, cmd: Cmd, shortcut: Option<String>) -> Result<()> {
        // Apply this single change to disk so a second window keeps its edits.
        let mut updated = Self::read(self.os)
            .map_err(|e| anyhow::anyhow!(msg("Check keys.json. {}", &[&format_args!("{e:#}")])))?
            .change(cmd, shortcut)?;
        updated.error = None;
        self.persist(updated)
    }

    pub(super) fn save_source(&mut self, text: &str) -> Result<()> {
        let keys = Self::build(serde_json::from_str(text)?, self.os);
        if let Some(error) = keys.error {
            anyhow::bail!(error);
        }
        self.persist(keys)
    }

    pub(super) fn reset(&mut self) -> Result<()> {
        self.persist(Self::build(Entries::new(), self.os))
            .map_err(|e| anyhow::anyhow!(msg("Check keys.json. {}", &[&e])))
    }

    fn persist(&mut self, updated: Self) -> Result<()> {
        let path = Self::path()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut f = NamedTempFile::new_in(dir)?;
        f.write_all(&serde_json::to_vec_pretty(&updated.entries)?)?;
        f.persist(path)?;
        *self = updated;
        Ok(())
    }
}

const GUIDE: &[(&str, &str, &str)] = &[
    (
        "Chat mode",
        "F6",
        "Return to the same live terminal with F6. Shift+F6 sends F6 directly.",
    ),
    (
        "Reload",
        "F5",
        "Refresh the active adapter. On a disconnected tab F5 reconnects.",
    ),
    (
        "Jump to a tab",
        "Ctrl+Alt+1…9",
        "Select a tab by its position, starting at one.",
    ),
    (
        "Select text in a TUI",
        "Shift+drag",
        "Override application mouse tracking. Double-click a word or triple-click a line.",
    ),
    (
        "Edit an event draft",
        "Ctrl+Shift+E",
        "Open the local editor when an event source offers one.",
    ),
    (
        "Send a Chat message",
        "Enter",
        "Only when Send is enabled. Shift+Enter inserts a line break.",
    ),
    (
        "Draft history",
        "Ctrl+R / Ctrl+S",
        "Search or save drafts in this tab. Detaching removes the local history.",
    ),
    (
        "Switch hosts",
        "Sessions",
        "Use a trusted SSH profile. Each host owns its own processes and directories.",
    ),
    (
        "Return to a running command",
        "Sessions",
        "Close a pane to detach. Open its session again to continue.",
    ),
    (
        "Review an approval",
        "Inbox",
        "Check the original application before deciding. Notifications never approve a request.",
    ),
    (
        "Automate this window",
        "CLI",
        "Run gladterm cli list in a shell and gladterm actions to discover commands.",
    ),
];

#[derive(Clone, Copy)]
enum Row {
    Command(Cmd),
    Guide(usize),
    View(usize),
}

#[derive(Clone, Copy)]
enum ShortcutEdit {
    Record(Cmd),
    ResetAll,
}

pub(super) struct Palette {
    mode: Cmd,
    chat_commands: bool,
    input: Entity<Draft>,
    _subscription: Subscription,
    views: Vec<(String, PathBuf)>,
    rows: Vec<Row>,
    selected: usize,
    keyboard_cursor: bool,
    scroll: ScrollHandle,
    edit: Option<ShortcutEdit>,
    feedback: Option<Result<Cmd, String>>,
    disabled: HashMap<Cmd, &'static str>,
}

impl Palette {
    pub(super) fn can_navigate(&self, cx: &App) -> bool {
        self.edit.is_none() && !self.input.read(cx).composing()
    }

    pub(super) fn title(&self) -> &'static str {
        match self.mode {
            Cmd::Keys => "GladTerm · Keyboard shortcuts",
            Cmd::Help => "GladTerm · Help",
            _ => "GladTerm · Command palette",
        }
    }

    fn searches_replies(&self, cmd: Cmd) -> bool {
        self.chat_commands && matches!(cmd, Cmd::Find | Cmd::QuickSelect)
    }

    fn labels(&self, spec: &Spec) -> (&'static str, &'static str) {
        if self.searches_replies(spec.action) {
            let title = if spec.action == Cmd::Find {
                "Find replies"
            } else {
                spec.title
            };
            (tr(title), tr("Chat"))
        } else {
            (tr(spec.title), tr(spec.group))
        }
    }

    fn update(&mut self, keys: &Bindings, cx: &App) {
        let query = self.input.read(cx).text().trim().to_lowercase();
        let hits = |label: String| {
            let text = label.to_lowercase();
            query.split_whitespace().all(|word| text.contains(word))
        };
        self.rows = if self.mode == Cmd::Help {
            GUIDE
                .iter()
                .enumerate()
                .filter(|(_, r)| hits(format!("{} {} {}", tr(r.0), tr(r.1), tr(r.2))))
                .map(|(i, _)| Row::Guide(i))
                .collect()
        } else {
            let commands = Cmd::ALL
                .iter()
                .filter(|s| {
                    let (title, group) = self.labels(s);
                    hits(format!(
                        "{title} {group} {} {}",
                        s.action.id(),
                        keys.label(s.action)
                    ))
                })
                .map(|s| Row::Command(s.action));
            let views = self
                .views
                .iter()
                .enumerate()
                .filter(|(_, (name, _))| hits(format!("{} {name}", tr("Lua view"))))
                .map(|(i, _)| Row::View(i));
            commands.chain(views).collect()
        };
        self.selected = 0;
        self.keyboard_cursor = false;
        self.scroll.scroll_to_item(0);
    }
}

impl Tabs {
    pub(super) fn open_palette(&mut self, mode: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let placeholder = if mode == Cmd::Help {
                tr("Find a topic or shortcut")
            } else {
                tr("Type a command, shortcut or action ID")
            };
            Draft::field(tr("Search"), placeholder, cx)
        });
        let sub = cx.observe(&input, |t, _, cx| {
            if let Some(Panel::Commands(p)) = &mut t.panel {
                p.update(&t.keys, cx);
                p.feedback = None;
                cx.notify();
            }
        });
        let focus = input.read(cx).focus.clone();
        let mut feedback = None;
        let views = if mode == Cmd::Palette {
            crate::dock_plugin::discover().unwrap_or_else(|e| {
                feedback = Some(Err(format!("{e:#}")));
                Vec::new()
            })
        } else {
            Vec::new()
        };
        let feedback = feedback.or_else(|| self.keys.error.take().map(Err));
        let disabled = Cmd::ALL
            .iter()
            .filter_map(|s| {
                self.command_unavailable(s.action, cx)
                    .map(|why| (s.action, why))
            })
            .collect();
        let mut p = Palette {
            mode,
            chat_commands: mode == Cmd::Palette
                && self
                    .active_page()
                    .is_some_and(|(_, page)| page.read(cx).in_chat()),
            views,
            input,
            _subscription: sub,
            disabled,
            rows: Vec::new(),
            selected: 0,
            keyboard_cursor: false,
            scroll: ScrollHandle::new(),
            edit: None,
            feedback,
        };
        p.update(&self.keys, cx);
        self.present(Panel::Commands(Box::new(p)), w, cx);
        w.focus(&focus, cx);
    }
    fn pick_command(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Commands(p)) = &mut self.panel else {
            return;
        };
        if !p.can_navigate(cx) {
            return;
        }
        let Some(&row) = p.rows.get(i) else { return };
        p.selected = i;
        p.feedback = None;
        cx.notify();
        let cmd = match row {
            Row::Guide(_) => return,
            Row::View(i) => {
                let (name, path) = p.views[i].clone();
                return self.open_plugin_view(name, path, w, cx);
            }
            Row::Command(cmd) => cmd,
        };
        if let Some(reason) = p.disabled.get(&cmd) {
            p.feedback = Some(Err(tr(reason).to_owned()));
            return;
        }
        self.show(w, cx);
        self.command(cmd, w, cx)
    }
    pub(super) fn palette_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Commands(p)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || p.input.read(cx).composing() {
            return;
        }
        let k = &e.keystroke;
        if e.prefer_character_input {
            return;
        }
        if k.modifiers == Modifiers::control() && k.key == "tab" {
            let mode = match p.mode {
                Cmd::Palette => Cmd::Help,
                _ => Cmd::Palette,
            };
            cx.stop_propagation();
            return self.open_palette(mode, w, cx);
        }
        if k.modifiers != Modifiers::default() {
            return;
        }
        match k.key.as_str() {
            "escape" => self.show(w, cx),
            "up" | "down" if !p.rows.is_empty() => {
                p.step(&k.key);
                cx.notify();
            }
            "enter" => {
                let i = p.selected;
                if !e.is_held {
                    self.pick_command(i, w, cx)
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
    pub(super) fn render_palette(&self, p: &Palette, card: Div, cx: &Context<Self>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let mut bar = div()
            .id("command-sections")
            .role(Role::TabList)
            .aria_label(tr(p.title()))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .bg(rgb(ui.field))
            .p_1()
            .rounded_lg();
        for (mode, label) in [(Cmd::Palette, "Commands"), (Cmd::Help, "Help")] {
            bar = bar.child(
                div()
                    .id(label)
                    .role(Role::Tab)
                    .aria_label(tr(label))
                    .aria_selected(p.mode == mode)
                    .flex_1()
                    .py_1()
                    .text_center()
                    .text_size(crate::theme::ui_text(cx, 14.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(rgb(ui.muted))
                    .when(p.mode == mode, |d| {
                        d.bg(rgb(ui.selected))
                            .text_color(rgb(ui.text))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(tr(label))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |t, _, w, cx| t.open_palette(mode, w, cx))),
            );
        }
        let card = card
            .max_w(px(646.))
            .h(px(566.))
            .gap_3()
            .child(bar.child(Self::panel_close(cx)));
        p.results(card, &self.keys, cx, Self::pick_command, None)
    }
}

impl Palette {
    fn step(&mut self, key: &str) {
        let n = self.rows.len();
        self.keyboard_cursor = true;
        self.selected = (self.selected + if key == "up" { n - 1 } else { 1 }) % n;
        self.scroll.scroll_to_item(self.selected);
        self.feedback = None;
    }
    fn results<T: 'static>(
        &self,
        card: Div,
        keys: &Bindings,
        cx: &Context<T>,
        pick: fn(&mut T, usize, &mut Window, &mut Context<T>),
        recording: Option<Div>,
    ) -> Div {
        let p = self;
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div()
            .id("command-rows")
            .role(Role::ListBox)
            .aria_label(tr(p.title()))
            .track_scroll(&p.scroll)
            .overflow_y_scroll()
            .min_h_0()
            .flex_1();
        if p.rows.is_empty() {
            rows = rows.child(
                div()
                    .py_5()
                    .text_center()
                    .text_color(rgb(ui.muted))
                    .child(tr("No matches. Try a shorter search.")),
            );
        }
        for (i, &row) in p.rows.iter().enumerate() {
            let (title, group, key, detail, reason, mark) = match row {
                Row::Guide(id) => {
                    let (title, key, detail) = GUIDE[id];
                    (
                        gpui::SharedString::from(tr(title)),
                        "",
                        tr(key).to_owned(),
                        Some(tr(detail)),
                        None,
                        None,
                    )
                }
                Row::Command(cmd) => {
                    let (title, group) = p.labels(cmd.spec());
                    (
                        title.into(),
                        group,
                        keys.label(cmd),
                        None,
                        p.disabled
                            .get(&cmd)
                            .copied()
                            .filter(|_| p.mode == Cmd::Palette)
                            .map(tr),
                        crate::icons::action_mark(cmd, 18.),
                    )
                }
                Row::View(id) => (
                    p.views[id].0.clone().into(),
                    tr("Lua view"),
                    String::new(),
                    None,
                    None,
                    None,
                ),
            };
            let cursor = p.selected == i;
            let shortcuts = p.mode == Cmd::Keys;
            let listening = cursor && matches!(p.edit, Some(ShortcutEdit::Record(_)));
            let active = if shortcuts { listening } else { cursor };
            let info = div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title.clone()))
                .when_some(detail, |d, line| {
                    d.child(
                        div()
                            .text_size(crate::theme::ui_text(cx, 12.))
                            .line_height(crate::theme::ui_text(cx, 17.))
                            .text_color(rgb(ui.muted))
                            .child(line),
                    )
                });
            rows = rows.child(
                div()
                    .id(("command", i))
                    .role(Role::ListBoxOption)
                    .aria_label(title)
                    .aria_selected(active)
                    .when(!key.is_empty(), |d| d.aria_keyshortcuts(key.clone()))
                    .when_some(reason.or(detail), |d, text| d.aria_description(text))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .mb_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(cursor && (!shortcuts || p.keyboard_cursor), |d| {
                        d.bg(rgb(ui.selected))
                    })
                    .hover(|d| d.bg(rgb(ui.hover)))
                    .when(!shortcuts, |d| {
                        d.child(
                            div()
                                .w(px(3.))
                                .h(px(18.))
                                .rounded_full()
                                .when(active, |d| d.bg(rgb(ui.link))),
                        )
                    })
                    .when(!group.is_empty(), |d| {
                        d.child(
                            div()
                                .w(px(82.))
                                .text_size(crate::theme::ui_text(cx, 12.))
                                .text_color(rgb(ui.muted))
                                .child(group),
                        )
                    })
                    .when(reason.is_some(), |d| d.opacity(0.58))
                    .when_some(mark, |s, mark| s.child(mark))
                    .child(info)
                    .when(listening || !key.is_empty(), |d| {
                        d.child(keycap(cx, ui, key, listening))
                    })
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |t, _, w, cx| pick(t, i, w, cx))),
            );
        }
        let mut footer = cx
            .global::<crate::theme::Preferences>()
            .status_bar(div())
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(rgb(ui.border))
            .text_color(rgb(ui.muted));
        footer = footer.children(recording);
        if let Some(result) = &p.feedback {
            let feedback = div()
                .id("command-feedback")
                .role(Role::Status)
                .max_h(px(88.))
                .overflow_y_scroll();
            footer = footer.child(match result {
                Ok(cmd) => feedback
                    .text_color(rgb(ui.link))
                    .child(msg("Saved  ·  {}", &[&tr(cmd.spec().title)])),
                Err(message) => feedback.text_color(rgb(ui.warning)).child(message.clone()),
            });
        } else if matches!(p.edit, Some(ShortcutEdit::Record(_))) {
            footer = footer.child(tr(
                "Ctrl or Alt + key    ·    Delete clears    ·    Backspace resets    ·    Esc cancels",
            ));
        } else if p.mode == Cmd::Help {
            footer = footer.child(tr(
                "Ctrl+Tab   Switch section       Up/Down   Browse       Esc   Close",
            ));
        } else if let Some(&Row::View(_)) = p.rows.get(p.selected) {
            footer = footer.child(tr("Up/Down   Select      Enter   Run      Esc   Close"));
        } else if let Some(&Row::Command(cmd)) = p.rows.get(p.selected) {
            let s = cmd.spec();
            let message: gpui::SharedString = if p.searches_replies(s.action) {
                let copy = if s.action == Cmd::Find {
                    "Copy line"
                } else {
                    "Copy match"
                };
                format!("{} · {}", tr("Search recent replies"), tr(copy)).into()
            } else if p.mode == Cmd::Keys {
                tr(s.detail).into()
            } else {
                tr(p.disabled.get(&s.action).copied().unwrap_or(s.detail)).into()
            };
            footer = footer.child(message).child(
                div()
                    .flex()
                    .justify_between()
                    .child(div().text_color(rgb(ui.link)).child(s.action.id()))
                    .child(if p.mode == Cmd::Keys {
                        tr("Enter   Change      Esc   Close")
                    } else {
                        tr("Up/Down   Select      Enter   Run      Esc   Close")
                    }),
            );
        } else {
            footer = footer.child(tr("Esc   Close"));
        }
        card.child(p.input.clone())
            .child(rows)
            .children(crate::scrollbar::vertical(&p.scroll, cx))
            .child(footer)
    }
}

impl SettingsWindow {
    pub(super) fn shortcuts(main: gpui::WindowHandle<Tabs>, cx: &mut Context<Self>) -> Palette {
        let input = cx.new(|cx| {
            Draft::field(
                tr("Search"),
                tr("Type a command, shortcut or action ID"),
                cx,
            )
        });
        let sub = cx.observe(&input, |s, _, cx| {
            s.shortcuts.update(&s.main.read(cx).unwrap().keys, cx);
            s.shortcuts.feedback = None;
            cx.notify();
        });
        let keys = &main.read(cx).unwrap().keys;
        let mut p = Palette {
            mode: Cmd::Keys,
            chat_commands: false,
            input,
            _subscription: sub,
            views: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            keyboard_cursor: false,
            scroll: ScrollHandle::new(),
            edit: None,
            feedback: keys.error.clone().map(Err),
            disabled: HashMap::new(),
        };
        p.update(keys, cx);
        p
    }
    pub(super) fn search_shortcut(&self, cmd: Cmd, cx: &mut Context<Self>) {
        self.shortcuts
            .input
            .update(cx, |field, cx| field.set_text(cmd.id().to_owned(), cx));
    }
    pub(super) fn focus_shortcuts(&self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.shortcuts.input.read(cx).focus.clone(), cx);
    }
    fn record(&mut self, i: usize, _: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.shortcuts;
        if p.can_navigate(cx)
            && let Some(Row::Command(cmd)) = p.rows.get(i)
        {
            p.selected = i;
            p.keyboard_cursor = false;
            p.edit = Some(ShortcutEdit::Record(*cmd));
            p.feedback = None;
            cx.notify();
        }
    }
    fn confirm_reset(&mut self, cx: &mut Context<Self>) {
        if self.shortcuts.can_navigate(cx) {
            self.shortcuts.edit = Some(ShortcutEdit::ResetAll);
            self.shortcuts.feedback = None;
            cx.notify();
        }
    }

    fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.shortcuts.edit = None;
        self.shortcuts.feedback = None;
        cx.notify();
    }

    fn bind(&mut self, value: Option<String>, cx: &mut Context<Self>) {
        let p = &mut self.shortcuts;
        let Some(edit) = p.edit else { return };
        let saved = self
            .main
            .update(cx, |tabs, _, cx| {
                match edit {
                    ShortcutEdit::Record(cmd) => tabs.keys.save(cmd, value)?,
                    ShortcutEdit::ResetAll => tabs.keys.reset()?,
                }
                cx.notify();
                Ok(())
            })
            .and_then(|result| result);
        p.feedback = Some(match saved {
            Ok(()) => {
                p.edit = None;
                match edit {
                    ShortcutEdit::Record(cmd) => Ok(cmd),
                    ShortcutEdit::ResetAll => {
                        p.update(&self.main.read(cx).unwrap().keys, cx);
                        Ok(Cmd::Keys)
                    }
                }
            }
            Err(e) => Err(e.to_string()),
        });
        cx.notify();
    }
    pub(super) fn shortcut_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &mut self.shortcuts;
        if p.input.read(cx).composing() {
            return;
        }
        let k = &e.keystroke;
        if let Some(edit) = p.edit {
            cx.stop_propagation();
            if e.is_held {
                return;
            }
            match k.key.as_str() {
                "escape" => self.cancel_edit(cx),
                _ if matches!(edit, ShortcutEdit::ResetAll) => {
                    if k.key == "enter" && k.modifiers == Modifiers::default() {
                        self.bind(None, cx);
                    }
                }
                "delete" if k.modifiers == Modifiers::default() => {
                    self.bind(Some(String::new()), cx)
                }
                "backspace" if k.modifiers == Modifiers::default() => self.bind(None, cx),
                _ => self.bind(Some(k.unparse(self.main.read(cx).unwrap().keys.os)), cx),
            }
            return;
        }

        if k.modifiers == Modifiers::alt() && k.key == "r" {
            self.confirm_reset(cx);
            cx.stop_propagation();
            return;
        }
        if e.prefer_character_input || k.modifiers != Modifiers::default() {
            return;
        }
        match k.key.as_str() {
            "escape" => self.close(w, cx),
            "up" | "down" if !p.rows.is_empty() => {
                p.step(&k.key);
                cx.notify();
            }
            "enter" if !e.is_held => {
                let i = p.selected;
                self.record(i, w, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }
    pub(super) fn render_shortcuts(&self, card: Div, cx: &Context<Self>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let p = &self.shortcuts;
        let button = |label| super::preferences::button(cx, ui, tr(label));
        let cancel = || {
            button("Cancel")
                .tooltip(super::toolbar::tip("Esc"))
                .on_click(cx.listener(|t, _, _, cx| t.cancel_edit(cx)))
        };
        let recording = if let Some(ShortcutEdit::Record(cmd)) = p.edit {
            Some(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(ui.link))
                            .child(msg("Press keys for {}", &[&tr(cmd.spec().title)])),
                    )
                    .child(
                        button("Clear")
                            .on_click(cx.listener(|t, _, _, cx| t.bind(Some(String::new()), cx))),
                    )
                    .child(button("Reset").on_click(cx.listener(|t, _, _, cx| t.bind(None, cx))))
                    .child(cancel()),
            )
        } else {
            None
        };
        let card = card.child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(crate::theme::ui_text(cx, 21.))
                .child(tr("Keyboard shortcuts")),
        );
        let card = p.results(
            card,
            &self.main.read(cx).unwrap().keys,
            cx,
            Self::record,
            recording,
        );
        let row = div().flex().flex_none().items_center().gap_2();
        card.child(match p.edit {
            Some(ShortcutEdit::ResetAll) => row
                .child(div().flex_1().child(tr("Reset all keyboard shortcuts?")))
                .child(cancel())
                .child(
                    button("Reset all keys")
                        .bg(rgb(ui.accent))
                        .text_color(rgb(ui.on_accent))
                        .hover(|s| s.bg(rgb(ui.accent_hover)))
                        .tooltip(super::toolbar::tip(tr("Enter")))
                        .on_click(cx.listener(|t, _, _, cx| t.bind(None, cx))),
                ),
            _ => row.child(
                button("Reset all keys")
                    .tooltip(super::toolbar::tip("Alt+R"))
                    .when(p.edit.is_some(), |b| b.opacity(0.5).cursor_default())
                    .on_click(cx.listener(|t, _, _, cx| t.confirm_reset(cx))),
            ),
        })
    }
}

fn keycap(cx: &gpui::App, ui: crate::theme::UiColors, text: String, listening: bool) -> Div {
    div()
        .text_size(crate::theme::ui_text(cx, 12.))
        .text_color(rgb(ui.text))
        .rounded_md()
        .px_2()
        .border_1()
        .border_color(rgb(ui.border))
        .bg(rgb(ui.popup))
        .when(listening, |d| {
            d.border_2()
                .m(px(-1.))
                .border_color(rgb(ui.link))
                .text_color(rgb(ui.link))
        })
        .map(|d| {
            if text.is_empty() {
                d.child(crate::icon!("keyboard", 16.))
            } else {
                d.child(text)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OS: OperatingSystem = OperatingSystem::Linux;

    fn build(entries: serde_json::Value) -> Bindings {
        Bindings::build(serde_json::from_value(entries).unwrap(), OS)
    }

    fn bound(keys: &Bindings, key: &str) -> Option<Cmd> {
        keys.lookup(&Keystroke::parse_with_os(key, OS).unwrap())
    }

    #[test]
    fn every_default_key_belongs_to_one_action() {
        let keys = build(json!({}));
        assert!(keys.error.is_none());
        for row in Cmd::ALL {
            for key in row.keys {
                assert_eq!(bound(&keys, key), Some(row.action), "{key}");
            }
        }
    }

    #[test]
    fn override_wins_over_another_default() {
        // Find comes after New tab in the catalog, Next has a second default.
        let keys = build(json!({"terminal.find": "ctrl-shift-t", "pane.zoom": "ctrl-tab"}));
        assert!(keys.error.is_none());
        assert_eq!(bound(&keys, "ctrl-shift-t"), Some(Cmd::Find));
        assert_eq!(bound(&keys, "ctrl-shift-f"), None);
        assert_eq!(keys.label(Cmd::Find), "Ctrl+Shift+T");
        assert_eq!(keys.label(Cmd::NewTab), "");
        assert_eq!(bound(&keys, "ctrl-tab"), Some(Cmd::Zoom));
        assert_eq!(bound(&keys, "ctrl-pagedown"), Some(Cmd::Next));
        assert_eq!(keys.label(Cmd::Next), "Ctrl+PgDn");
    }

    #[test]
    fn unusable_entries_are_skipped_one_by_one() {
        let keys = build(json!({
            "tab.new": "ctrl-shift-l",
            "tab.search": "ctrl-shift-l",
            "tab.rename": "x",
            "pane.zoom": 7,
            "pane.balance": "ctrl-alt-b",
            "pane.retired": "ctrl-alt-r",
        }));
        assert_eq!(bound(&keys, "ctrl-shift-l"), Some(Cmd::NewTab));
        assert_eq!(bound(&keys, "ctrl-alt-b"), Some(Cmd::Balance));
        // A skipped entry leaves the action on its defaults.
        assert_eq!(bound(&keys, "ctrl-alt-p"), Some(Cmd::Search));
        assert_eq!(bound(&keys, "ctrl-shift-r"), Some(Cmd::Rename));
        assert_eq!(bound(&keys, "ctrl-shift-z"), Some(Cmd::Zoom));
        let error = keys.error.unwrap();
        for id in ["tab.search", "tab.rename", "pane.zoom", "pane.retired"] {
            assert_eq!(error.matches(id).count(), 1, "{error}");
        }
        assert!(!error.contains("pane.balance"), "{error}");
    }

    #[test]
    fn changes_keep_other_unusable_entries() {
        let keys = build(json!({"tab.rename": "x", "pane.retired": "ctrl-alt-r"}));
        let keys = keys
            .change(Cmd::NewTab, Some("ctrl-shift-l".into()))
            .unwrap();
        let saved = json!({
            "tab.new": "ctrl-shift-l", "tab.rename": "x", "pane.retired": "ctrl-alt-r",
        });
        assert_eq!(serde_json::to_value(&keys.entries).unwrap(), saved);
        let keys = keys
            .change(Cmd::Rename, Some("ctrl-alt-n".into()))
            .unwrap()
            .change(Cmd::NewTab, None)
            .unwrap();
        let saved = json!({"tab.rename": "ctrl-alt-n", "pane.retired": "ctrl-alt-r"});
        assert_eq!(serde_json::to_value(&keys.entries).unwrap(), saved);
        assert_eq!(bound(&keys, "ctrl-shift-t"), Some(Cmd::NewTab));
    }

    #[test]
    fn recording_a_used_key_is_refused_until_it_is_cleared() {
        let keys = build(json!({"pane.balance": "ctrl-shift-t"}));
        let record = |keys: &Bindings, cmd, key: &str| keys.change(cmd, Some(key.into()));
        assert!(record(&keys, Cmd::NewTab, "ctrl-shift-f").is_err());
        assert!(record(&keys, Cmd::NewTab, "ctrl-shift-t").is_err());
        assert!(record(&keys, Cmd::NewTab, "x").is_err());
        assert!(keys.change(Cmd::NewTab, None).is_err());
        let keys = record(&keys, Cmd::Find, "").unwrap();
        let keys = record(&keys, Cmd::NewTab, "ctrl-shift-f").unwrap();
        assert_eq!(bound(&keys, "ctrl-shift-f"), Some(Cmd::NewTab));
        assert_eq!(keys.label(Cmd::Find), "");
        // Recording the key an action already has is not a conflict.
        assert!(record(&keys, Cmd::NewTab, "ctrl-shift-f").is_ok());
    }
}
