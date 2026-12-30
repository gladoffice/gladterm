//! `gladterm plugin`. `plugin list`, `install`, `remove` and `replay` are older
//! than the catalog and stay in the launcher.
use super::{Nothing, Reply, values::table};

choices! {
    /// Kinds of Lua scripts, by the folder or file in which they are installed.
    pub enum ScriptKind {
        View "view",
        Plugin "plugin",
        Adapter "adapter",
        Hook "hook",
        WindowEvents "window-events",
        Window "window",
        Startup "startup",
    }
}

record! {
    pub struct ScriptInfo {
        /// Name for the other plugin commands
        pub name: String,
        /// view, plugin, adapter, hook, window-events, window or startup
        pub kind: ScriptKind,
        /// open or running, failed, off, or installed (starts when needed)
        pub state: String,
        /// Why it failed
        pub error: Option<String>,
        /// Lua file
        pub file: String,
    }
}

record! {
    pub struct ScriptList {
        /// One entry per script: name, kind, state, error, file
        pub scripts: Vec<ScriptInfo>,
        /// The plugins in folders, with the same fields
        #[serde(default)]
        pub plugins: Vec<ScriptInfo>,
    }
}

impl ScriptList {
    /// The command line of 1.0.0-alpha.1 cannot read the kind plugin and
    /// ignores a field that it does not know.
    pub fn new(all: Vec<ScriptInfo>) -> Self {
        let (plugins, scripts) = all
            .into_iter()
            .partition(|script| script.kind == ScriptKind::Plugin);
        Self { scripts, plugins }
    }
}

impl Reply for ScriptList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |s: &ScriptInfo| {
            let kind = serde_json::to_value(s.kind).unwrap_or_default();
            [
                kind.as_str().unwrap_or_default().to_owned(),
                s.state.clone(),
                s.name.clone(),
                s.error.clone().unwrap_or_default(),
            ]
        };
        table(
            ["KIND", "STATE", "NAME", "ERROR"],
            self.scripts.iter().chain(&self.plugins).map(row),
        )
    }
}

record! {
    pub struct ScriptPane {
        /// Pane of the new Chat tab, only for an adapter
        pub pane: Option<u64>,
        /// Session of the new Chat tab, only for an adapter
        pub session: Option<u64>,
    }
}

impl Reply for ScriptPane {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.pane.map(|pane| pane.to_string()).unwrap_or_default()
    }
}

record! {
    /// One row of a view.
    pub struct ViewRow {
        /// heading, text, copy or button
        pub kind: String,
        /// Text of the row
        pub text: String,
        /// Name of a button for plugin press
        pub button: Option<String>,
    }
}

record! {
    pub struct ViewPage {
        /// One entry per row: kind, text, button
        pub rows: Vec<ViewRow>,
    }
}

impl Reply for ViewPage {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |row: &ViewRow| match &row.button {
            Some(id) => format!("[{id}] {}", row.text),
            None => row.text.clone(),
        };
        self.rows.iter().map(row).collect::<Vec<_>>().join("\n")
    }
}

record! {
    pub struct Folder {
        /// Folder of this kind of script. It may not exist yet
        pub folder: String,
    }
}

impl Reply for Folder {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.folder.clone()
    }
}

commands! {
    "plugin" "Lua views, Chat adapters, hooks and startup scripts.";
    window {
        /// List the installed Lua scripts and their state.
        ///
        /// A hook runs in every new Chat, window and window-events run in every
        /// window and startup runs for every new terminal.
        /// gladterm plugin install, remove and list manage the files of Chat
        /// adapters and work without a window.
        Status "status" Layout on Nothing -> ScriptList, covers ["plugins.open"] {}

        /// Turn off a plugin in a folder, or all of them.
        ///
        /// It stops at once and stays installed. Settings turns it on again.
        Off "off" Manage on Nothing -> Nothing, covers ["plugins.off", "menu.tab.PluginOff"] {
            /// Name of the plugin from plugin status. Default: all.
            name: Option<String> = "NAME",
        }

        /// Open a view, or start a Chat adapter in a new tab.
        ///
        /// An adapter runs a program with your rights. Prints its pane.
        Open "open" Input on Nothing focus -> ScriptPane, covers [] {
            /// Name of a view or an adapter from plugin status.
            name: String = "NAME",
        }

        /// Show the rows of an open view.
        Show "show" Read on Nothing -> ViewPage, covers [] {
            /// Name of an open view.
            name: String = "NAME",
        }

        /// Press a button in an open view and show the new rows.
        Press "press" Input on Nothing -> ViewPage, covers [] {
            /// Name of an open view.
            name: String = "NAME",
            /// Button from plugin show.
            button: String = "BUTTON",
        }

        /// Read an open view, a plugin or window-events again from its files.
        ///
        /// It starts with a new state. An error in the file is the result. For a
        /// plugin in a folder, plugin status shows the error.
        /// Chat hooks and adapters load when a Chat opens or reloads (F5).
        Reload "reload" Input on Nothing -> Nothing, covers [] {
            /// Name of an open view or a plugin that is on, or window-events.
            name: String = "NAME",
        }

        /// Replace an installed Chat adapter with another version.
        ///
        /// Without --yes it only says what would change. Open tabs keep the old
        /// version until their Chat reloads. With --yes it needs the permission
        /// "manage" and installs the file as it was before the question.
        Update "update" Layout on Nothing -> Nothing, covers [] {
            /// Lua file with the name of the installed adapter.
            file: super::FilePath = "FILE",
            /// Replace the installed file.
            yes: bool = "--yes",
        }

        /// Print the folder of a kind of script.
        Folder "folder" Layout on Nothing -> Folder, covers [] {
            /// Kind of script. Default: adapter.
            kind: Option<ScriptKind> = "KIND",
            /// Also create it and show it in the file manager. Needs the permission input.
            open: bool = "--open",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{commands::find, permission::Level};

    #[test]
    fn the_older_commands_keep_their_names() {
        for name in ["list", "install", "remove", "replay"] {
            assert!(find(&format!("plugin {name}")).is_none(), "{name}");
        }
    }

    #[test]
    fn the_command_line_of_alpha_1_can_read_the_status() {
        let script = |kind| ScriptInfo {
            name: "blob".into(),
            kind,
            state: "off".into(),
            error: None,
            file: "/blob".into(),
        };
        let list = ScriptList::new(vec![script(ScriptKind::Plugin), script(ScriptKind::View)]);
        let mut json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["scripts"].as_array().unwrap().len(), 1);
        assert_eq!(json["scripts"][0]["kind"], "view");
        assert_eq!(json["plugins"][0]["kind"], "plugin");
        assert!(list.text().contains("plugin"));
        // The answer of such a window has no plugins.
        json.as_object_mut().unwrap().remove("plugins");
        let list: ScriptList = serde_json::from_value(json).unwrap();
        assert!(list.plugins.is_empty());
    }

    #[test]
    fn running_code_needs_permission() {
        for (name, level) in [
            ("open", Level::Input),
            ("press", Level::Input),
            ("off", Level::Manage),
            ("reload", Level::Input),
            // It reads the file first and then asks for "manage" itself.
            ("update", Level::Layout),
        ] {
            assert_eq!(find(&format!("plugin {name}")).unwrap().level, level);
        }
    }

    #[test]
    fn buttons_show_the_name_that_press_takes() {
        let row = |text: &str, button: Option<&str>| ViewRow {
            kind: "text".into(),
            text: text.into(),
            button: button.map(Into::into),
        };
        let page = ViewPage {
            rows: vec![row("Checks", None), row("Undo", Some("check"))],
        };
        assert_eq!(page.text(), "Checks\n[check] Undo");
    }
}
