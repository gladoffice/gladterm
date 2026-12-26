//! `gladterm settings`
use super::{NO_MATCHES, FilePath, Reply, values::table};
use serde_json::Value as Json;

choices! {
    /// The pages of the Settings window.
    pub enum Page {
        Appearance "appearance",
        Fonts "fonts",
        Terminal "terminal",
        Acp "acp",
        Language "language",
        Hosts "hosts",
        Plugins "plugins",
        Keys "keys",
        Search "search",
        #[serde(alias = "notifications")]
        Tools "tools",
        Permissions "permissions",
        About "about",
    }
}

choices! {
    /// When a change takes effect.
    pub enum Applies {
        Now "now",
        NextStart "next_start",
    }
}

record! {
    pub struct Setting {
        /// Name for get, set and reset
        pub setting: String,
        /// Page in the Settings window
        pub page: Page,
        /// Label in the Settings window
        pub label: String,
        /// What it does
        pub description: String,
        /// boolean, integer, choice, theme, icons, font, fonts, folder or sound
        pub kind: String,
        /// Allowed values. Empty if there is no fixed list
        pub values: Vec<String>,
        /// Smallest integer
        pub min: Option<u8>,
        /// Largest integer
        pub max: Option<u8>,
        /// Value after a reset
        pub default: Json,
        /// Saved value
        pub value: Json,
        /// now or next_start
        pub applies: Applies,
    }
}

/// A value as `settings set` accepts it.
pub fn value_text(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        Json::Array(items) => items
            .iter()
            .filter_map(Json::as_str)
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(","),
        other => other.to_string(),
    }
}

impl Setting {
    fn allowed(&self) -> String {
        match (self.min, self.max) {
            (Some(min), Some(max)) => format!("{min} to {max}"),
            _ if self.values.is_empty() => self.kind.clone(),
            _ => self.values.join(", "),
        }
    }
}

impl Reply for Setting {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let applies = match self.applies {
            Applies::Now => "at once",
            Applies::NextStart => "when GladTerm starts the next time",
        };
        format!(
            "{} = {}\n{}. {}\nAllowed: {}\nDefault: {}\nTakes effect {applies}.",
            self.setting,
            value_text(&self.value),
            self.label,
            self.description,
            self.allowed(),
            value_text(&self.default),
        )
    }
}

record! {
    pub struct SettingList {
        /// One entry per setting, with the fields of settings get
        pub settings: Vec<Setting>,
    }
}

impl Reply for SettingList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |s: &Setting| {
            let mark = if s.value == s.default { "" } else { "*" };
            [
                format!("{}{mark}", s.setting),
                value_text(&s.value),
                s.label.clone(),
            ]
        };
        table(
            ["SETTING", "VALUE", "LABEL"],
            self.settings.iter().map(row),
        )
    }
}

record! {
    pub struct SettingChange {
        /// Name of the setting
        pub setting: String,
        /// Previous value
        pub old: Json,
        /// New value
        pub new: Json,
        /// now or next_start
        pub applies: Applies,
    }
}

record! {
    pub struct SettingChanges {
        /// What changed: setting, old, new, applies
        pub changes: Vec<SettingChange>,
    }
}

impl Reply for SettingChanges {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        if self.changes.is_empty() {
            return "Nothing changed.".into();
        }
        let line = |c: &SettingChange| {
            let later = match c.applies {
                Applies::Now => "",
                Applies::NextStart => " (from the next start)",
            };
            format!("{} = {}{later}", c.setting, value_text(&c.new))
        };
        self.changes.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

record! {
    pub struct Exported {
        /// The new file, null without FILE
        pub path: Option<String>,
        /// The content, null with FILE
        pub content: Option<Json>,
    }
}

impl Reply for Exported {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        match (&self.path, &self.content) {
            (Some(path), _) => format!("Saved {path}"),
            (None, Some(content)) => serde_json::to_string_pretty(content).unwrap_or_default(),
            (None, None) => String::new(),
        }
    }
}

record! {
    pub struct Schema {
        /// The JSON Schema
        pub schema: Json,
    }
}

impl Reply for Schema {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        serde_json::to_string_pretty(&self.schema).unwrap_or_default()
    }
}

record! {
    pub struct Font {
        /// Name for settings set
        pub name: String,
        /// Whether the system reports a fixed width
        pub monospace: bool,
    }
}

record! {
    pub struct FontList {
        /// Installed and bundled fonts: name, monospace
        pub fonts: Vec<Font>,
    }
}

impl Reply for FontList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        if self.fonts.is_empty() {
            return NO_MATCHES.into();
        }
        let names = self.fonts.iter().map(|font| font.name.as_str());
        names.collect::<Vec<_>>().join("\n")
    }
}

record! {
    /// How to start an agent.
    pub struct AgentEntry {
        /// ID, as in New and in chats
        pub id: String,
        /// Shown name
        pub name: String,
        /// Program and arguments. Values that look like secrets are ***
        pub command: Vec<String>,
        /// Whether you added or changed it. Otherwise it is a built-in entry
        pub custom: bool,
        /// Whether it has its own logo
        pub logo: bool,
        /// Whether the New menu leaves it out
        pub off: bool,
    }
}

impl Reply for AgentEntry {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        format!("{}: {}", self.id, self.command.join(" "))
    }
}

record! {
    pub struct AgentEntries {
        /// One entry per agent: id, name, command, custom, logo, off
        pub agents: Vec<AgentEntry>,
    }
}

impl Reply for AgentEntries {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |a: &AgentEntry| {
            [
                format!("{}{}", a.id, if a.custom { "*" } else { "" }),
                a.name.clone(),
                a.command.join(" "),
            ]
        };
        table(["ID", "NAME", "COMMAND"], self.agents.iter().map(row))
    }
}

record! {
    pub struct AcpCheck {
        /// The answer of the agent
        pub message: String,
    }
}

impl Reply for AcpCheck {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.message.clone()
    }
}

/// Replace the values of options such as `--api-key` and `TOKEN=...`.
pub fn hide_secrets(command: &[String]) -> Vec<String> {
    let secret = |name: &str| {
        let name = name.to_ascii_lowercase();
        ["key", "token", "secret", "password", "passwd", "auth", "credential", "header"]
            .iter()
            .any(|word| name.contains(word))
    };
    let mut hide = false;
    command
        .iter()
        .enumerate()
        .map(|(i, word)| {
            // An option can also follow a flag such as `--no-auth`.
            if std::mem::take(&mut hide) && !word.starts_with("--") {
                return "***".into();
            }
            if i == 0 {
                return word.clone();
            }
            // `TOKEN=x`, a header `Authorization: x` and `https://host?token=x`.
            let name = word
                .match_indices(['=', ':'])
                .find(|(at, _)| secret(&word[..*at]));
            if let Some((at, sign)) = name {
                return format!("{}{sign}***", &word[..at]);
            }
            hide = word.starts_with('-') && !word.contains('=') && secret(word);
            word.clone()
        })
        .collect()
}

commands! {
    "settings" "Settings, fonts and ACP agents.";
    window {
        /// List the settings with their values.
        ///
        /// An asterisk marks a value that differs from the default. --json also
        /// has the page, description, allowed values and default. Hosts, plugins,
        /// shortcuts and saved permissions have their own groups.
        List "list" Layout on Nothing -> SettingList, covers [] {
            /// Only settings with these words in the name, label, description or keywords.
            text: Option<String> = "TEXT",
            /// Only the settings of this page.
            page: Option<Page> = "--page PAGE",
            /// Only values that differ from the default.
            changed: bool = "--changed",
        }
        /// Show one setting with its allowed values.
        Get "get" Layout on Nothing -> Setting, covers [] {
            /// Name from settings list.
            setting: String = "SETTING",
        }
        /// Change one or more settings.
        ///
        /// Example: settings set font_size=16 editor_wrap=false
        /// All values are checked first. If one is wrong, nothing changes. Second
        /// and third fonts are a list: font_fallbacks="Noto Sans,DejaVu Sans".
        /// An empty value chooses them automatically. The command refuses to
        /// change what a person is editing in the Settings window. An agent cannot
        /// change the agent_ settings.
        Set "set" Manage on Nothing -> SettingChanges, covers ["setting.*"] {
            /// A name from settings list and its new value.
            values: Vec<String> = "SETTING=VALUE ...",
        }
        /// Restore defaults.
        ///
        /// Name settings, or use --page or --all. --all also resets the keyboard
        /// shortcuts, removes saved permissions of agents and replaces an
        /// unreadable settings file. Hosts, ACP agents, plugins and sessions stay.
        Reset "reset" Manage on Nothing -> SettingChanges, covers [] {
            /// Names from settings list.
            settings: Vec<String> = "SETTING ...",
            /// All settings of this page.
            page: Option<Page> = "--page PAGE",
            /// All settings and keyboard shortcuts.
            all: bool = "--all",
        }
        /// Save the settings as JSON.
        ///
        /// Prints them without FILE. Your own themes are only named, see theme
        /// export. Shortcuts have shortcut export.
        Export "export" Layout on Nothing -> Exported, covers [] {
            /// The new file. An agent needs the permission input to choose it.
            file: Option<FilePath> = "FILE",
            /// Overwrite an existing file.
            replace: bool = "--replace",
        }
        /// Load settings from a JSON file.
        ///
        /// Settings that the file does not contain keep their values. If one
        /// value is wrong, nothing changes.
        Import "import" Manage on Nothing -> SettingChanges, covers [] {
            /// A file from settings export.
            file: FilePath = "FILE",
        }
        /// Open the Settings window.
        ///
        /// Without --focus, a window that is already open stays where it is. The
        /// desktop can give the keyboard to a new window.
        Open "open" Layout on Nothing focus -> super::Nothing, covers ["settings.open", "keys.open"] {
            /// The page to show.
            page: Option<Page> = "PAGE",
        }
        /// List the fonts for the font settings.
        Fonts "fonts" Layout on Nothing -> FontList, covers [] {
            /// Only names with this text.
            text: Option<String> = "TEXT",
            /// Only fonts with a fixed width. The terminal needs one.
            monospace: bool = "--monospace",
        }
        /// List the agents that Chat can start over ACP, or those in a terminal.
        ///
        /// An asterisk marks an agent that you added or changed.
        Agents "agents" Layout on Nothing -> AgentEntries, covers [] {
            /// The programs that start in a terminal.
            tui: bool = "--tui",
        }
        /// Add or change an agent.
        ///
        /// Example: settings set-agent my-agent --name "My Agent" -- my-agent --acp
        /// What you leave out keeps its value. A new agent needs a command.
        SetAgent "set-agent" Manage on Nothing -> AgentEntry, covers ["setting.agents"] {
            /// Lowercase letters, digits, dots, underscores and hyphens.
            id: String = "ID",
            /// The name to show.
            name: Option<String> = "--name NAME",
            /// A logo.
            svg: Option<FilePath> = "--svg FILE",
            /// Remove the logo.
            no_svg: bool = "--no-svg",
            /// Show it in the New menu.
            on: bool = "--on",
            /// Leave it out of the New menu. Its name still works.
            off: bool = "--off",
            /// Change the program that starts in a terminal, not the ACP agent.
            tui: bool = "--tui",
            /// The program and its arguments.
            command: Vec<String> = "-- COMMAND ...",
        }
        /// Remove a saved agent.
        ///
        /// A built-in agent returns to its defaults and stays on or off.
        RemoveAgent "remove-agent" Manage on Nothing -> super::Nothing, covers [] {
            /// ID from settings agents.
            id: String = "ID",
            /// Remove the program that starts in a terminal, not the ACP agent.
            tui: bool = "--tui",
        }
        /// Start an ACP agent briefly to check that it answers.
        CheckAgent "check-agent" Input on Nothing -> AcpCheck, covers [] {
            /// ID from settings agents.
            id: String = "ID",
        }
    }
    service {}
    launcher {
        /// Print a JSON Schema of settings.json.
        ///
        /// It has the description, type, allowed values and default of every setting. No
        /// window is needed. Themes and fonts can be any text.
        Schema "schema" Layout on Nothing -> Schema, covers [] {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Kind, Value, find, parse};
    use serde_json::json;

    #[test]
    fn pages_follow_the_settings_window() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../native-ui/settings.json");
        let catalog: Json = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let Kind::Choice(names) = Page::KIND else {
            panic!("Page has no names");
        };
        let pages: Vec<_> = catalog["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|page| page["id"].as_str().unwrap())
            .collect();
        assert_eq!(names, pages);
    }

    #[test]
    fn the_former_notifications_page_is_a_part_of_tools() {
        let words = ["notifications".to_owned()];
        let parsed = parse(find("settings open").unwrap(), &words).unwrap();
        let request = InWindow::parse("open", &parsed.call.args);
        assert!(matches!(
            request,
            Some(Ok(InWindow::Open { page: Some(Page::Tools) }))
        ));
    }

    #[test]
    fn secrets_in_arguments_are_hidden() {
        let hide = |line: &str| {
            let words: Vec<_> = line.split(' ').map(str::to_owned).collect();
            hide_secrets(&words).join(" ")
        };
        assert_eq!(hide("a --api-key x --acp"), "a --api-key *** --acp");
        assert_eq!(hide("a --token=x b"), "a --token=*** b");
        assert_eq!(hide("env API_KEY=x a"), "env API_KEY=*** a");
        assert_eq!(hide("a -H Authorization:x== b"), "a -H Authorization:*** b");
        assert_eq!(hide("a http://b?c=d&token=x"), "a http://b?c=d&token=***");
        assert_eq!(hide("a --no-auth --acp"), "a --no-auth --acp");
        assert_eq!(hide("token-agent acp"), "token-agent acp");
    }

    #[test]
    fn values_print_as_set_reads_them() {
        assert_eq!(value_text(&json!(true)), "true");
        assert_eq!(value_text(&json!("solid_block")), "solid_block");
        assert_eq!(value_text(&json!(["A B", ""])), "A B");
        assert_eq!(value_text(&json!(["", ""])), "");
    }
}
