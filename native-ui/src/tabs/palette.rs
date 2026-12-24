//! Commands, shortcut recording and contextual help use the same search field.
use super::dialog::{Dialog, Outcome, Prompt};
use super::{
    Tabs, launcher,
    search_window::{Choice, Request, SearchWindow, Section, section_command},
    settings_window::SettingsWindow,
};
use crate::chat_view::Draft;
use crate::i18n::{msg, shortcut, tr};
use crate::platform::shortcuts::{SYSTEM, alt_key, defaults};
use anyhow::{Context as _, Result, ensure};
use gladterm_control::{Action as Cmd, Spec};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    OperatingSystem, Role, ScrollHandle, Subscription, Task, Window, WindowHandle, div, prelude::*,
    px, rgb,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{ErrorKind, Write},
    path::PathBuf,
    rc::Rc,
};
use tempfile::NamedTempFile;

// Keep the file's entries verbatim so a save never drops one GladTerm cannot use.
type Entries = BTreeMap<String, serde_json::Value>;

#[derive(Clone)]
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
            "alt" => shortcut("Alt+"),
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

/// Keys that GladTerm uses itself, and those of macOS there.
fn reserved(k: &Keystroke, os: OperatingSystem) -> bool {
    let m = k.modifiers;
    let mac = os == OperatingSystem::Mac;
    let main = main_key(mac);
    (m.alt || mac && m == main) && !m.shift && matches!(k.key.as_bytes(), [b'1'..=b'9'])
        || k.key == "e" && m == main | Modifiers::shift()
        || matches!(k.key.as_str(), "escape" | "f5" | "f6")
        || mac
            && SYSTEM
                .iter()
                .any(|key| Keystroke::parse_with_os(key, os).is_ok_and(|other| other == *k))
}

fn main_key(mac: bool) -> Modifiers {
    if mac {
        Modifiers::command()
    } else {
        Modifiers::control()
    }
}

/// Whether a keyboard can send this name. A recorded shortcut always has one.
fn has_key(name: &str) -> bool {
    name.chars().count() == 1
        || matches!(
            name,
            "enter"
                | "tab"
                | "space"
                | "backspace"
                | "delete"
                | "insert"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "left"
                | "right"
                | "up"
                | "down"
                | "escape"
        )
        || name
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=35).contains(&n))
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
            for key in defaults(row, os == OperatingSystem::Mac) {
                let k = Keystroke::parse_with_os(&key, os).unwrap();
                if keys.lookup(&k).is_none() {
                    keys.insert(row.action, &key, k);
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
        let mac = self.os == OperatingSystem::Mac;
        ensure!(
            !k.key.is_empty()
                && (m.control || m.alt || m.platform)
                && (mac || !m.platform)
                && !m.function
                && !k.key.contains(char::is_control),
            tr("Use Ctrl or Alt with a key.")
        );
        ensure!(
            !reserved(&k, self.os),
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

    /// Read a key as a person types it. Returns the form that keys.json uses.
    pub(super) fn normal(&self, key: &str) -> Result<String> {
        // GPUI reads a capital letter as Shift. In the window it is only a label.
        Keystroke::parse_with_os(&key.to_ascii_lowercase(), self.os)
            .ok()
            .filter(|k| has_key(&k.key))
            .map(|k| k.unparse(self.os))
            .ok_or_else(|| anyhow::anyhow!("Unknown key {key:?}. Write it as ctrl-shift-t."))
    }

    /// The action of a key from `normal` and whether the key is reserved.
    pub(super) fn usage(&self, key: &str) -> (Option<Cmd>, bool) {
        let k = Keystroke::parse_with_os(key, self.os).unwrap();
        (self.lookup(&k), reserved(&k, self.os))
    }

    /// The usable entry of the user. It is empty for a removed shortcut.
    fn own(&self, cmd: Cmd) -> Option<&str> {
        let key = self.entries.get(cmd.id())?.as_str()?;
        (key.is_empty() || self.runs(cmd, key)).then_some(key)
    }

    fn runs(&self, cmd: Cmd, key: &str) -> bool {
        Keystroke::parse_with_os(key, self.os).is_ok_and(|k| self.lookup(&k) == Some(cmd))
    }

    pub(super) fn is_custom(&self, cmd: Cmd) -> bool {
        self.own(cmd).is_some()
    }

    pub(super) fn keys(&self, cmd: Cmd) -> Vec<String> {
        match self.own(cmd) {
            Some("") => vec![],
            Some(key) => vec![key.to_owned()],
            None => {
                let mut keys = self.defaults(cmd.spec());
                keys.retain(|key| self.runs(cmd, key));
                keys
            }
        }
    }

    /// The keys after a reset. macOS has its own.
    pub(super) fn defaults(&self, row: &Spec) -> Vec<String> {
        defaults(row, self.os == OperatingSystem::Mac)
            .into_iter()
            .map(Into::into)
            .collect()
    }

    /// Default keys that another action took: the key, its action and the other.
    pub(super) fn conflicts(&self) -> Vec<(String, Cmd, Cmd)> {
        let rows = Cmd::ALL.iter().filter(|row| !self.is_custom(row.action));
        rows.flat_map(|row| {
            let keys = self.defaults(row).into_iter();
            keys.map(move |key| (key, row.action))
        })
        .filter_map(|(key, cmd)| {
            let other = self.usage(&key).0.filter(|other| *other != cmd)?;
            Some((key, cmd, other))
        })
        .collect()
    }

    /// Entries in keys.json that cannot be used. A message can already have
    /// been shown and dropped, so build it again.
    pub(super) fn problem(&self) -> Option<String> {
        self.error
            .clone()
            .or_else(|| Self::build(self.entries.clone(), self.os).error)
    }

    /// The content of keys.json.
    pub(super) fn source(&self) -> serde_json::Value {
        serde_json::json!(self.entries)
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
            for key in defaults(cmd.spec(), self.os == OperatingSystem::Mac) {
                let k = Keystroke::parse_with_os(&key, self.os).unwrap();
                self.unassigned(cmd, &key, &k)?;
            }
            entries.remove(cmd.id());
        }
        Ok(Self::build(entries, self.os))
    }

    /// `None` restores the default and an empty key leaves the actions without one.
    pub(super) fn save(&mut self, cmds: &[Cmd], shortcut: Option<String>) -> Result<()> {
        // Apply only this change to disk so a second window keeps its edits.
        let mut updated = Self::read(self.os)
            .map_err(|e| anyhow::anyhow!(msg("Check keys.json. {}", &[&format_args!("{e:#}")])))?;
        for &cmd in cmds {
            updated = updated.change(cmd, shortcut.clone())?;
        }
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

/// Give the other windows of this process the same shortcuts.
fn share(keys: &Rc<Bindings>, except: gpui::WindowId, cx: &mut App) {
    let windows = cx.windows();
    let others = windows.iter().filter(|h| h.window_id() != except);
    for other in others.filter_map(|h| h.downcast::<Tabs>()) {
        let _ = other.update(cx, |t, _, cx| {
            t.keys = keys.clone();
            t.keys_changed(cx);
        });
    }
}

impl Tabs {
    /// Save a change of the shortcuts and use it in this window.
    pub(super) fn change_keys(
        &mut self,
        change: impl FnOnce(&mut Bindings) -> Result<()>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        change(Rc::make_mut(&mut self.keys))?;
        self.keys_changed(cx);
        Ok(())
    }

    /// Use keys.json after another program changed it. Entries that cannot be
    /// used are refused unless they are the ones known from startup.
    pub(super) fn reload_keys(&mut self, w: &Window, cx: &mut Context<Self>) -> Result<()> {
        if !Bindings::path()?.try_exists()? {
            return Ok(());
        }
        let mut keys = Bindings::read(self.keys.os)?;
        if keys.entries == self.keys.entries {
            return Ok(());
        }
        if let Some(error) = keys.error.take()
            && self.keys.problem().as_ref() != Some(&error)
        {
            anyhow::bail!(error);
        }
        self.keys = Rc::new(keys);
        self.keys_changed(cx);
        self.share_keys(w, cx);
        Ok(())
    }

    fn keys_changed(&self, cx: &mut Context<Self>) {
        self.changed("shortcut.changed", || serde_json::json!({}));
        cx.notify();
    }

    /// Bring every other window and an open Settings window up to date.
    pub(super) fn share_keys(&self, w: &Window, cx: &mut Context<Self>) {
        share(&self.keys, w.window_handle().window_id(), cx);
        if let Some(settings) = SettingsWindow::find(cx) {
            let keys = self.keys.clone();
            let _ = settings.update(cx, |s, _, cx| s.show_keys(keys, cx));
        }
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
    Agent(usize),
}

pub(super) struct Palette {
    pub(super) mode: Cmd,
    chat_commands: bool,
    pub(super) input: Entity<Draft>,
    _subscription: Subscription,
    _load: Option<Task<()>>,
    views: Vec<(String, PathBuf)>,
    /// Labels and launcher entries of the installed agents.
    agents: Vec<(String, String)>,
    rows: Vec<Row>,
    selected: usize,
    keyboard_cursor: bool,
    scroll: ScrollHandle,
    feedback: Option<Result<Cmd, String>>,
    disabled: HashMap<Cmd, &'static str>,
}

impl Palette {
    pub(super) fn can_navigate(&self, cx: &App) -> bool {
        !self.input.read(cx).composing()
    }

    pub(super) fn title(&self) -> &'static str {
        match self.mode {
            Cmd::Keys => "GladTerm · Keyboard shortcuts",
            Cmd::Help => "GladTerm · Help",
            _ => "GladTerm · Command palette",
        }
    }

    /// The search command follows the tab it acts on.
    fn searches_chat(&self, cmd: Cmd) -> bool {
        self.chat_commands && cmd == Cmd::Find
    }

    fn labels(&self, spec: &Spec) -> (&'static str, &'static str) {
        if self.searches_chat(spec.action) {
            (tr("Find in conversation"), tr("Chat"))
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
                .filter(|(_, r)| hits(format!("{} {} {}", tr(r.0), shortcut(tr(r.1)), tr(r.2))))
                .map(|(i, _)| Row::Guide(i))
                .collect()
        } else {
            let commands = Cmd::ALL
                .iter()
                .filter(|s| crate::platform::unsupported(s.action).is_none())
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
            let agents = self
                .agents
                .iter()
                .enumerate()
                .filter(|(_, (name, _))| hits(format!("{} {name}", tr("Agent"))))
                .map(|(i, _)| Row::Agent(i));
            commands.chain(views).chain(agents).collect()
        };
        self.selected = 0;
        self.keyboard_cursor = false;
        self.scroll.scroll_to_item(0);
    }
}

impl Palette {
    /// Lua views are read from disk later, so the first frame never waits for them.
    pub(super) fn new(mode: Cmd, main: WindowHandle<Tabs>, cx: &mut Context<SearchWindow>) -> Self {
        let input = cx.new(|cx| {
            let placeholder = if mode == Cmd::Help {
                tr("Find a topic or shortcut")
            } else {
                tr("Type a command, shortcut or action ID")
            };
            Draft::field(tr("Search"), placeholder, cx)
        });
        let sub = cx.observe(&input, |search, _, cx| {
            if let Section::Commands(p) = &mut search.section {
                p.update(&search.keys, cx);
                p.feedback = None;
                cx.notify();
            }
        });
        let error = main
            .update(cx, |tabs, _, _| {
                tabs.keys.error.as_ref()?;
                Rc::make_mut(&mut tabs.keys).error.take()
            })
            .ok()
            .flatten();
        let load = (mode == Cmd::Palette).then(|| {
            let found = cx.background_spawn(async {
                let agents = launcher::acp::installed();
                let choices = agents
                    .tiles()
                    .flat_map(launcher::terminal::Tile::named_choices);
                (crate::dock_plugin::discover(), choices.collect())
            });
            cx.spawn(async move |this, cx| {
                let (views, agents) = found.await;
                let _ = this.update(cx, |search, cx| search.entries_found(views, agents, cx));
            })
        });
        let mut p = Self {
            mode,
            chat_commands: false,
            views: Vec::new(),
            agents: Vec::new(),
            input,
            _subscription: sub,
            _load: load,
            disabled: HashMap::new(),
            rows: Vec::new(),
            selected: 0,
            keyboard_cursor: false,
            scroll: ScrollHandle::new(),
            feedback: error.map(Err),
        };
        if let Ok(tabs) = main.read(cx) {
            p.refresh(tabs, cx);
            p.update(&tabs.keys, cx);
        }
        p
    }

    /// Follow the tab a command would act on.
    pub(super) fn refresh(&mut self, tabs: &Tabs, cx: &App) {
        self.disabled = Cmd::ALL
            .iter()
            .filter_map(|s| {
                tabs.command_unavailable(s.action, cx)
                    .map(|why| (s.action, why))
            })
            .collect();
        self.chat_commands = self.mode == Cmd::Palette
            && tabs
                .active_page()
                .is_some_and(|(_, page)| page.read(cx).in_chat());
    }
}

impl SearchWindow {
    fn entries_found(
        &mut self,
        views: Result<Vec<(String, PathBuf)>>,
        agents: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let Section::Commands(p) = &mut self.section else {
            return;
        };
        p.agents = agents;
        match views {
            Ok(views) => p.views = views,
            Err(e) => p.feedback = Some(Err(format!("{e:#}"))),
        }
        if !p.views.is_empty() || !p.agents.is_empty() {
            // They follow every command, so the selected row stays put.
            let (selected, keyboard) = (p.selected, p.keyboard_cursor);
            p.update(&self.keys, cx);
            (p.selected, p.keyboard_cursor) = (selected, keyboard);
            p.scroll.scroll_to_item(selected);
        }
        cx.notify();
    }

    fn pick_command(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Section::Commands(p) = &mut self.section else {
            return;
        };
        if !p.can_navigate(cx) {
            return;
        }
        let Some(&row) = p.rows.get(i) else { return };
        p.selected = i;
        p.feedback = None;
        cx.notify();
        let choice = match row {
            Row::Guide(_) => return,
            Row::View(i) => {
                let (name, path) = p.views[i].clone();
                Choice::View(name, path)
            }
            Row::Agent(i) => Choice::Agent(p.agents[i].1.clone()),
            Row::Command(cmd) if section_command(cmd) => {
                return self.open(Request::Section(cmd), w, cx);
            }
            Row::Command(cmd) => Choice::Command(cmd),
        };
        let Ok(tabs) = self.main.read(cx) else { return };
        let reason = match choice {
            Choice::Command(cmd) => tabs.command_unavailable(cmd, cx),
            Choice::View(..) => None,
            Choice::Agent(_) => tabs.command_unavailable(Cmd::OpenCode, cx),
        };
        if let Some(reason) = reason.or_else(|| tabs.blocked(cx)) {
            p.feedback = Some(Err(tr(reason).to_owned()));
            return;
        }
        self.choose(choice, w, cx);
    }

    pub(super) fn palette_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Section::Commands(p) = &mut self.section else {
            return;
        };
        let k = &e.keystroke;
        if p.input.read(cx).composing()
            || e.prefer_character_input
            || k.modifiers != Modifiers::default()
        {
            return;
        }
        match k.key.as_str() {
            "escape" => self.close(w, cx),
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
        p.results(card, &self.keys, cx, Self::pick_command)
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
    ) -> Div {
        let p = self;
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div()
            .id("command-rows")
            .when(
                p.mode == Cmd::Keys,
                crate::tabs::settings_window::scroll_gutter,
            )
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
                        shortcut(tr(key)).to_owned(),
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
                Row::Agent(id) => {
                    let (label, reader) = &p.agents[id];
                    let agent = reader.split_once(':').map_or(reader.as_str(), |(_, id)| id);
                    (
                        label.clone().into(),
                        tr("Agent"),
                        String::new(),
                        None,
                        p.disabled.get(&Cmd::OpenCode).copied().map(tr),
                        crate::icons::agent_mark(agent, 18.),
                    )
                }
            };
            let cursor = p.selected == i;
            let shortcuts = p.mode == Cmd::Keys;
            let active = cursor && (!shortcuts || p.keyboard_cursor);
            let info = div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title.clone()))
                .when_some(detail, |d, line| {
                    d.child(
                        div()
                            .text_size(crate::theme::ui_text(cx))
                            .line_height(crate::theme::ui_text(cx) + px(4.))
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
                                .text_size(crate::theme::ui_text(cx))
                                .text_color(rgb(ui.muted))
                                .child(group),
                        )
                    })
                    .when(reason.is_some(), |d| d.opacity(0.58))
                    .when_some(mark, |s, mark| s.child(mark))
                    .child(info)
                    .when(!key.is_empty(), |d| d.child(keycap(cx, ui, key, false)))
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
        } else if p.mode == Cmd::Help {
            footer = footer.child(tr(
                "Ctrl+Tab   Switch section       Up/Down   Browse       Esc   Close",
            ));
        } else if let Some(&(Row::View(_) | Row::Agent(_))) = p.rows.get(p.selected) {
            footer = footer.child(tr("Up/Down   Select      Enter   Run      Esc   Close"));
        } else if let Some(&Row::Command(cmd)) = p.rows.get(p.selected) {
            let s = cmd.spec();
            let message: gpui::SharedString = if p.searches_chat(s.action) {
                tr(Cmd::HistorySearch.spec().detail).into()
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
    pub(super) fn shortcuts(keys: &Bindings, cx: &mut Context<Self>) -> Palette {
        let input = cx.new(|cx| {
            Draft::field(
                tr("Search"),
                tr("Type a command, shortcut or action ID"),
                cx,
            )
        });
        let sub = cx.observe(&input, |s, _, cx| {
            s.shortcuts.update(&s.keys, cx);
            s.shortcuts.feedback = None;
            cx.notify();
        });
        let mut p = Palette {
            mode: Cmd::Keys,
            agents: Vec::new(),
            chat_commands: false,
            input,
            _subscription: sub,
            _load: None,
            views: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            keyboard_cursor: false,
            scroll: ScrollHandle::new(),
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
    fn record(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.shortcuts;
        if !p.can_navigate(cx) {
            return;
        }
        let Some(&Row::Command(cmd)) = p.rows.get(i) else {
            return;
        };
        p.selected = i;
        p.keyboard_cursor = false;
        p.feedback = None;
        let parent = cx.weak_entity();
        Dialog::open(
            msg("Press keys for {}", &[&tr(cmd.spec().title)]),
            tr(
                "Ctrl or Alt + key    ·    Delete clears    ·    Backspace resets    ·    Esc cancels",
            ),
            Prompt::Shortcut {
                current: self.keys.label(cmd),
                os: self.keys.os,
            },
            w,
            cx,
            move |value, _, _, cx| {
                parent.update(cx, |s, cx| s.bind(Some(cmd), value, cx))??;
                Ok(Outcome::Done)
            },
        );
        cx.notify();
    }

    fn confirm_reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.shortcuts.can_navigate(cx) {
            return;
        }
        let parent = cx.weak_entity();
        Dialog::open(
            tr("Reset all keyboard shortcuts?"),
            tr("Keyboard shortcuts"),
            Prompt::Confirm {
                action: tr("Reset all keys"),
                warning: None,
            },
            w,
            cx,
            move |_, _, _, cx| {
                parent.update(cx, |s, cx| s.bind(None, None, cx))??;
                Ok(Outcome::Done)
            },
        );
    }

    pub(super) fn sync_keys(&mut self, cx: &mut Context<Self>) {
        let Ok(tabs) = self.main.read(cx) else {
            return;
        };
        self.keys = tabs.keys.clone();
        share(&self.keys, self.main.window_id(), cx);
    }

    /// Show shortcuts that changed outside this window.
    fn show_keys(&mut self, keys: Rc<Bindings>, cx: &mut Context<Self>) {
        self.keys = keys;
        self.shortcuts.update(&self.keys, cx);
        self.shortcuts.feedback = None;
        cx.notify();
    }

    fn bind(
        &mut self,
        cmd: Option<Cmd>,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.main.update(cx, |tabs, _, cx| {
            let change = |keys: &mut Bindings| match cmd {
                Some(cmd) => keys.save(&[cmd], value),
                None => keys.reset(),
            };
            tabs.change_keys(change, cx)
        })??;
        self.sync_keys(cx);
        self.shortcuts.update(&self.keys, cx);
        self.shortcuts.feedback = Some(Ok(cmd.unwrap_or(Cmd::Keys)));
        cx.notify();
        Ok(())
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
        if alt_key(e) == Some("r") && !crate::platform::input::types_character(e, cx) {
            if !e.is_held {
                self.confirm_reset(w, cx);
            }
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
        let card = card.child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(crate::theme::ui_text(cx))
                .child(tr("Keyboard shortcuts")),
        );
        let card = p.results(card, &self.keys, cx, Self::record);
        card.child(
            div().flex().flex_none().child(
                super::preferences::button(cx, ui, tr("Reset all keys"))
                    .tooltip(super::toolbar::tip(shortcut("Alt+R")))
                    .on_click(cx.listener(|t, _, w, cx| t.confirm_reset(w, cx))),
            ),
        )
    }
}

pub(super) fn keycap(
    cx: &gpui::App,
    ui: crate::theme::UiColors,
    text: String,
    listening: bool,
) -> Div {
    div()
        .text_size(crate::theme::ui_text(cx))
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
    fn macos_shortcuts_use_command_and_leave_control_to_programs() {
        let mac = OperatingSystem::Mac;
        let keys = Bindings::build(Entries::new(), mac);
        assert!(keys.error.is_none());
        let bound = |key: &str| keys.lookup(&Keystroke::parse_with_os(key, mac).unwrap());
        let mut used = HashSet::new();
        for row in Cmd::ALL {
            for key in defaults(row, true) {
                assert!(used.insert(key.clone()), "{key} has two actions");
                assert_eq!(bound(&key), Some(row.action), "{key}");
                let k = Keystroke::parse_with_os(&key, mac).unwrap();
                assert!(!k.modifiers.control || k.modifiers.platform || k.key == "tab");
            }
        }
        assert_eq!(keys.label(Cmd::NewTab), "Cmd+T");
        assert_eq!(keys.keys(Cmd::NewTab), ["cmd-t", "cmd-shift-t"]);
        assert!(keys.conflicts().is_empty());
        assert_eq!(keys.label(Cmd::Settings), "Cmd+,");
        assert_eq!(bound("cmd-shift-t"), Some(Cmd::NewTab));
        assert_eq!(keys.label(Cmd::Help), "Cmd+?");
        assert_eq!(bound("cmd-shift-z"), None);
        assert!(keys.check(Cmd::Zoom, "cmd-alt-z").is_ok());
        for reserved in ["cmd-q", "cmd-h", "cmd-alt-d", "cmd-1", "cmd-shift-e", "z"] {
            assert!(keys.check(Cmd::Zoom, reserved).is_err(), "{reserved}");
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
            "terminal.search_window": "ctrl-shift-l",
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
        for id in [
            "terminal.search_window",
            "tab.rename",
            "pane.zoom",
            "pane.retired",
        ] {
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
    fn keys_and_conflicts_follow_what_works() {
        let keys = build(json!({
            "terminal.find": "ctrl-shift-t", "pane.zoom": "", "tab.rename": "x",
        }));
        assert_eq!(keys.keys(Cmd::Find), ["ctrl-shift-t"]);
        assert!(keys.keys(Cmd::NewTab).is_empty() && !keys.is_custom(Cmd::NewTab));
        assert!(keys.keys(Cmd::Zoom).is_empty() && keys.is_custom(Cmd::Zoom));
        // An unusable entry leaves the default.
        assert_eq!(keys.keys(Cmd::Rename), ["ctrl-shift-r"]);
        assert!(!keys.is_custom(Cmd::Rename));
        assert_eq!(keys.keys(Cmd::Next), ["ctrl-tab", "ctrl-pagedown"]);
        let conflict = ("ctrl-shift-t".to_owned(), Cmd::NewTab, Cmd::Find);
        assert_eq!(keys.conflicts(), [conflict]);
        assert!(keys.problem().unwrap().contains("tab.rename"));
    }

    #[test]
    fn typed_keys_become_the_recorded_form() {
        let keys = build(json!({}));
        for (typed, key) in [
            ("Ctrl-Shift-T", "ctrl-shift-t"),
            ("shift-ctrl-t", "ctrl-shift-t"),
            ("Ctrl-Alt-Y", "ctrl-alt-y"),
            ("ctrl--", "ctrl--"),
            ("ctrl-alt-PageUp", "ctrl-alt-pageup"),
        ] {
            assert_eq!(keys.normal(typed).unwrap(), key);
        }
        for bad in ["ctrl+shift+t", "ctrl-foo", "ctrl", "", "ctrl-f99"] {
            assert!(keys.normal(bad).is_err(), "{bad}");
        }
        assert_eq!(keys.usage("ctrl-shift-t"), (Some(Cmd::NewTab), false));
        for key in ["ctrl-alt-1", "f6", "ctrl-shift-e"] {
            assert_eq!(keys.usage(key), (None, true), "{key}");
        }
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
