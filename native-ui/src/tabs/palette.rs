//! Commands, shortcut recording and contextual help use the same search field.
use super::dialog::{Dialog, Outcome, Prompt};
use super::{
    Tabs, launcher,
    search_window::{Choice, Request, SearchWindow, Section, search_field, section_command},
    settings_window::SettingsWindow,
};
use crate::agents::Kind;
use crate::chat_view::Draft;
use crate::i18n::{msg, shortcut, tr};
use crate::platform::shortcuts::{
    SYSTEM, alt_key, defaults, key_name, mac_key, ordered, searchable, words,
};
use crate::platform::unsupported_on;
use crate::speech::Spoken;
use anyhow::{Context as _, Result, ensure};
use gladterm_control::{Action as Cmd, Spec};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    OperatingSystem, Role, ScrollHandle, Subscription, Task, Window, WindowHandle, div, prelude::*,
    px, rgb,
};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::ErrorKind,
    path::PathBuf,
    rc::Rc,
};

// Keep the file's entries verbatim so a save never drops one GladTerm cannot use.
// An action has one key as a string or several as a list. Both can be empty.
type Entries = BTreeMap<String, serde_json::Value>;

/// The keys of an entry, or `None` if it has another form.
fn entry_keys(value: &serde_json::Value) -> Option<Vec<&str>> {
    match value {
        serde_json::Value::String(key) if key.is_empty() => Some(vec![]),
        serde_json::Value::String(key) => Some(vec![key]),
        serde_json::Value::Array(keys) => keys.iter().map(|key| key.as_str()).collect(),
        _ => None,
    }
}

/// A change of the keys of one action.
#[derive(Clone)]
pub(crate) enum Change {
    Set(Vec<String>),
    Add(Vec<String>),
    Remove(Vec<String>),
    /// Put the second key in the place of the first.
    Replace(String, String),
    Reset,
}

#[derive(Clone)]
pub(super) struct Bindings {
    index: HashMap<Modifiers, HashMap<String, Cmd>>,
    /// The working keys of each action, the one for menus first.
    keys: HashMap<Cmd, Vec<String>>,
    custom: HashSet<Cmd>,
    entries: Entries,
    pub(super) os: OperatingSystem,
    error: Option<String>,
}

/// The window shows plus signs between keys, but files hold hyphens. A plus
/// sign at the end is the key itself.
pub(super) fn dashed(key: &str) -> String {
    let (keys, plus) = match key.strip_suffix('+') {
        Some(keys) => (keys, "+"),
        None => (key, ""),
    };
    keys.replace('+', "-") + plus
}

/// The label of a key, in symbols on macOS.
fn shown(key: &str, os: OperatingSystem) -> String {
    if os == OperatingSystem::Mac {
        mac_key(key)
    } else {
        pretty(key)
    }
}

fn pretty(s: &str) -> String {
    let mut label = String::new();
    let ordered = ordered(s);
    let mut rest = ordered.as_str();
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
    // The keys that people press. Layouts report the upper symbol.
    let rest = match rest {
        "{" | "}" if !s.contains("shift-") => {
            label.push_str(tr("Shift+"));
            if rest == "{" { "[" } else { "]" }
        }
        key => key,
    };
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
        "home" => key_name(tr("HOME")),
        "end" => key_name(tr("END")),
        "enter" => key_name(tr("ENTER")),
        "backspace" => key_name(tr("BACKSPACE")),
        "delete" => key_name(tr("DELETE")),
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
    pub(super) fn build(mut entries: Entries, os: OperatingSystem) -> Self {
        let current = |id: &String| Cmd::named(id).map(|cmd| cmd.id());
        let renamed = |id: &&String| current(id).is_some_and(|name| name != *id);
        for old in entries.keys().filter(renamed).cloned().collect::<Vec<_>>() {
            let (name, value) = (current(&old).unwrap(), entries.remove(&old).unwrap());
            entries.entry(name.into()).or_insert(value);
        }
        let mut keys = Self {
            index: HashMap::new(),
            keys: HashMap::new(),
            custom: HashSet::new(),
            entries: Entries::new(),
            os,
            error: None,
        };
        let mut skipped: Vec<_> = entries
            .keys()
            // Editors read "$schema".
            .filter(|id| *id != "$schema" && Cmd::named(id).is_none())
            .map(|id| msg("Unknown action {}.", &[id]))
            .collect();
        // An entry for another system stays in the file and uses no key here.
        for row in Cmd::ALL
            .iter()
            .filter(|row| unsupported_on(os, row.action).is_none())
        {
            let id = row.action.id();
            let Some(value) = entries.get(id) else {
                continue;
            };
            let Some(list) = entry_keys(value) else {
                let e = msg("Invalid shortcut {}", &[value]);
                skipped.push(format!("{id}: {e}"));
                continue;
            };
            if list.is_empty() {
                keys.custom.insert(row.action);
            }
            for key in list {
                match keys.check(row.action, key) {
                    Ok(k) => {
                        keys.insert(row.action, k);
                        keys.custom.insert(row.action);
                    }
                    Err(e) => skipped.push(format!("{id}: {e}")),
                }
            }
        }
        for row in Cmd::ALL {
            if keys.custom.contains(&row.action) {
                continue;
            }
            for key in keys.defaults(row) {
                let k = Keystroke::parse_with_os(&key, os).unwrap();
                if keys.lookup(&k).is_none() {
                    keys.insert(row.action, k);
                }
            }
        }
        if !skipped.is_empty() {
            keys.error = Some(msg("Check keys.json. {}", &[&skipped.join("\n")]));
        }
        keys.entries = entries;
        keys
    }

    fn insert(&mut self, cmd: Cmd, k: Keystroke) {
        let name = k.unparse(self.os);
        let old = self
            .index
            .entry(k.modifiers)
            .or_default()
            .insert(k.key, cmd);
        // A list can name the same key twice.
        if old.is_none() {
            self.keys.entry(cmd).or_default().push(name);
        }
    }

    fn check(&self, cmd: Cmd, key: &str) -> Result<Keystroke> {
        if let Some(reason) = unsupported_on(self.os, cmd) {
            anyhow::bail!(tr(reason));
        }
        let k = Keystroke::parse_with_os(key, self.os)
            .map_err(|_| anyhow::anyhow!(msg("Invalid shortcut {}", &[&key])))?;
        let m = k.modifiers;
        let mac = self.os == OperatingSystem::Mac;
        // Some default keys have only Shift. They can stay beside a new one.
        let default = self
            .defaults(cmd.spec())
            .iter()
            .any(|key| Keystroke::parse_with_os(key, self.os).is_ok_and(|other| other == k));
        ensure!(
            default
                || !k.key.is_empty()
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
            anyhow::bail!(self.assigned(key, other));
        }
        Ok(())
    }

    fn assigned(&self, key: &str, other: Cmd) -> String {
        msg(
            "{} is assigned to {}. Clear it there first.",
            &[&shown(key, self.os), &tr(other.spec().title)],
        )
    }

    fn path() -> Result<PathBuf> {
        Ok(crate::plugin_paths::config_dir()?.join("keys.json"))
    }

    /// `None` without a file.
    pub(super) fn saved(os: OperatingSystem) -> Result<Option<Self>> {
        if Self::path()?.try_exists()? {
            Self::read(os).map(Some)
        } else {
            Ok(None)
        }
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

    /// The command of a key that was pressed.
    pub(super) fn pressed(&self, e: &KeyDownEvent) -> Option<Cmd> {
        self.lookup(&e.keystroke)
            .filter(|_| !crate::platform::input::types_with_alt_gr(e))
    }

    /// Read a key as a person types it. Returns the form that keys.json uses.
    pub(super) fn normal(&self, key: &str) -> Result<String> {
        // GPUI reads a capital letter as Shift. In the window it is only a label.
        Keystroke::parse_with_os(&dashed(&key.to_ascii_lowercase()), self.os)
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

    pub(super) fn is_custom(&self, cmd: Cmd) -> bool {
        self.custom.contains(&cmd)
    }

    /// The keys that work now, the one for menus first.
    pub(super) fn keys(&self, cmd: Cmd) -> &[String] {
        self.keys.get(&cmd).map_or(&[], Vec::as_slice)
    }

    /// The keys after a reset. macOS has its own. An action that this system
    /// lacks has none, so it neither takes a key nor keeps it from others.
    pub(super) fn defaults(&self, row: &Spec) -> Vec<String> {
        if unsupported_on(self.os, row.action).is_some() {
            return vec![];
        }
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

    /// The key for menus and buttons.
    pub(super) fn label(&self, cmd: Cmd) -> String {
        self.labels(cmd).next().unwrap_or_default()
    }

    fn labels(&self, cmd: Cmd) -> impl Iterator<Item = String> {
        self.keys(cmd).iter().map(|key| shown(key, self.os))
    }

    /// The first keys of an action, as people may type them in a search.
    pub(super) fn search_text(&self, cmd: Cmd, count: usize) -> String {
        let keys = self.keys(cmd).iter().take(count);
        let texts = keys.map(|key| match self.os {
            OperatingSystem::Mac => format!("{} {}", searchable(mac_key(key)), pretty(key)),
            _ => pretty(key),
        });
        texts.collect::<Vec<_>>().join(" ")
    }

    fn change(&self, cmd: Cmd, change: Change) -> Result<Self> {
        let mut entries = self.entries.clone();
        let mut keys = self.keys(cmd).to_vec();
        match change {
            Change::Set(list) => keys = list,
            Change::Add(list) => keys.extend(list),
            Change::Remove(list) => {
                if let Some(key) = list.iter().find(|key| !keys.contains(key)) {
                    anyhow::bail!("{} has no key {key}. See gladterm shortcut list.", cmd.id());
                }
                keys.retain(|key| !list.contains(key));
            }
            Change::Replace(old, new) => {
                // Another window can have removed the old one.
                match keys.iter_mut().find(|key| **key == old) {
                    Some(key) => *key = new,
                    None => keys.push(new),
                }
            }
            Change::Reset => {
                for key in self.defaults(cmd.spec()) {
                    let k = Keystroke::parse_with_os(&key, self.os).unwrap();
                    self.unassigned(cmd, &key, &k)?;
                }
                entries.remove(cmd.id());
                return Ok(Self::build(entries, self.os));
            }
        }
        for key in &keys {
            self.check(cmd, key)?;
        }
        let mut seen = HashSet::new();
        keys.retain(|key| seen.insert(key.clone()));
        // One key stays a string, which older versions read too.
        let entry = match keys.as_slice() {
            [] => "".into(),
            [key] => key.as_str().into(),
            _ => keys.into(),
        };
        entries.insert(cmd.id().to_owned(), entry);
        Ok(Self::build(entries, self.os))
    }

    pub(super) fn save(&mut self, cmds: &[Cmd], change: Change) -> Result<()> {
        // Apply only this change to disk so a second window keeps its edits.
        let mut updated = Self::read(self.os)
            .map_err(|e| anyhow::anyhow!(msg("Check keys.json. {}", &[&format_args!("{e:#}")])))?;
        for &cmd in cmds {
            updated = updated.change(cmd, change.clone())?;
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
        if Self::read(self.os).is_err() {
            let path = Self::path()?;
            crate::platform::files::backup(&path, &fs::read(&path)?)?;
        }
        self.persist(Self::build(Entries::new(), self.os))
            .map_err(|e| anyhow::anyhow!(msg("Check keys.json. {}", &[&e])))
    }

    fn persist(&mut self, updated: Self) -> Result<()> {
        let data = serde_json::to_vec_pretty(&updated.entries)?;
        crate::theme::write(&Self::path()?, &data, true)?;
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
    pub(super) fn reload_keys(
        &mut self,
        read: Result<Option<Bindings>>,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let Some(mut keys) = read? else {
            return Ok(());
        };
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

    /// The key of an action for a menu outside of this module.
    pub(crate) fn key_label(&self, action: Cmd) -> String {
        self.keys.label(action)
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
        "Return to the same live terminal with F6. There, Shift+F6 sends F6 to the program.",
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
        "Switch hosts",
        "Sessions",
        "Use a trusted SSH profile. Each host owns its own processes and directories.",
    ),
    (
        "Return to a running command",
        "Sessions",
        "Choose Detach pane in the command palette. Open its session again to continue.",
    ),
    (
        "Review an approval",
        "Notifications",
        "Check the original application before deciding. Notifications never approve a request.",
    ),
    (
        "Automate this window",
        "CLI",
        "Run gladterm cli list in a shell and gladterm actions to discover commands.",
    ),
];

/// The key of a topic. Symbols need no translation.
fn guide_key(key: &'static str) -> &'static str {
    match shortcut(key) {
        same if same == key => shortcut(tr(key)),
        symbols => symbols,
    }
}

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
    views: Vec<(String, Option<PathBuf>)>,
    /// Labels and launcher entries of the installed agents.
    agents: Vec<(String, String)>,
    rows: Vec<Row>,
    selected: usize,
    keyboard_cursor: bool,
    scroll: ScrollHandle,
    pub(super) feedback: Option<Result<Cmd, String>>,
    disabled: HashMap<Cmd, &'static str>,
    /// Default keys that another action has, for the shortcuts page.
    taken: HashMap<Cmd, String>,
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
        self.taken.clear();
        if self.mode == Cmd::Keys {
            for (key, cmd, other) in keys.conflicts() {
                let note = self.taken.entry(cmd).or_default();
                if !note.is_empty() {
                    note.push('\n');
                }
                note.push_str(&keys.assigned(&key, other));
            }
        }
        let query = self.input.read(cx).text().trim().to_lowercase();
        let hits = |label: String| {
            let text = label.to_lowercase();
            query.split_whitespace().all(|word| text.contains(word))
        };
        self.rows = if self.mode == Cmd::Help {
            GUIDE
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    let text = format!("{} {} {}", tr(r.0), guide_key(r.1), tr(r.2));
                    hits(searchable(text))
                })
                .map(|(i, _)| Row::Guide(i))
                .collect()
        } else {
            let commands = Cmd::ALL
                .iter()
                .filter(|s| crate::platform::unsupported(s.action).is_none())
                .filter(|s| {
                    // Few tabs have these, so the palette hides them elsewhere.
                    self.mode != Cmd::Palette
                        || !matches!(
                            s.action,
                            Cmd::AcpChat
                                | Cmd::ConnectionLog
                                | Cmd::PreviousUserMessage
                                | Cmd::NextUserMessage
                        )
                        || !self.disabled.contains_key(&s.action)
                })
                .filter(|s| {
                    // The user can hide agents that they never start.
                    let entry = match s.action {
                        Cmd::OpenCode => Kind::Acp.get("opencode"),
                        Cmd::Claude => Kind::Tui.get("claude"),
                        Cmd::Codex => Kind::Tui.get("codex"),
                        _ => None,
                    };
                    self.mode != Cmd::Palette || entry.is_none_or(|agent| !agent.off)
                })
                .filter(|s| {
                    let (title, group) = self.labels(s);
                    hits(format!(
                        "{title} {group} {} {} {}",
                        s.action.id(),
                        other_words(s.action),
                        keys.search_text(s.action, usize::MAX)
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
                .filter(|(_, (name, _))| {
                    // Many people know it as Google Antigravity.
                    let maker = match name.starts_with("Antigravity") {
                        true => "Google",
                        false => "",
                    };
                    hits(format!("{} {maker} {name}", tr("Agent")))
                })
                .map(|(i, _)| Row::Agent(i));
            commands.chain(views).chain(agents).collect()
        };
        self.selected = 0;
        self.keyboard_cursor = false;
        self.scroll.scroll_to_item(0);
    }
}

/// What people may type for an action beside its name.
fn other_words(cmd: Cmd) -> String {
    match cmd {
        Cmd::ChooseProject => format!("open folder {}", tr("Open folder")),
        _ => String::new(),
    }
}

impl Palette {
    /// Lua views are read from disk later, so the first frame never waits for them.
    pub(super) fn new(
        mode: Cmd,
        query: &str,
        main: WindowHandle<Tabs>,
        cx: &mut Context<SearchWindow>,
    ) -> Self {
        let hint = if mode == Cmd::Help {
            "Find a topic or shortcut"
        } else {
            "Type a command, shortcut or action ID"
        };
        let input = search_field("Search", hint, query, cx);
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
                let agents = launcher::acp::offered();
                let choices = agents.tiles().flat_map(launcher::terminal::Tile::choices);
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
            taken: HashMap::new(),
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
            Ok(views) => {
                p.views = views
                    .into_iter()
                    .map(|(name, path)| (name, Some(path)))
                    .collect();
            }
            Err(e) => p.feedback = Some(Err(format!("{e:#}"))),
        }
        for name in crate::packages::docked(cx) {
            if p.views.iter().all(|(other, _)| *other != name) {
                p.views.push((name, None));
            }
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
            .aria_size_of_set(p.rows.len())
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
                    .child(crate::speech::news(tr("No matches. Try a shorter search."))),
            );
        }
        for (i, &row) in p.rows.iter().enumerate() {
            let (title, group, caps, detail, reason, mark) = match row {
                Row::Guide(id) => {
                    let (title, key, detail) = GUIDE[id];
                    (
                        gpui::SharedString::from(tr(title)),
                        "",
                        vec![guide_key(key).to_owned()],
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
                        match p.mode {
                            Cmd::Keys => keys.labels(cmd).collect(),
                            _ => keys.labels(cmd).take(1).collect(),
                        },
                        p.taken.get(&cmd).map(String::as_str),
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
                    vec![],
                    None,
                    None,
                    None,
                ),
                Row::Agent(id) => {
                    let (label, reader) = &p.agents[id];
                    (
                        label.clone().into(),
                        tr("Agent"),
                        vec![],
                        None,
                        p.disabled.get(&Cmd::OpenCode).copied().map(tr),
                        crate::icons::agent_mark(reader, 18.),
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
                            .text_color(rgb(if shortcuts { ui.warning } else { ui.muted }))
                            .child(line.to_owned()),
                    )
                });
            rows = rows.child(
                div()
                    .id(("command", i))
                    .role(Role::ListBoxOption)
                    .aria_label(title.clone())
                    .aria_selected(active)
                    .aria_position_in_set(i)
                    .said_when(active, title)
                    .when(!caps.is_empty(), |d| {
                        d.aria_keyshortcuts(words(caps.join(" ")))
                    })
                    .when_some(reason.or(detail), |d, text| {
                        d.aria_description(words(text.to_owned()))
                    })
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    // Settings lists every action, so its rows are lower.
                    .map(|d| match shortcuts {
                        true => d.py(px(1.)).min_h(px(26.)),
                        false => d.py_2().mb_1(),
                    })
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
                    .when(reason.is_some(), |d| {
                        crate::button::disabled(d).opacity(0.58)
                    })
                    .when_some(mark, |s, mark| s.child(mark))
                    .child(info)
                    .children(caps.into_iter().map(|key| keycap(cx, ui, key, false)))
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
                .max_h(px(88.))
                .overflow_y_scroll();
            footer = footer.child(match result {
                Ok(cmd) => feedback
                    .text_color(rgb(ui.link))
                    .child(crate::speech::news(msg(
                        "Saved  ·  {}",
                        &[&tr(cmd.spec().title)],
                    ))),
                Err(message) => feedback
                    .text_color(rgb(ui.warning))
                    .child(crate::speech::news(message.clone())),
            });
        } else if p.mode == Cmd::Help {
            footer = footer.child(crate::speech::text(tr(
                "Ctrl+Tab   Switch section       Up/Down   Browse       Esc   Close",
            )));
        } else if let Some(&(Row::View(_) | Row::Agent(_))) = p.rows.get(p.selected) {
            footer = footer.child(crate::speech::text(tr(
                "Up/Down   Select      Enter   Run      Esc   Close",
            )));
        } else if let Some(&Row::Command(cmd)) = p.rows.get(p.selected) {
            let s = cmd.spec();
            let message: gpui::SharedString = if p.searches_chat(s.action) {
                tr(Cmd::HistorySearch.spec().detail).into()
            } else if p.mode == Cmd::Keys {
                tr(s.detail).into()
            } else {
                tr(p.disabled.get(&s.action).copied().unwrap_or(s.detail)).into()
            };
            footer = footer.child(crate::speech::text(message)).child(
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
            footer = footer.child(crate::speech::text(tr("Esc   Close")));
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
            Draft::field("Search", "Type a command, shortcut or action ID", cx).localized()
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
            taken: HashMap::new(),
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
        let change = Rc::new(Cell::new(None));
        let chosen = change.clone();
        Dialog::open(
            msg("Press keys for {}", &[&tr(cmd.spec().title)]),
            tr(
                "Ctrl or Alt + key    ·    Delete clears    ·    Backspace resets    ·    Esc cancels",
            ),
            Prompt::Shortcut {
                keys: self
                    .keys
                    .keys(cmd)
                    .iter()
                    .map(|key| (key.clone(), shown(key, self.keys.os)))
                    .collect(),
                selected: 0,
                change,
                os: self.keys.os,
            },
            w,
            cx,
            move |_, _, _, cx| {
                if let Some(change) = chosen.take() {
                    parent.update(cx, |s, cx| s.bind(Some(cmd), change, cx))??;
                }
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
                parent.update(cx, |s, cx| s.bind(None, Change::Reset, cx))??;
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

    fn bind(&mut self, cmd: Option<Cmd>, value: Change, cx: &mut Context<Self>) -> Result<()> {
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
                // The row stays marked behind the dialog and after it.
                self.shortcuts.keyboard_cursor = true;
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
    keycap_frame(cx, ui, listening).map(|d| {
        if text.is_empty() {
            d.child(crate::icon!("keyboard", 16.))
        } else {
            d.child(text)
        }
    })
}

pub(super) fn keycap_frame(cx: &gpui::App, ui: crate::theme::UiColors, listening: bool) -> Div {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OS: OperatingSystem = OperatingSystem::Linux;

    fn build(entries: serde_json::Value) -> Bindings {
        Bindings::build(serde_json::from_value(entries).unwrap(), OS)
    }

    fn set(keys: &[&str]) -> Change {
        Change::Set(keys.iter().map(|&key| key.into()).collect())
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
            for key in keys.defaults(row) {
                assert!(used.insert(key.clone()), "{key} has two actions");
                assert_eq!(bound(&key), Some(row.action), "{key}");
                let k = Keystroke::parse_with_os(&key, mac).unwrap();
                assert!(!k.modifiers.control || k.modifiers.platform || k.key == "tab");
            }
        }
        assert_eq!(keys.label(Cmd::NewTab), "⌘T");
        assert_eq!(keys.keys(Cmd::NewTab), ["cmd-t", "cmd-shift-t"]);
        assert!(keys.conflicts().is_empty());
        assert_eq!(keys.label(Cmd::Settings), "⌘,");
        assert_eq!(bound("cmd-shift-t"), Some(Cmd::NewTab));
        assert_eq!(keys.label(Cmd::Help), "⌘?");
        assert_eq!(keys.label(Cmd::Zoom), "⇧⌘↩");
        assert_eq!(keys.label(Cmd::Next), "⌃⇥");
        assert_eq!(keys.labels(Cmd::Next).nth(1).unwrap(), "⇧⌘]");
        assert_eq!(keys.label(Cmd::Fold), "⌥⌘[");
        assert_eq!(keys.label(Cmd::Fullscreen), "⌃⌘F");
        assert_eq!(bound("cmd-shift-z"), None);
        assert!(keys.check(Cmd::Zoom, "cmd-alt-z").is_ok());
        for reserved in ["cmd-q", "cmd-h", "cmd-alt-d", "cmd-1", "cmd-shift-e", "z"] {
            assert!(keys.check(Cmd::Zoom, reserved).is_err(), "{reserved}");
        }
    }

    #[test]
    fn an_action_that_a_system_lacks_has_no_key_there() {
        let entries = json!({"terminal.primary": "ctrl-alt-v", "tab.new": "ctrl-alt-v"});
        for (os, cmd, key) in [
            (
                OperatingSystem::Windows,
                Cmd::ScreenshotArea,
                "ctrl-shift-s",
            ),
            (OperatingSystem::Windows, Cmd::Primary, "shift-insert"),
            (OperatingSystem::Mac, Cmd::Primary, "shift-insert"),
        ] {
            let keys = Bindings::build(Entries::new(), os);
            assert_eq!(keys.usage(key), (None, false), "{os:?} {key}");
            assert!(keys.keys(cmd).is_empty() && keys.defaults(cmd.spec()).is_empty());
            assert_eq!(keys.search_text(cmd, usize::MAX), "");
            // Such a setting would do nothing.
            let e = keys.change(cmd, set(&["ctrl-alt-v"])).err().unwrap();
            assert!(e.to_string().starts_with("Not available on"), "{e}");

            // A keys.json from Linux keeps its entry, and the key is free.
            let keys = Bindings::build(serde_json::from_value(entries.clone()).unwrap(), os);
            assert_eq!(keys.error, None);
            assert_eq!(keys.usage("ctrl-alt-v").0, Some(Cmd::NewTab));
            assert!(!keys.is_custom(Cmd::Primary) && keys.conflicts().is_empty());
            assert_eq!(keys.source(), entries);
        }
        let windows = Bindings::build(Entries::new(), OperatingSystem::Windows);
        let add = Change::Add(vec!["ctrl-shift-s".into()]);
        let windows = windows.change(Cmd::NewTab, add).unwrap();
        assert_eq!(windows.usage("ctrl-shift-s").0, Some(Cmd::NewTab));
        // Linux has the action and keeps its key.
        assert_eq!(
            bound(&build(json!({})), "ctrl-shift-s"),
            Some(Cmd::ScreenshotArea)
        );
    }

    #[test]
    fn macos_labels_follow_the_order_of_its_menus() {
        for (key, label) in [
            ("alt-cmd-shift-ctrl-x", "⌃⌥⇧⌘X"),
            ("cmd-shift-o", "⇧⌘O"),
            ("cmd-alt-backspace", "⌥⌘⌫"),
            ("alt-delete", "⌥⌦"),
            ("cmd-shift-up", "⇧⌘↑"),
            ("cmd-pageup", "⌘⇞"),
            ("shift-home", "⇧↖"),
            ("cmd-shift-space", "⇧⌘Space"),
            ("cmd--", "⌘-"),
            ("cmd-+", "⌘+"),
            ("cmd-}", "⇧⌘]"),
            ("f5", "F5"),
        ] {
            assert_eq!(shown(key, OperatingSystem::Mac), label);
        }
        assert_eq!(shown("ctrl-shift-o", OS), "Ctrl+Shift+O");
    }

    #[test]
    fn macos_shortcuts_are_found_by_words_and_symbols() {
        let keys = Bindings::build(Entries::new(), OperatingSystem::Mac);
        let text = keys.search_text(Cmd::Zoom, 1).to_lowercase();
        for query in ["cmd", "command", "shift", "cmd+shift+enter", "⌘", "⇧⌘↩"] {
            assert!(text.contains(query), "{query}: {text}");
        }
        let linux = build(json!({}));
        assert_eq!(linux.search_text(Cmd::NewTab, 1), "Ctrl+Shift+T");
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
        assert_eq!(keys.label(Cmd::Fold), "Ctrl+Shift+[");
    }

    #[test]
    fn a_key_saved_for_the_inbox_opens_notifications() {
        let keys = build(json!({"session.inbox":"ctrl-alt-y"}));
        assert_eq!(bound(&keys, "ctrl-alt-y"), Some(Cmd::Notifications));
        assert_eq!(keys.error, None);
        let saved = json!({"session.notifications":"ctrl-alt-y"});
        assert_eq!(keys.source(), saved);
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
        let keys = keys.change(Cmd::NewTab, set(&["ctrl-shift-l"])).unwrap();
        let saved = json!({
            "tab.new": "ctrl-shift-l", "tab.rename": "x", "pane.retired": "ctrl-alt-r",
        });
        assert_eq!(serde_json::to_value(&keys.entries).unwrap(), saved);
        let keys = keys
            .change(Cmd::Rename, set(&["ctrl-alt-n"]))
            .unwrap()
            .change(Cmd::NewTab, Change::Reset)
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
    fn an_action_can_have_several_keys() {
        let keys = build(json!({
            "tab.new": ["ctrl-shift-l", "x", "ctrl-alt-n", "ctrl-shift-l"],
            "pane.zoom": [],
            "tab.rename": ["ctrl-shift-r", 7],
        }));
        assert_eq!(keys.keys(Cmd::NewTab), ["ctrl-shift-l", "ctrl-alt-n"]);
        assert_eq!(keys.label(Cmd::NewTab), "Ctrl+Shift+L");
        assert_eq!(bound(&keys, "ctrl-alt-n"), Some(Cmd::NewTab));
        assert_eq!(bound(&keys, "ctrl-shift-t"), None);
        assert!(keys.is_custom(Cmd::Zoom) && keys.keys(Cmd::Zoom).is_empty());
        assert!(!keys.is_custom(Cmd::Rename));
        let error = keys.error.unwrap();
        assert!(error.contains("tab.new") && error.contains("tab.rename"));
    }

    #[test]
    fn keys_are_added_replaced_and_removed_one_by_one() {
        let add = |keys: &Bindings, cmd, key: &str| keys.change(cmd, Change::Add(vec![key.into()]));
        let entry = |keys: &Bindings, cmd: Cmd| keys.entries[cmd.id()].clone();
        // The defaults stay, also one that has only Shift.
        let keys = add(&build(json!({})), Cmd::Primary, "ctrl-alt-v").unwrap();
        assert_eq!(
            entry(&keys, Cmd::Primary),
            json!(["shift-insert", "ctrl-alt-v"])
        );
        assert!(keys.error.is_none());
        assert!(add(&keys, Cmd::NewTab, "shift-insert").is_err());
        assert!(add(&keys, Cmd::NewTab, "ctrl-alt-v").is_err());
        assert!(add(&keys, Cmd::NewTab, "shift-f2").is_err());

        let replace = Change::Replace("shift-insert".into(), "ctrl-alt-n".into());
        let keys = keys.change(Cmd::Primary, replace).unwrap();
        assert_eq!(keys.keys(Cmd::Primary), ["ctrl-alt-n", "ctrl-alt-v"]);
        let remove = |keys: &Bindings, key: &str| {
            keys.change(Cmd::Primary, Change::Remove(vec![key.into()]))
        };
        assert!(remove(&keys, "ctrl-alt-z").is_err());
        let keys = remove(&keys, "ctrl-alt-n").unwrap();
        assert_eq!(entry(&keys, Cmd::Primary), json!("ctrl-alt-v"));
        let keys = remove(&keys, "ctrl-alt-v").unwrap();
        assert_eq!(entry(&keys, Cmd::Primary), json!(""));
        assert!(keys.keys(Cmd::Primary).is_empty());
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
            ("Ctrl+Shift+T", "ctrl-shift-t"),
            ("ctrl+shift-t", "ctrl-shift-t"),
            // The plus and minus keys themselves
            ("ctrl-+", "ctrl-+"),
            ("Ctrl++", "ctrl-+"),
            ("ctrl+alt++", "ctrl-alt-+"),
            ("ctrl+-", "ctrl--"),
        ] {
            assert_eq!(keys.normal(typed).unwrap(), key);
        }
        for bad in [
            "ctrl+", "ctrl+t+", "ctrl+foo", "ctrl-foo", "ctrl", "", "ctrl-f99",
        ] {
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
        let record = |keys: &Bindings, cmd, key: &str| keys.change(cmd, set(&[key]));
        assert!(record(&keys, Cmd::NewTab, "ctrl-shift-f").is_err());
        assert!(record(&keys, Cmd::NewTab, "ctrl-shift-t").is_err());
        assert!(record(&keys, Cmd::NewTab, "x").is_err());
        assert!(keys.change(Cmd::NewTab, Change::Reset).is_err());
        let keys = keys.change(Cmd::Find, set(&[])).unwrap();
        let keys = record(&keys, Cmd::NewTab, "ctrl-shift-f").unwrap();
        assert_eq!(bound(&keys, "ctrl-shift-f"), Some(Cmd::NewTab));
        assert_eq!(keys.label(Cmd::Find), "");
        // Recording the key an action already has is not a conflict.
        assert!(record(&keys, Cmd::NewTab, "ctrl-shift-f").is_ok());
    }
}
