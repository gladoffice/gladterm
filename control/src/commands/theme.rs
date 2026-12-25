//! `gladterm theme`
use super::{Failure, FilePath, Nothing, Reply, values::table};
use std::collections::BTreeMap;

choices! {
    /// The colors of a theme. A theme has one or more parts.
    #[derive(PartialOrd, Ord)]
    pub enum Part {
        Interface "interface",
        Terminal "terminal",
        Editor "editor",
    }
}

choices! {
    pub enum Mode {
        Light "light",
        Dark "dark",
    }
}

choices! {
    pub enum Source {
        Builtin "builtin",
        User "user",
        Missing "missing",
    }
}

choices! {
    pub enum Format {
        GladTerm "gladterm",
        VsCode "vscode",
        Zed "zed",
        Iterm "iterm2",
        Ghostty "ghostty",
        Kitty "kitty",
        Alacritty "alacritty",
        Wezterm "wezterm",
        Windows "windows-terminal",
    }
}

/// The ID of the editor theme that follows the terminal theme.
pub const FOLLOW: &str = "follow_terminal";

impl Part {
    pub const ALL: [Self; 3] = [Self::Interface, Self::Terminal, Self::Editor];

    pub fn name(self) -> &'static str {
        match self {
            Self::Interface => "interface",
            Self::Terminal => "terminal",
            Self::Editor => "editor",
        }
    }

    /// The names of the colors in the order of Settings.
    pub fn colors(self) -> Vec<String> {
        let names: &[&str] = match self {
            Self::Interface => &[
                "accent",
                "toolbar",
                "tab",
                "status",
                "text",
                "background",
                "chat",
                "prompt",
                "composer",
                "input",
            ],
            Self::Terminal => &[
                "foreground",
                "background",
                "cursor",
                "cursor_text",
                "selection",
                "selected_text",
            ],
            Self::Editor => &[
                "foreground",
                "background",
                "cursor",
                "selection",
                "selected_text",
                "line_number",
                "active_line_number",
                "current_line",
                "keyword",
                "function",
                "type",
                "string",
                "number",
                "comment",
                "property",
            ],
        };
        let ansi = if self == Self::Terminal { 0..16 } else { 0..0 };
        names
            .iter()
            .map(|name| (*name).to_owned())
            .chain(ansi.map(|i| format!("ansi_{i}")))
            .collect()
    }

    /// Read `NAME=COLOR`. Returns the position of the color and its value.
    pub fn assignment(self, text: &str) -> Result<(usize, &str), Failure> {
        let (name, color) = text
            .split_once('=')
            .ok_or_else(|| Failure::usage(format!("Use NAME=#RRGGBB, not {text:?}.")))?;
        let names = self.colors();
        let index = names.iter().position(|n| n == name).ok_or_else(|| {
            Failure::usage(format!(
                "The {} has no color {name:?}. Use {}.",
                self.name(),
                names.join(", ")
            ))
        })?;
        Ok((index, color))
    }
}

fn join(parts: &[Part]) -> String {
    let names: Vec<_> = parts.iter().map(|part| part.name()).collect();
    names.join(" ")
}

record! {
    /// One theme of the library.
    pub struct ThemeInfo {
        /// ID, which every command accepts
        pub theme: String,
        /// Name in Settings, which every command accepts too
        pub name: String,
        /// builtin, user, or missing if Settings names a file that is gone
        pub source: Source,
        /// What it has colors for: interface, terminal, editor
        pub parts: Vec<Part>,
        /// Where it is in use
        pub used_by: Vec<Part>,
    }
}

record! {
    /// The library and what is in use.
    pub struct ThemeList {
        /// light or dark
        pub mode: Mode,
        /// Theme of the interface
        pub interface: String,
        /// Theme of the terminal
        pub terminal: String,
        /// Theme of the editor, or follow_terminal
        pub editor: String,
        /// Terminal and editor use the background of the interface theme
        pub interface_background: bool,
        /// One entry per theme: theme, name, source, parts, used_by
        pub themes: Vec<ThemeInfo>,
    }
}

impl Reply for ThemeList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |t: &ThemeInfo| {
            [
                t.theme.clone(),
                t.name.clone(),
                serde_json::json!(t.source).as_str().unwrap().to_owned(),
                join(&t.parts),
                join(&t.used_by),
            ]
        };
        let editor = if self.editor == FOLLOW {
            "\nThe editor follows the terminal theme."
        } else {
            ""
        };
        format!(
            "{}\n\nColor mode: {}{editor}",
            table(
                ["THEME", "NAME", "SOURCE", "PARTS", "USED BY"],
                self.themes.iter().map(row)
            ),
            if self.mode == Mode::Light { "light" } else { "dark" },
        )
    }
}

record! {
    /// A theme after a change.
    pub struct ThemeState {
        /// ID of the theme
        pub theme: String,
        /// Name in Settings
        pub name: String,
        /// Where it is in use now
        pub used_by: Vec<Part>,
        /// The color mode now: light or dark
        pub mode: Mode,
    }
}

impl Reply for ThemeState {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let used = if self.used_by.is_empty() {
            "not in use".to_owned()
        } else {
            format!("used by {}", join(&self.used_by))
        };
        format!("{}  {used}", self.theme.escape_debug())
    }
}

/// Part, then name, then `#rrggbb`.
pub type Colors = BTreeMap<Part, BTreeMap<String, String>>;

record! {
    /// The colors of a theme.
    pub struct ThemeColors {
        /// ID, or null for the colors in use
        pub theme: Option<String>,
        /// Colors of light mode as PART.NAME, null if --mode left them out
        pub light: Option<Colors>,
        /// Colors of dark mode as PART.NAME, null if --mode left them out
        pub dark: Option<Colors>,
    }
}

impl Reply for ThemeColors {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let get = |colors: &Option<Colors>, part: Part, name: &str| {
            colors
                .as_ref()
                .and_then(|c| c.get(&part)?.get(name).cloned())
                .unwrap_or_default()
        };
        let rows = Part::ALL.into_iter().flat_map(|part| {
            part.colors().into_iter().filter_map(move |name| {
                let (light, dark) = (get(&self.light, part, &name), get(&self.dark, part, &name));
                let found = !light.is_empty() || !dark.is_empty();
                found.then(|| [part.name().to_owned(), name, light, dark])
            })
        });
        table(["PART", "COLOR", "LIGHT", "DARK"], rows)
    }
}

record! {
    /// A file that was written.
    pub struct Exported {
        /// Absolute path of the file
        pub file: String,
    }
}

impl Reply for Exported {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.file.clone()
    }
}

commands! {
    "theme" "Color themes.";
    window {
        /// List the color themes and which ones are in use.
        ///
        /// The interface, the terminal and the editor each have a theme. The
        /// editor theme follow_terminal uses the colors of the terminal theme.
        List "list" Layout on Nothing -> ThemeList, covers [] {
            /// Only themes with colors for interface, terminal or editor.
            part: Option<Part> = "--for PART",
        }
        /// Show the colors in use or the colors of a theme.
        ///
        /// Settings can replace the background of the terminal and the editor
        /// with the one of the interface. See interface_background in list --json.
        Show "show" Layout on Nothing -> ThemeColors, covers [] {
            /// ID or name from theme list.
            theme: Option<String> = "THEME",
            /// Only interface, terminal or editor. Can repeat.
            parts: Vec<Part> = "--for PART",
            /// Only light or dark.
            mode: Option<Mode> = "--mode MODE",
        }
        /// Use a theme for the interface, the terminal or the editor.
        ///
        /// Without --for it applies to everything it has colors for. An editor
        /// that follows the terminal theme then keeps following it. To follow it
        /// again: theme use follow_terminal --for editor.
        Use "use" Manage on Nothing -> ThemeState,
            covers ["setting.scheme", "setting.terminal_theme", "setting.editor_theme"] {
            /// ID or name from theme list.
            theme: String = "THEME",
            /// interface, terminal or editor. Can repeat.
            parts: Vec<Part> = "--for PART",
        }
        /// Switch to light or dark mode.
        Mode "mode" Manage on Nothing -> Nothing, covers ["setting.mode"] {
            /// light or dark.
            mode: Mode = "MODE",
        }
        /// Change single colors of the interface, the terminal or the editor.
        ///
        /// Example: theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8
        ///
        /// As in Settings, this saves the colors as the custom theme of this part
        /// and uses it. It replaces the custom theme that was saved before. Other
        /// themes stay. --name saves a new theme instead. See theme show for the
        /// names of the colors.
        Set "set" Manage on Nothing -> ThemeState, covers [] {
            /// interface, terminal or editor.
            part: Part = "--for PART",
            /// Change light or dark mode. The default is the current mode.
            mode: Option<Mode> = "--mode MODE",
            /// Save a new theme with this name and keep the custom one.
            name: Option<String> = "--name NAME",
            /// Names and new colors as #RRGGBB.
            colors: Vec<String> = "COLOR=#RRGGBB ...",
        }
        /// Copy a theme under a new name without using it.
        Duplicate "duplicate" Manage on Nothing -> ThemeState, covers [] {
            /// ID or name from theme list.
            theme: String = "THEME",
            /// Name of the copy. The default adds a number.
            name: Option<String> = "NAME",
        }
        /// Rename a theme of your own.
        Rename "rename" Manage on Nothing -> ThemeState, covers [] {
            /// ID or name from theme list.
            theme: String = "THEME",
            /// The new name.
            name: String = "NAME",
        }
        /// Delete a theme of your own.
        ///
        /// Where it is in use, the default theme replaces it.
        Delete "delete" Manage on Nothing -> Nothing, covers [] {
            /// ID or name from theme list.
            theme: String = "THEME",
            /// Confirm. The file cannot be restored.
            yes: bool = "--yes",
        }
        /// Go back to the default themes.
        ///
        /// The color mode and your own themes stay.
        Reset "reset" Manage on Nothing -> Nothing, covers [] {
            /// Only interface, terminal or editor. Can repeat.
            parts: Vec<Part> = "--for PART",
        }
        /// Import a theme and use it.
        ///
        /// Reads files of GladTerm, VS Code (.vsix, package.json or theme),
        /// Zed, iTerm2, Ghostty, Kitty, Alacritty, WezTerm, Windows Terminal,
        /// Sublime Text, TextMate and JetBrains. A file with only light or only
        /// dark colors also switches to that mode.
        Import "import" Manage on Nothing -> ThemeState, covers [] {
            /// Theme file or folder of an extension.
            file: FilePath = "FILE",
            /// Name or number of the theme, if the file has several.
            theme: Option<String> = "--theme THEME",
            /// Take only interface, terminal or editor. Can repeat.
            parts: Vec<Part> = "--for PART",
            /// Name in GladTerm. The default is the name in the file.
            name: Option<String> = "--name NAME",
        }
        /// Export the colors in use or a theme to a file.
        ///
        /// Without --format the end of the file name decides: .gladtheme.json,
        /// .vsix, .itermcolors or .conf. The formats of terminals hold only the
        /// terminal colors of one mode.
        Export "export" Manage on Nothing -> Exported, covers [] {
            /// The file to write.
            file: FilePath = "FILE",
            /// ID or name from theme list. The default is what is in use.
            theme: Option<String> = "--theme THEME",
            /// Only interface, terminal or editor.
            part: Option<Part> = "--for PART",
            /// gladterm, vscode, zed, iterm2, ghostty, kitty, alacritty, wezterm or windows-terminal.
            format: Option<Format> = "--format FORMAT",
            /// Light or dark for formats of terminals. The default is the current mode.
            mode: Option<Mode> = "--mode MODE",
            /// Replace an existing file.
            replace: bool = "--replace",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Code, WindowRequest, find, parse};

    fn request(line: &str) -> Result<InWindow, Failure> {
        let mut words = line.split(' ').map(str::to_owned);
        let spec = find(&format!("theme {}", words.next().unwrap())).unwrap();
        let parsed = parse(spec, &words.collect::<Vec<_>>())?;
        match WindowRequest::new(&parsed.call)? {
            WindowRequest::Theme(request) => Ok(request),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn colors_are_named_per_part() {
        assert_eq!(Part::ALL.map(|part| part.colors().len()), [10, 22, 15]);
        let ansi = Part::Terminal.assignment("ansi_15=#ffffff").unwrap();
        assert_eq!(ansi, (21, "#ffffff"));
        for (part, text) in [
            (Part::Terminal, "accent=#ffffff"),
            (Part::Interface, "ansi_1=#ffffff"),
            (Part::Terminal, "ansi_16=#ffffff"),
            (Part::Editor, "keyword"),
        ] {
            assert_eq!(part.assignment(text).unwrap_err().code, Code::Usage);
        }
    }

    #[test]
    fn a_command_line_becomes_a_typed_request() {
        let InWindow::Set {
            part,
            mode,
            name,
            colors,
        } = request("set --for terminal ansi_1=#ff0000 cursor=#00ff00 --mode dark").unwrap()
        else {
            panic!()
        };
        assert_eq!((part, mode, name), (Part::Terminal, Some(Mode::Dark), None));
        assert_eq!(colors, ["ansi_1=#ff0000", "cursor=#00ff00"]);
        let InWindow::Use { parts, .. } =
            request("use github --for terminal --for editor").unwrap()
        else {
            panic!()
        };
        assert_eq!(parts, [Part::Terminal, Part::Editor]);
        for line in [
            "set ansi_1=#ff0000",
            "use",
            "use github --for window",
            "mode system",
            "export /tmp/a --format xcode",
        ] {
            assert_eq!(request(line).unwrap_err().code, Code::Usage, "{line}");
        }
    }

    #[test]
    fn colors_print_in_the_order_of_settings() {
        let terminal = Part::Terminal
            .colors()
            .into_iter()
            .map(|name| (name, "#010203".to_owned()));
        let reply = ThemeColors {
            theme: None,
            light: None,
            dark: Some([(Part::Terminal, terminal.collect())].into()),
        };
        let json = serde_json::to_value(&reply).unwrap();
        assert_eq!(json["dark"]["terminal"]["ansi_2"], "#010203");
        let text = serde_json::from_value::<ThemeColors>(json).unwrap().text();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 23);
        assert!(lines[1].contains("foreground") && lines[1].ends_with("#010203"));
        assert!(lines[9].contains("ansi_2"));
    }
}
