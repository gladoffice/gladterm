//! Commands, shortcut recording and contextual help use the same search field.
use super::{Panel, Tabs};
use crate::i18n::{msg, tr};
use crate::reader::Draft;
use anyhow::{Context as _, Result, ensure};
use gladterm_control::{Action as Cmd, Spec};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    OperatingSystem, ScrollHandle, Subscription, Window, div, prelude::*, px, rgb,
};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{ErrorKind, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

type Overrides = BTreeMap<Cmd, String>;
pub(super) struct Bindings {
    index: HashMap<Modifiers, HashMap<String, Cmd>>,
    overrides: Overrides,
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
    fn build(overrides: Overrides, os: OperatingSystem) -> Result<Self> {
        let mut index: HashMap<Modifiers, HashMap<String, Cmd>> = HashMap::new();
        for row in Cmd::ALL {
            let custom = overrides.get(&row.action).map(String::as_str);
            let one = [custom.unwrap_or_default()];
            let keys = if custom.is_some() { &one[..] } else { row.keys };
            for &key in keys.iter().filter(|k| !k.is_empty()) {
                let k = Keystroke::parse_with_os(key, os)
                    .map_err(|_| anyhow::anyhow!(msg("Invalid shortcut {}", &[&key])))?;
                let m = k.modifiers;
                if custom.is_some() {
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
                }
                if let Some(other) = index.entry(m).or_default().insert(k.key, row.action) {
                    let conflict = if custom.is_some() { other } else { row.action };
                    anyhow::bail!(msg(
                        "{} is assigned to {}. Clear it there first.",
                        &[&pretty(key), &tr(conflict.spec().title)],
                    ));
                }
            }
        }
        Ok(Self {
            index,
            overrides,
            os,
            error: None,
        })
    }

    pub(super) fn load(os: OperatingSystem) -> Self {
        let read = || -> Result<Self> {
            let path = crate::plugin_paths::config_dir()?.join("keys.json");
            let overrides = match fs::read(&path) {
                Ok(data) => serde_json::from_slice(&data).context(tr("Fix JSON in keys.json"))?,
                Err(e) if e.kind() == ErrorKind::NotFound => Overrides::new(),
                Err(e) => return Err(e.into()),
            };
            Self::build(overrides, os)
        };
        read().unwrap_or_else(|e| {
            let message = msg("Check keys.json. {}", &[&format_args!("{e:#}")]);
            eprintln!("{message}");
            let mut keys = Self::build(Overrides::new(), os).unwrap();
            keys.error = Some(message);
            keys
        })
    }

    pub(super) fn lookup(&self, k: &Keystroke) -> Option<Cmd> {
        self.index.get(&k.modifiers)?.get(&k.key).copied()
    }
    pub(super) fn label(&self, cmd: Cmd) -> String {
        pretty(
            self.overrides
                .get(&cmd)
                .map(String::as_str)
                .or_else(|| cmd.spec().keys.first().copied())
                .unwrap_or_default(),
        )
    }
    fn save(&mut self, cmd: Cmd, shortcut: Option<String>) -> Result<()> {
        let path = crate::plugin_paths::config_dir()?.join("keys.json");
        // Apply this single change to disk so a second window keeps its edits.
        let current = Self::load(self.os);
        if let Some(e) = current.error {
            anyhow::bail!("{e}")
        }
        let mut data = current.overrides;
        match shortcut {
            Some(key) => {
                data.insert(cmd, key);
            }
            None => {
                data.remove(&cmd);
            }
        }
        let updated = Self::build(data, self.os)?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut f = NamedTempFile::new_in(dir)?;
        f.write_all(&serde_json::to_vec_pretty(&updated.overrides)?)?;
        f.persist(path)?;
        *self = updated;
        Ok(())
    }
}

const GUIDE: &[(&str, &str, &str)] = &[
    (
        "Switch to Reader or Chat",
        "F6",
        "Return to the same live terminal with F6. Shift+F6 sends F6 directly.",
    ),
    (
        "Reload a Reader",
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
        "Use a template",
        "Alt+1…3",
        "Run a draft action offered by your Reader. Tab accepts a suggestion.",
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

pub(super) struct Palette {
    mode: Cmd,
    chat_commands: bool,
    input: Entity<Draft>,
    _subscription: Subscription,
    views: Vec<(String, PathBuf)>,
    rows: Vec<Row>,
    selected: usize,
    scroll: ScrollHandle,
    recording: Option<Cmd>,
    feedback: Option<Result<Cmd, String>>,
    disabled: HashMap<Cmd, &'static str>,
}

impl Palette {
    pub(super) fn can_navigate(&self, cx: &App) -> bool {
        self.recording.is_none() && !self.input.read(cx).composing()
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
        self.scroll.scroll_to_item(0);
    }
}

impl Tabs {
    pub(super) fn open_palette(&mut self, mode: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut field = Draft::new(cx);
            field.composer = Some(gladterm_plugin::Composer {
                label: tr("Search").into(),
                placeholder: if mode == Cmd::Help {
                    tr("Find a topic or shortcut")
                } else {
                    tr("Type a command, shortcut or action ID")
                }
                .into(),
                rows: 1,
                monospace: false,
                side: false,
            });
            field
        });
        let sub = cx.observe(&input, |t, _, cx| {
            if let Some(Panel::Commands(p)) = &mut t.panel {
                p.update(&t.keys, cx);
                p.feedback = None;
                cx.notify();
            }
        });
        let focus = input.read(cx).focus.clone();
        let mut feedback = self.keys.error.clone().map(Err);
        let views = if mode == Cmd::Palette {
            crate::dock_plugin::discover().unwrap_or_else(|e| {
                feedback = Some(Err(format!("{e:#}")));
                Vec::new()
            })
        } else {
            Vec::new()
        };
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
                    .pages
                    .get(self.current)
                    .is_some_and(|(_, page)| page.read(cx).in_chat()),
            views,
            input,
            _subscription: sub,
            disabled,
            rows: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            recording: None,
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
        if p.mode == Cmd::Keys {
            p.recording = Some(cmd);
            return;
        }
        if let Some(reason) = p.disabled.get(&cmd) {
            p.feedback = Some(Err(tr(reason).to_owned()));
            return;
        }
        self.show(w, cx);
        self.command(cmd, w, cx)
    }
    fn bind(&mut self, value: Option<String>, cx: &mut Context<Self>) {
        let Some(Panel::Commands(p)) = &mut self.panel else {
            return;
        };
        let Some(cmd) = p.recording else { return };
        p.feedback = Some(match self.keys.save(cmd, value) {
            Ok(()) => {
                p.recording = None;
                Ok(cmd)
            }
            Err(e) => Err(e.to_string()),
        });
        cx.notify();
    }
    pub(super) fn palette_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Commands(p)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || p.input.read(cx).composing() {
            return;
        }
        let k = &e.keystroke;
        if p.recording.is_some() {
            cx.stop_propagation();
            if e.is_held {
                return;
            }
            match k.key.as_str() {
                "escape" => {
                    p.recording = None;
                    p.feedback = None;
                    cx.notify();
                }
                "delete" if k.modifiers == Modifiers::default() => {
                    self.bind(Some(String::new()), cx)
                }
                "backspace" if k.modifiers == Modifiers::default() => self.bind(None, cx),
                _ => self.bind(Some(k.unparse(self.keys.os)), cx),
            }
            return;
        }
        if e.prefer_character_input {
            return;
        }
        if k.modifiers == Modifiers::control() && k.key == "tab" {
            let mode = match p.mode {
                Cmd::Palette => Cmd::Keys,
                Cmd::Keys => Cmd::Help,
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
                let n = p.rows.len();
                p.selected = (p.selected + if k.key == "up" { n - 1 } else { 1 }) % n;
                p.scroll.scroll_to_item(p.selected);
                p.feedback = None;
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
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .bg(rgb(ui.field))
            .p_1()
            .rounded_lg();
        for (mode, label) in [
            (Cmd::Palette, "Commands"),
            (Cmd::Keys, "Shortcuts"),
            (Cmd::Help, "Help"),
        ] {
            bar = bar.child(
                div()
                    .id(label)
                    .flex_1()
                    .py_1()
                    .text_center()
                    .text_size(px(14.))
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
        let mut rows = div()
            .id("command-rows")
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
            let (title, group, key, detail, disabled, mark) = match row {
                Row::Guide(id) => {
                    let (title, key, detail) = GUIDE[id];
                    (
                        gpui::SharedString::from(tr(title)),
                        "",
                        tr(key).to_owned(),
                        Some(tr(detail)),
                        false,
                        None,
                    )
                }
                Row::Command(cmd) => {
                    let (title, group) = p.labels(cmd.spec());
                    (
                        title.into(),
                        group,
                        self.keys.label(cmd),
                        None,
                        p.mode == Cmd::Palette && p.disabled.contains_key(&cmd),
                        crate::icons::action_mark(cmd, 18.),
                    )
                }
                Row::View(id) => (
                    p.views[id].0.clone().into(),
                    tr("Lua view"),
                    String::new(),
                    None,
                    false,
                    None,
                ),
            };
            let active = p.selected == i;
            let info = div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title))
                .when_some(detail, |d, line| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(rgb(ui.muted))
                            .child(line),
                    )
                });
            rows = rows.child(
                div()
                    .id(("command", i))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .mb_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(ui.selected)))
                    .hover(|d| d.bg(rgb(ui.hover)))
                    .child(
                        div()
                            .w(px(3.))
                            .h(px(18.))
                            .rounded_full()
                            .when(active, |d| d.bg(rgb(ui.link))),
                    )
                    .when(!group.is_empty(), |d| {
                        d.child(
                            div()
                                .w(px(82.))
                                .text_size(px(12.))
                                .text_color(rgb(ui.muted))
                                .child(group),
                        )
                    })
                    .when(disabled, |d| d.opacity(0.58))
                    .when_some(mark, |s, mark| s.child(mark))
                    .child(info)
                    .when(!key.is_empty(), |d| d.child(keycap(ui, key)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |t, _, w, cx| t.pick_command(i, w, cx))),
            );
        }
        let mut footer = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(rgb(ui.border))
            .text_size(px(13.))
            .text_color(rgb(ui.muted));
        if let Some(cmd) = p.recording {
            let button = |s: &'static str| {
                div()
                    .id(s)
                    .rounded_md()
                    .px_2()
                    .cursor_pointer()
                    .bg(rgb(ui.control))
                    .hover(|d| d.bg(rgb(ui.hover)))
                    .child(tr(s))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            };
            footer = footer.child(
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
                    .child(button("Reset").on_click(cx.listener(|t, _, _, cx| t.bind(None, cx)))),
            );
        }
        if let Some(result) = &p.feedback {
            footer = footer.child(match result {
                Ok(cmd) => div()
                    .text_color(rgb(ui.link))
                    .child(msg("Saved  ·  {}", &[&tr(cmd.spec().title)])),
                Err(message) => div().text_color(rgb(ui.warning)).child(message.clone()),
            });
        } else if p.recording.is_some() {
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
        card.max_w(px(646.))
            .h(px(566.))
            .gap_3()
            .child(bar.child(Self::panel_close(cx)))
            .child(p.input.clone())
            .child(rows)
            .child(footer)
    }
}

fn keycap(ui: crate::theme::UiColors, text: String) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(ui.text))
        .rounded_md()
        .px_2()
        .border_1()
        .border_color(rgb(ui.border))
        .bg(rgb(ui.popup))
        .child(text)
}
