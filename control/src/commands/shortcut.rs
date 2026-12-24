//! `gladterm shortcut`
use super::{FilePath, Reply, settings::{Exported, Schema}, values::table};

record! {
    pub struct Shortcut {
        /// ID of the action
        pub action: String,
        /// Its name in the window
        pub title: String,
        /// Section in the list of the window
        pub section: String,
        /// Keys that run it now
        pub keys: Vec<String>,
        /// Keys after a reset
        pub default: Vec<String>,
        /// Whether the user changed or removed its keys
        pub custom: bool,
    }
}

impl Reply for Shortcut {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let keys = if self.keys.is_empty() {
            "no key".into()
        } else {
            self.keys.join(", ")
        };
        format!("{}: {keys}", self.action)
    }
}

record! {
    pub struct ShortcutList {
        /// One entry per action: action, title, section, keys, default, custom
        pub shortcuts: Vec<Shortcut>,
    }
}

impl Reply for ShortcutList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |s: &Shortcut| {
            [
                format!("{}{}", s.action, if s.custom { "*" } else { "" }),
                s.keys.join(", "),
                s.default.join(", "),
                s.title.clone(),
            ]
        };
        table(
            ["ACTION", "KEYS", "DEFAULT", "TITLE"],
            self.shortcuts.iter().map(row),
        )
    }
}

record! {
    pub struct KeyUse {
        /// The key as GladTerm writes it
        pub key: String,
        /// The action it runs, null if none
        pub action: Option<String>,
        /// Whether GladTerm needs the key itself, so that no action can have it
        pub reserved: bool,
    }
}

impl Reply for KeyUse {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        match &self.action {
            Some(action) => action.clone(),
            None if self.reserved => format!("{} is reserved.", self.key),
            None => format!("{} has no action.", self.key),
        }
    }
}

record! {
    pub struct Conflict {
        /// The key that two actions want
        pub key: String,
        /// The action whose default does not work
        pub action: String,
        /// The action that has the key
        pub used_by: String,
    }
}

record! {
    pub struct Conflicts {
        /// Default keys that another action took: key, action, used_by
        pub conflicts: Vec<Conflict>,
        /// Unusable entries in keys.json, null if there are none
        pub problem: Option<String>,
    }
}

impl Reply for Conflicts {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut lines: Vec<_> = self
            .conflicts
            .iter()
            .map(|c| format!("{}: {} has it, not {}", c.key, c.used_by, c.action))
            .collect();
        lines.extend(self.problem.clone());
        if lines.is_empty() {
            return "No conflicts.".into();
        }
        lines.join("\n")
    }
}

commands! {
    "shortcut" "Keyboard shortcuts.";
    window {
        /// List the actions with their keys.
        ///
        /// An asterisk marks an action whose keys were changed or removed.
        List "list" Layout on Nothing -> ShortcutList, covers [] {
            /// Only actions with these words in the ID, name or keys.
            text: Option<String> = "TEXT",
            /// Only actions whose keys were changed or removed.
            custom: bool = "--custom",
        }
        /// Show which action a key runs.
        ///
        /// Example: shortcut find ctrl-shift-t
        Find "find" Layout on Nothing -> KeyUse, covers [] {
            /// Such as ctrl-shift-t, ctrl-alt-left or ctrl-=.
            key: String = "KEY",
        }
        /// Give an action a key.
        ///
        /// Example: shortcut set pane.split_right ctrl-shift-l
        /// The key replaces all keys of the action. It needs Ctrl or Alt. If
        /// another action has it, remove or change that shortcut first.
        Set "set" Manage on Nothing -> Shortcut, covers ["setting.bindings"] {
            /// ID from shortcut list.
            action: String = "ACTION",
            /// Such as ctrl-shift-l or ctrl-alt-left.
            key: String = "KEY",
        }
        /// Leave an action without a key.
        Remove "remove" Manage on Nothing -> Shortcut, covers [] {
            /// ID from shortcut list.
            action: String = "ACTION",
        }
        /// Restore the default keys of actions.
        Reset "reset" Manage on Nothing -> ShortcutList, covers [] {
            /// IDs from shortcut list.
            actions: Vec<String> = "ACTION ...",
            /// All actions.
            all: bool = "--all",
        }
        /// List default keys that do not work because another action has them.
        Conflicts "conflicts" Layout on Nothing -> Conflicts, covers [] {}
        /// Save the changed shortcuts as JSON.
        ///
        /// Prints them without FILE.
        Export "export" Layout on Nothing -> Exported, covers [] {
            /// The new file. An agent needs the permission input to choose it.
            file: Option<FilePath> = "FILE",
            /// Overwrite an existing file.
            replace: bool = "--replace",
        }
        /// Replace all changed shortcuts with those of a JSON file.
        ///
        /// Actions that the file does not contain return to their defaults. If
        /// one entry is wrong, nothing changes.
        Import "import" Manage on Nothing -> ShortcutList, covers [] {
            /// A file from shortcut export.
            file: FilePath = "FILE",
        }
    }
    service {}
    launcher {
        /// Print a JSON Schema of keys.json.
        ///
        /// It has the ID of every action. No window is needed.
        Schema "schema" Layout on Nothing -> Schema, covers [] {}
    }
}
