//! `gladterm settings`
use super::{Answer, Order};
use crate::{
    agents::{Agent, Kind},
    fonts::{Cjk, MONO},
    i18n::Language,
    tabs::{
        Tabs,
        preferences::{
            Control, agent_program,
            catalog::{CATALOG, Field, Widget},
            check_agent, outside,
        },
        settings_window::{self, SettingsWindow},
    },
    theme::{
        Appearance, ClosePolicy, CursorShape, MinimumContrast, Preferences, TerminalEngine,
        file_icons::Library as Icons,
        library::{FOLLOW, Layer, Library},
    },
};
use anyhow::{Context as _, Result, ensure};
use gladterm_control::{
    commands::{
        Code, Failure, FilePath, Nothing,
        settings::{
            AcpCheck, AgentEntries, AgentEntry, Applies, Exported, Font, FontList, InWindow, Page,
            Setting, SettingChange, SettingChanges, SettingList, hide_secrets,
        },
    },
    permission::Rule,
};
use gpui::{AppContext as _, Context, Task, Window};
use serde_json::{Map, Value, json};
use std::{fs, io::ErrorKind, path::Path};

/// Larger than any settings file.
const LIMIT: u64 = 1024 * 1024;

/// The settings that settings.json does not hold.
fn elsewhere(control: Control) -> Option<&'static str> {
    Some(match control {
        Control::Agents => "Use gladterm settings agents.",
        Control::Connections => "Use gladterm host.",
        Control::Adapters => "Use gladterm plugin.",
        Control::Bindings => "Use gladterm shortcut.",
        Control::AgentPermissions => "Use gladterm permission.",
        Control::Indexes => "Use gladterm search.",
        Control::ResetLayout => "Use gladterm layout.",
        Control::About | Control::CheckNow => "Use gladterm update.",
        _ => return None,
    })
}

fn applies(control: Control) -> Applies {
    match control {
        Control::RestoreLayout
        | Control::ResumeAgents
        | Control::RestoreWindows
        | Control::RememberWindow
        | Control::DefaultSidebar => Applies::NextStart,
        _ => Applies::Now,
    }
}

/// A name in settings.json with its place in the Settings window.
struct Entry {
    key: &'static str,
    control: Control,
    page: Page,
    /// Its position among the values of the field.
    index: usize,
}

fn entries() -> impl Iterator<Item = Entry> {
    CATALOG.pages.iter().flat_map(|section| {
        let page = page_name(section.id);
        section
            .fields()
            .filter(|(control, _)| elsewhere(*control).is_none())
            .flat_map(move |(control, _)| {
                let keys = control.spec().value.split_whitespace().enumerate();
                keys.map(move |(index, key)| Entry {
                    key,
                    control,
                    page,
                    index,
                })
            })
    })
}

fn page_name(page: settings_window::Page) -> Page {
    use settings_window::Page as From;
    match page {
        From::Appearance => Page::Appearance,
        From::Language => Page::Language,
        From::Fonts => Page::Fonts,
        From::Acp => Page::Acp,
        From::Hosts => Page::Hosts,
        From::Plugins => Page::Plugins,
        From::Keys => Page::Keys,
        From::Terminal => Page::Terminal,
        From::Search => Page::Search,
        From::Tools => Page::Tools,
        From::Permissions => Page::Permissions,
        From::About => Page::About,
    }
}

fn find(name: &str) -> Result<Entry, Failure> {
    if let Some(entry) = entries().find(|entry| entry.key == name) {
        return Ok(entry);
    }
    let other = serde_json::from_value::<Control>(name.into())
        .ok()
        .filter(|control| CATALOG.fields.contains_key(control));
    let hint = match other {
        Some(control) => match elsewhere(control) {
            Some(hint) => hint.to_owned(),
            None => format!("Its settings are {}.", control.spec().value),
        },
        None => "See gladterm settings list.".into(),
    };
    Err(Failure::missing(format!("No setting {name:?}. {hint}")))
}

fn names<T: serde::Serialize>(all: &[T]) -> Vec<String> {
    let name = |item| match serde_json::to_value(item) {
        Ok(Value::String(name)) => name,
        _ => unreachable!("choices have names"),
    };
    all.iter().map(name).collect()
}

/// The saved settings and what they can refer to.
struct Saved {
    values: Map<String, Value>,
    defaults: Map<String, Value>,
    themes: Library,
    icons: Icons,
}

impl Saved {
    fn load() -> Result<Self> {
        Ok(Self {
            values: outside::values(&Preferences::load()?),
            defaults: outside::values(&Preferences::default()),
            themes: Library::load()?,
            icons: Icons::load()?,
        })
    }

    fn kind(&self, entry: &Entry) -> (&'static str, Vec<String>) {
        let themes = |layer| {
            let follow = (layer == Layer::Editor).then(|| FOLLOW.to_owned());
            let list = self.themes.list(layer).map(|(id, _)| id.clone());
            ("theme", follow.into_iter().chain(list).collect())
        };
        match entry.control {
            Control::Mode => ("choice", names(&[Appearance::Light, Appearance::Dark])),
            Control::Scheme => themes(Layer::Ui),
            Control::TerminalTheme => themes(Layer::Terminal),
            Control::EditorTheme => themes(Layer::Editor),
            Control::FileIcons => ("icons", self.icons.list().map(|(id, _)| id).collect()),
            Control::Language => ("choice", names(Language::ALL)),
            Control::Cjk => ("choice", names(&Cjk::ALL)),
            Control::CursorShape => ("choice", names(&CursorShape::ALL)),
            Control::MinimumContrast => ("choice", names(&MinimumContrast::ALL)),
            Control::TerminalEngine => ("choice", names(&TerminalEngine::ALL)),
            Control::AgentLayout
            | Control::AgentRead
            | Control::AgentInput
            | Control::AgentManage => ("choice", names(&Rule::ALL)),
            Control::CloseTab | Control::CloseWindow => ("choice", names(&ClosePolicy::ALL)),
            Control::ScreenshotFolder => ("folder", vec![]),
            Control::NotificationSound => ("sound", vec![]),
            _ => match self.defaults[entry.key] {
                Value::Bool(_) => ("boolean", names_of_bool()),
                Value::Number(_) => ("integer", vec![]),
                Value::Array(_) => ("fonts", vec![]),
                _ => ("font", vec![]),
            },
        }
    }

    fn setting(&self, entry: &Entry) -> Setting {
        let spec = entry.control.spec();
        let (kind, values) = self.kind(entry);
        let role = match entry.control {
            Control::Font => Some(entry.index % spec.options.len()),
            control => control.font_role().map(|face| face as usize),
        };
        let mut label = spec.title.clone();
        if kind == "fonts" {
            label = "Second and third font".into();
        }
        if let Some(role) = role {
            label = format!("{} · {label}", Control::Font.spec().options[role]);
        }
        Setting {
            setting: entry.key.into(),
            page: entry.page,
            label,
            description: describe(spec, kind),
            kind: kind.into(),
            values,
            min: spec.range.map(|range| range[0]),
            max: spec.range.map(|range| range[1]),
            default: self.defaults[entry.key].clone(),
            value: self.values[entry.key].clone(),
            applies: applies(entry.control),
        }
    }
}

fn names_of_bool() -> Vec<String> {
    ["true", "false"].map(str::to_owned).to_vec()
}

fn describe(spec: &Field, kind: &str) -> String {
    let more = match (kind, spec.widget) {
        ("boolean", Widget::Choice) => {
            format!(
                " true is {}, false is {}.",
                spec.options[1], spec.options[0]
            )
        }
        ("font", _) => " See gladterm settings fonts.".into(),
        ("fonts", _) => " Up to two names with a comma, empty for automatic.".into(),
        ("folder", _) => " Empty is GladTerm in Pictures.".into(),
        ("sound", _) => {
            let names: Vec<_> = crate::sound::names().collect();
            format!(" {} or the absolute path of such a file.", names.join(", "))
        }
        _ => String::new(),
    };
    format!("{}{more}", spec.description)
}

/// Every word occurs in the name, the label or the search words of Settings.
fn matches(setting: &Setting, keywords: &str, text: &str) -> bool {
    let all = format!(
        "{} {} {} {} {keywords}",
        setting.setting,
        setting.label,
        setting.description,
        json!(setting.page).as_str().unwrap_or_default(),
    )
    .to_lowercase();
    let text = text.to_lowercase();
    text.split_whitespace().all(|word| all.contains(word))
}

/// Read the value of `settings set`.
fn value(setting: &Setting, text: &str) -> Result<Value, Failure> {
    let name = &setting.setting;
    let wrong = |want: String| {
        Err(Failure::usage(format!(
            "Use {want} for {name}, not {text:?}."
        )))
    };
    if !setting.values.is_empty() && !setting.values.iter().any(|value| value == text) {
        return wrong(setting.values.join(", "));
    }
    Ok(match setting.kind.as_str() {
        "boolean" => (text == "true").into(),
        "integer" => {
            let (min, max) = (setting.min.unwrap_or(0), setting.max.unwrap_or(u8::MAX));
            match text.parse::<u8>() {
                Ok(number) if (min..=max).contains(&number) => number.into(),
                _ => return wrong(format!("a number from {min} to {max}")),
            }
        }
        "fonts" => {
            let mut fonts: Vec<_> = text.split(',').map(str::trim).collect();
            if fonts.len() > 2 {
                return wrong("up to two fonts".into());
            }
            fonts.resize(2, "");
            json!(fonts)
        }
        "folder" => {
            if !text.is_empty() && !(Path::new(text).is_absolute() && Path::new(text).is_dir()) {
                return wrong("the absolute path of an existing folder".into());
            }
            text.into()
        }
        "sound" => {
            if !crate::sound::names().any(|name| name == text)
                && !(Path::new(text).is_absolute() && Path::new(text).is_file())
            {
                let names: Vec<_> = crate::sound::names().collect();
                return wrong(format!(
                    "{} or the absolute path of an existing file",
                    names.join(", ")
                ));
            }
            text.into()
        }
        _ => text.into(),
    })
}

fn changes([old, new]: [Preferences; 2]) -> SettingChanges {
    let (before, after) = (outside::values(&old), outside::values(&new));
    let changes = entries()
        .filter(|entry| before[entry.key] != after[entry.key])
        .map(|entry| SettingChange {
            setting: entry.key.into(),
            old: before[entry.key].clone(),
            new: after[entry.key].clone(),
            applies: applies(entry.control),
        })
        .collect();
    SettingChanges { changes }
}

/// Print the content or write it to a file.
pub(super) fn export(content: Value, file: Option<FilePath>, replace: bool) -> Result<Exported> {
    let Some(FilePath(path)) = file else {
        return Ok(Exported {
            path: None,
            content: Some(content),
        });
    };
    ensure!(
        replace || !Path::new(&path).try_exists()?,
        "{path} exists. Add --replace to overwrite it."
    );
    crate::theme::write(
        Path::new(&path),
        &serde_json::to_vec_pretty(&content)?,
        replace,
    )
    .with_context(|| format!("Cannot write {path}"))
    .map_err(|e| anyhow::anyhow!("{e:#}"))?;
    Ok(Exported {
        path: Some(path),
        content: None,
    })
}

/// Name the file or folder if it is missing or cannot be read.
pub(super) fn found(path: &str) -> Result<fs::Metadata, Failure> {
    fs::metadata(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => Failure::missing(format!("{path} does not exist.")),
        _ => Failure::new(Code::Failed, format!("Cannot read {path} ({e}).")),
    })
}

/// Read a file from another person or program.
pub(super) fn import(FilePath(path): FilePath) -> Result<String> {
    let info = found(&path)?;
    ensure!(
        info.is_file() && info.len() <= LIMIT,
        "{path} is not a file of up to 1 MiB."
    );
    Ok(fs::read_to_string(&path)?)
}

fn parse(text: &str) -> Result<Map<String, Value>> {
    let mut values: Map<String, Value> = serde_json::from_str(text)
        .map_err(|e| anyhow::anyhow!("The file is not a JSON object with settings. {e}"))?;
    values.remove("$schema");
    for key in values.keys() {
        find(key)?;
    }
    Ok(values)
}

fn describe_agent(kind: Kind, agent: &Agent) -> AgentEntry {
    let command: Vec<_> = std::iter::once(&agent.program)
        .chain(&agent.args)
        .cloned()
        .collect();
    AgentEntry {
        id: agent.id.clone(),
        name: agent.name.clone(),
        command: hide_secrets(&command),
        custom: kind.changed(agent),
        logo: !agent.svg.trim().is_empty(),
        off: agent.off,
    }
}

fn known_agent(kind: Kind, id: &str) -> Result<Agent, Failure> {
    kind.resolve(id).ok_or_else(|| {
        Failure::missing(format!(
            "No {} agent {id:?}. See gladterm settings agents.",
            kind.title()
        ))
    })
}

/// A damaged file must not look like an empty list.
fn agents_readable(kind: Kind) -> Result<()> {
    match kind.error() {
        Some(error) => Err(anyhow::Error::msg(error)),
        None => Ok(()),
    }
}

impl Tabs {
    pub(super) fn settings_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {
                text,
                page,
                changed,
            } => Answer::background(
                async move {
                    let saved = Saved::load()?;
                    let settings = entries()
                        .filter(|entry| page.is_none_or(|page| page == entry.page))
                        .map(|entry| (saved.setting(&entry), entry.control))
                        .filter(|(setting, control)| {
                            let keywords = &control.spec().keywords;
                            (!changed || setting.value != setting.default)
                                && text
                                    .as_ref()
                                    .is_none_or(|text| matches(setting, keywords, text))
                        })
                        .map(|(setting, _)| setting)
                        .collect();
                    Ok(SettingList { settings })
                },
                cx,
            ),
            InWindow::Get { setting } => {
                let entry = find(&setting)?;
                Answer::background(async move { Ok(Saved::load()?.setting(&entry)) }, cx)
            }
            InWindow::Set { values } => {
                // The path of a folder or sound can be on a slow disk.
                let change = cx.background_spawn(async move {
                    let saved = Saved::load()?;
                    let mut changed = Map::new();
                    for item in values {
                        let (name, text) = item.split_once('=').ok_or_else(|| {
                            Failure::usage(format!("Write SETTING=VALUE, not {item:?}."))
                        })?;
                        let setting = saved.setting(&find(name)?);
                        if changed
                            .insert(name.to_owned(), value(&setting, text)?)
                            .is_some()
                        {
                            return Err(Failure::usage(format!("{name} occurs twice.")).into());
                        }
                    }
                    if changed.is_empty() {
                        return Err(Failure::usage("Name a setting, such as font_size=16.").into());
                    }
                    Ok(Change::Set(changed))
                });
                self.change_settings(order, change, w, cx)
            }
            InWindow::Reset {
                settings,
                page,
                all,
            } => {
                let ways = [!settings.is_empty(), page.is_some(), all];
                if ways.into_iter().filter(|way| *way).count() != 1 {
                    return Err(Failure::usage("Name settings, or use --page or --all.").into());
                }
                if all {
                    return self.change_settings(order, Task::ready(Ok(Change::ResetAll)), w, cx);
                }
                let mut defaults = outside::values(&Preferences::default());
                let mut reset = Map::new();
                if let Some(page) = page {
                    for entry in entries().filter(|entry| entry.page == page) {
                        reset.insert(entry.key.into(), defaults[entry.key].take());
                    }
                    if reset.is_empty() {
                        return Err(Failure::usage(
                            "This page has no settings with defaults. For keys use gladterm shortcut reset.",
                        )
                        .into());
                    }
                }
                for name in settings {
                    find(&name)?;
                    if !reset.contains_key(&name) {
                        let value = defaults[&name].take();
                        reset.insert(name, value);
                    }
                }
                self.change_settings(order, Task::ready(Ok(Change::Load(reset))), w, cx)
            }
            InWindow::Export { file, replace } => Answer::background(
                async move {
                    // Permissions that the user gave to agents stay here.
                    let mut values = outside::values(&Preferences::load()?);
                    values.retain(|name, _| find(name).is_ok());
                    export(values.into(), file, replace)
                },
                cx,
            ),
            InWindow::Import { file } => {
                let text = cx.background_spawn(async move { import(file) });
                let caller = self.caller(order, cx)?;
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let values = parse(&text.await?)?;
                    let agent = caller.await?.agent;
                    tabs.update_in(cx, |tabs, w, cx| {
                        tabs.save_settings(agent.is_some(), Change::Load(values), w, cx)
                    })?
                });
                Answer::later(task, cx)
            }
            InWindow::Open { page } => {
                let page = page.and_then(|page| {
                    let mut pages = CATALOG.pages.iter().map(|section| section.id);
                    pages.find(|id| page_name(*id) == page)
                });
                let opened = self.settings(page, None, order.focus, w, cx);
                let task = cx.spawn_in(w, async move |_, cx| {
                    opened.recv().await??;
                    cx.update(|_, cx| {
                        let shown = SettingsWindow::find(cx)
                            .and_then(|s| s.read(cx).ok().map(|s| s.page))
                            .context("The Settings window closed.")?;
                        ensure!(
                            page.is_none_or(|page| page == shown),
                            "Settings has an unfinished edit or question. Finish it there first."
                        );
                        Ok(Nothing)
                    })?
                });
                Answer::later(task, cx)
            }
            InWindow::Fonts { text, monospace } => {
                let system = cx.text_system().clone();
                Answer::background(
                    async move {
                        let fixed = crate::platform::fonts::monospace();
                        let text = text.unwrap_or_default().to_lowercase();
                        let fonts = system
                            .all_font_names()
                            .into_iter()
                            .filter(|name| name.to_lowercase().contains(&text))
                            .map(|name| Font {
                                monospace: fixed.contains(&name) || MONO.contains(&name.as_str()),
                                name,
                            })
                            .filter(|font| !monospace || font.monospace)
                            .collect();
                        Ok(FontList { fonts })
                    },
                    cx,
                )
            }
            InWindow::Agents { tui } => {
                let kind = kind(tui);
                agents_readable(kind)?;
                let agents = kind.entries();
                Answer::now(AgentEntries {
                    agents: agents.iter().map(|a| describe_agent(kind, a)).collect(),
                })
            }
            InWindow::SetAgent {
                id,
                name,
                svg,
                no_svg,
                on,
                off,
                tui,
                command,
            } => {
                let kind = kind(tui);
                if on && off {
                    return Err(Failure::usage("Choose one of --on and --off.").into());
                }
                if svg.is_some() && no_svg {
                    return Err(Failure::usage("Choose one of --svg and --no-svg.").into());
                }
                if !kind.valid_id(&id) {
                    return Err(Failure::usage(format!(
                        "{id:?} cannot be the ID of an agent. Use letters, digits, dots, hyphens and underscores, with a letter or digit first. The ending .lua is taken, and so are codex and claude without --tui."
                    ))
                    .into());
                }
                agents_readable(kind)?;
                if let Some(name) = &name
                    && (name.trim().is_empty() || name.contains(char::is_control))
                {
                    return Err(Failure::usage("The name of an agent is one line of text.").into());
                }
                let program = command.first().cloned();
                let work: gpui::Task<Result<_>> = cx.background_spawn(async move {
                    // Without a command, the program can be missing here.
                    if let Some(program) = program {
                        agent_program(&program)?;
                    }
                    Ok(match svg {
                        Some(file) => Some(import(file)?.into()),
                        None => no_svg.then(Default::default),
                    })
                });
                let task = cx.spawn(async move |_, cx| {
                    let svg = work.await?;
                    cx.update(|cx| {
                        agent_unlocked(kind, &id, cx)?;
                        let saved = kind.update(&id, |current| {
                            let mut agent = current.unwrap_or_else(|| Agent {
                                name: id.clone(),
                                id: id.clone(),
                                ..Default::default()
                            });
                            if let Some((program, args)) = command.split_first() {
                                agent.program.clone_from(program);
                                agent.args = args.to_vec();
                            } else if agent.program.is_empty() {
                                return Err(Failure::usage(
                                    "A new agent needs its command, such as -- my-agent --acp.",
                                )
                                .into());
                            }
                            agent.name = name.unwrap_or(agent.name);
                            agent.svg = svg.unwrap_or(agent.svg);
                            agent.off = off || agent.off && !on;
                            agent.validate(kind)?;
                            Ok(Some(agent))
                        })?;
                        show_agent(kind, &id, cx);
                        Ok(describe_agent(kind, &saved.unwrap()))
                    })
                });
                Answer::later(task, cx)
            }
            InWindow::RemoveAgent { id, tui } => {
                let kind = kind(tui);
                agents_readable(kind)?;
                agent_unlocked(kind, &id, cx)?;
                if kind.place(&id).is_none() {
                    known_agent(kind, &id)?;
                    return Err(Failure::missing(format!(
                        "{id} is built in and has no saved changes."
                    ))
                    .into());
                }
                kind.remove(&id)?;
                show_agent(kind, &id, cx);
                Answer::now(Nothing)
            }
            InWindow::CheckAgent { id } => {
                agents_readable(Kind::Acp)?;
                let agent = known_agent(Kind::Acp, &id)?;
                let helper = self.launchers.as_ref().map(|dir| dir.join("gladterm-acp"));
                Answer::background(
                    async move {
                        let message = check_agent(helper, agent)?;
                        Ok(AcpCheck { message })
                    },
                    cx,
                )
            }
        }
    }
}

enum Change {
    /// Also require installed fonts, like the fields in Settings.
    Set(Map<String, Value>),
    /// Accept what the file editor of Settings accepts.
    Load(Map<String, Value>),
    ResetAll,
}

/// What agents may do. They must not change it, whatever they may otherwise do.
fn protected(name: &str) -> bool {
    name.starts_with("agent_")
        || matches!(name, "enabled_plugins" | "plugin_parts" | "plugin_programs")
}

fn check_protected(old: &Map<String, Value>, new: &Map<String, Value>) -> Result<(), Failure> {
    match new
        .iter()
        .find(|(name, value)| protected(name) && old.get(*name) != Some(value))
    {
        Some((name, _)) => Err(Failure::denied(format!(
            "An agent cannot change {name}. Ask the user to open Settings."
        ))),
        None => Ok(()),
    }
}

impl Tabs {
    fn change_settings(
        &self,
        order: &Order,
        change: Task<Result<Change>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let caller = self.caller(order, cx)?;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let agent = caller.await?.agent;
            let change = change.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                tabs.save_settings(agent.is_some(), change, w, cx)
            })?
        });
        Answer::later(task, cx)
    }

    fn save_settings(
        &mut self,
        agent: bool,
        change: Change,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<SettingChanges> {
        let (values, fonts) = match change {
            Change::Set(values) => (values, true),
            Change::Load(values) => (values, false),
            Change::ResetAll => {
                ensure!(
                    SettingsWindow::find(cx).is_none(),
                    "Close the Settings window first."
                );
                let new = Preferences::default();
                let old = match Preferences::load() {
                    Ok(old) => old,
                    // The file could hold rules for agents.
                    Err(e) if agent => return Err(e),
                    Err(_) => new.clone(),
                };
                if agent {
                    // A newer version may have saved a rule for agents there.
                    if let Some(notice) = old.kept_notice() {
                        return Err(Failure::new(Code::Denied, notice).into());
                    }
                    check_protected(&outside::values(&old), &outside::values(&new))?;
                }
                self.reset_settings(w, cx)?;
                self.share_keys(w, cx);
                return Ok(changes([old, new]));
            }
        };
        if agent {
            check_protected(&outside::values(&Preferences::load()?), &values)?;
        }
        self.set_preferences(values, fonts, agent, w, cx)
            .map(changes)
    }
}

fn kind(tui: bool) -> Kind {
    if tui { Kind::Tui } else { Kind::Acp }
}

fn agent_unlocked(kind: Kind, id: &str, cx: &gpui::App) -> Result<()> {
    let editing = SettingsWindow::find(cx)
        .and_then(|s| s.read(cx).ok())
        .is_some_and(|s| s.edits_agent(kind, id, cx));
    ensure!(
        !editing,
        "Settings has unsaved edits of this agent. Save or cancel them there first."
    );
    Ok(())
}

fn show_agent(kind: Kind, id: &str, cx: &mut gpui::App) {
    if let Some(settings) = SettingsWindow::find(cx) {
        let _ = settings.update(cx, |s, w, cx| s.show_agent(kind, id, w, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> Saved {
        let defaults = outside::values(&Preferences::default());
        Saved {
            values: defaults.clone(),
            defaults,
            themes: Library::default(),
            icons: Icons::default(),
        }
    }

    #[test]
    fn every_setting_has_a_name_a_kind_and_a_usable_default() {
        let saved = saved();
        let mut names: Vec<_> = entries().map(|entry| entry.key).collect();
        names.sort_unstable();
        let mut all: Vec<_> = saved.defaults.keys().map(String::as_str).collect();
        // Agents have their own group and Files its own buttons.
        all.retain(|name| {
            !matches!(
                *name,
                "agent_permissions"
                    | "enabled_plugins"
                    | "plugin_parts"
                    | "plugin_programs"
                    | "files"
            )
        });
        all.sort_unstable();
        assert_eq!(names, all);
        for entry in entries() {
            let setting = saved.setting(&entry);
            let text = gladterm_control::commands::settings::value_text(&setting.default);
            assert_eq!(value(&setting, &text).unwrap(), setting.default, "{text}");
            let range = setting.min.is_some() && setting.max.is_some();
            assert_eq!(range, setting.kind == "integer", "{}", setting.setting);
            // Settings lists the same number of choices under its own labels.
            let options = entry.control.spec().options.len();
            if setting.kind == "choice" && options > 0 {
                assert_eq!(setting.values.len(), options, "{}", setting.setting);
            }
        }
    }

    /// The JSON Schema that `gladterm settings schema` prints.
    fn schema() -> Value {
        let saved = saved();
        let mut properties = Map::new();
        properties.insert("$schema".into(), json!({"type": "string"}));
        for entry in entries() {
            let setting = saved.setting(&entry);
            let mut rule = match setting.kind.as_str() {
                "boolean" => json!({"type": "boolean"}),
                "integer" => {
                    json!({"type": "integer", "minimum": setting.min, "maximum": setting.max})
                }
                "choice" => json!({"type": "string", "enum": setting.values}),
                "fonts" => json!({
                    "type": "array", "items": {"type": "string"}, "minItems": 2, "maxItems": 2
                }),
                _ => json!({"type": "string"}),
            };
            let mut text = match setting.kind.as_str() {
                "fonts" => format!(
                    "{} Two names, empty for automatic.",
                    entry.control.spec().description
                ),
                "theme" => format!("{} See gladterm theme list.", setting.description),
                "icons" => format!("{} See gladterm icons list.", setting.description),
                _ => setting.description,
            };
            if setting.applies == Applies::NextStart {
                text += " Takes effect when GladTerm starts the next time.";
            }
            if protected(entry.key) {
                text += " An agent cannot change it.";
            }
            rule["title"] = setting.label.into();
            rule["description"] = text.into();
            // The default language is that of the system.
            if entry.control != Control::Language {
                rule["default"] = setting.default;
            }
            properties.insert(entry.key.into(), rule);
        }
        // These have no entry in the list of settings.
        properties.insert(
            "agent_permissions".into(),
            json!({
                "type": "array",
                "items": {"type": "object"},
                "title": Control::AgentPermissions.spec().title,
                "description": "See gladterm permission list. An agent cannot change it.",
                "default": [],
            }),
        );
        properties.insert(
            "enabled_plugins".into(),
            json!({
                "type": "array",
                "items": {"type": "string"},
                "description": "Folders in plugins that may run. An agent cannot change it.",
                "default": [],
            }),
        );
        properties.insert(
            "plugin_parts".into(),
            json!({
                "type": "object",
                "additionalProperties": {"type": "string"},
                "description": "The plugin that draws a part instead of GladTerm. An agent cannot change it.",
                "default": {},
            }),
        );
        properties.insert(
            "plugin_programs".into(),
            json!({
                "type": "object",
                "additionalProperties": {"type": "string"},
                "description": "The copies of plugins whose program you allowed in Plugins. An agent cannot change it.",
                "default": {},
            }),
        );
        properties.insert(
            "files".into(),
            json!({
                "type": "object",
                "description": "How new Files panes show folders. The menus of Files change it.",
            }),
        );
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "GladTerm settings.json",
            "type": "object",
            "properties": properties,
            "additionalProperties": false,
        })
    }

    /// The part of JSON Schema that `schema` uses.
    fn accepts(rule: &Value, value: &Value) -> bool {
        let kind = match value {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "integer",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        let within = |low: &str, high: &str, n: Option<u64>| {
            rule[low].as_u64().is_none_or(|low| n >= Some(low))
                && rule[high].as_u64().is_none_or(|high| n <= Some(high))
        };
        rule["type"] == kind
            && rule["enum"]
                .as_array()
                .is_none_or(|all| all.contains(value))
            && within("minimum", "maximum", value.as_u64())
            && value.as_array().is_none_or(|items| {
                within("minItems", "maxItems", Some(items.len() as u64))
                    && items.iter().all(|item| accepts(&rule["items"], item))
            })
            && value.as_object().is_none_or(|map| {
                rule["properties"].as_object().is_none_or(|known| {
                    map.iter()
                        .all(|(key, value)| known.get(key).is_some_and(|rule| accepts(rule, value)))
                })
            })
    }

    /// `UPDATE_DOCS=1 cargo test schema_file` writes the file.
    #[test]
    fn the_schema_file_is_current() {
        let file =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bin/gladterm/settings.schema.json");
        let schema = schema();
        let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        if std::env::var_os("UPDATE_DOCS").is_some() {
            fs::write(&file, &text).unwrap();
        }
        let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert!(
            saved == schema,
            "Run the test with UPDATE_DOCS=1 or save this as {}\n{text}",
            file.display()
        );
    }

    #[test]
    fn the_schema_accepts_what_the_desktop_reads() {
        let schema = schema();
        let load = |value: &Value| {
            serde_json::from_value::<Preferences>(value.clone())
                .is_ok_and(|options| options.validate().is_ok())
        };
        // GladTerm writes every setting. All of them need a rule.
        let mut full = outside::values(&Preferences::default());
        full.insert("$schema".into(), "./settings.schema.json".into());
        full.insert(
            "agent_permissions".into(),
            json!([{"agent": "Codex", "level": "read"}]),
        );
        let full = Value::Object(full);
        assert!(accepts(&schema, &full) && load(&full));
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            full.as_object().unwrap().len()
        );
        for (name, rule) in schema["properties"].as_object().unwrap() {
            for value in rule["enum"].as_array().into_iter().flatten() {
                assert!(load(&json!({name: value})), "{name}: {value}");
            }
            for limit in ["minimum", "maximum"] {
                if !rule[limit].is_null() {
                    assert!(load(&json!({name: rule[limit]})), "{name}: {limit}");
                }
            }
        }
        for wrong in [
            json!({"font_size": 9}),
            json!({"font_size": 33}),
            json!({"font_size": "16"}),
            json!({"editor_wrap": "on"}),
            json!({"cursor_shape": "round"}),
            json!({"font_fallbacks": ["Inter"]}),
            json!({"font_sizes": 16}),
        ] {
            assert!(!accepts(&schema, &wrong) && !load(&wrong), "{wrong}");
        }
    }

    #[test]
    fn values_are_checked_before_saving() {
        let saved = saved();
        let read = |name: &str, text: &str| value(&saved.setting(&find(name).unwrap()), text);
        assert_eq!(read("font_size", "16").unwrap(), json!(16));
        assert_eq!(read("editor_wrap", "false").unwrap(), json!(false));
        assert_eq!(read("font_fallbacks", "A, B").unwrap(), json!(["A", "B"]));
        assert_eq!(read("font_fallbacks", "").unwrap(), json!(["", ""]));
        assert_eq!(read("cjk", "jp").unwrap(), json!("jp"));
        assert_eq!(read("notification_sound", "off").unwrap(), json!("off"));
        for (name, text) in [
            ("font_size", "9"),
            ("font_size", "300"),
            ("editor_wrap", "on"),
            ("font_fallbacks", "A,B,C"),
            ("terminal_theme", "none"),
            ("cursor_shape", "round"),
            ("screenshot_folder", "Pictures"),
            ("notification_sound", "chime.wav"),
        ] {
            assert!(read(name, text).is_err(), "{name}={text}");
        }
    }

    #[test]
    fn agent_commands_line_up_after_wide_names() {
        use gladterm_control::commands::Reply;
        let agents = [("one", "助手"), ("two", "Test")].map(|(id, name)| {
            describe_agent(
                Kind::Acp,
                &Agent {
                    id: id.into(),
                    name: name.into(),
                    program: "chat".into(),
                    ..Default::default()
                },
            )
        });
        let table = AgentEntries {
            agents: agents.into(),
        }
        .text();
        assert_eq!(
            table,
            "ID    NAME  COMMAND\none*  助手  chat\ntwo*  Test  chat"
        );
    }

    #[test]
    fn agents_cannot_change_their_rules() {
        let map = |value: Value| value.as_object().unwrap().clone();
        let old = map(json!({"agent_manage": "ask", "font_size": 14}));
        assert!(check_protected(&old, &map(json!({"font_size": 16}))).is_ok());
        assert!(check_protected(&old, &map(json!({"agent_manage": "ask"}))).is_ok());
        let error = check_protected(&old, &map(json!({"agent_manage": "allow"})));
        assert_eq!(error.unwrap_err().code, Code::Denied);
        // A file can also name a rule that the settings do not have.
        assert!(check_protected(&old, &map(json!({"agent_read": "allow"}))).is_err());
        for name in ["plugin_programs", "plugin_parts"] {
            let new = map(json!({name: {"cat": "1"}}));
            assert!(check_protected(&map(json!({name: {}})), &new).is_err());
        }
    }

    #[test]
    fn unknown_names_point_to_the_right_command() {
        let hint = |name| find(name).err().unwrap().message;
        assert!(hint("connections").contains("gladterm host"));
        assert!(hint("terminal_size").contains("font_size"));
        assert!(hint("nothing").contains("settings list"));
        assert!(parse(r#"{"$schema": "a", "font_size": 12}"#).is_ok());
        assert!(parse(r#"{"font_sizes": 12}"#).is_err());
        assert!(parse("[]").is_err());
    }
}
