//! `gladterm icons`
use super::{
    FilePath, Nothing, Reply,
    theme::{Exported, Source},
    values::table,
};

record! {
    /// One icon theme of the library.
    pub struct IconInfo {
        /// ID, which every command accepts
        pub theme: String,
        /// Name in Settings, which every command accepts too
        pub name: String,
        /// builtin, user, or missing if Settings names a file that is gone
        pub source: Source,
        /// In use
        pub active: bool,
    }
}

impl Reply for IconInfo {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.theme.escape_debug().to_string()
    }
}

record! {
    /// The icon themes.
    pub struct IconList {
        /// One entry per theme: theme, name, source, active
        pub themes: Vec<IconInfo>,
    }
}

impl Reply for IconList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |t: &IconInfo| {
            [
                format!("{}{}", t.theme, if t.active { "*" } else { "" }),
                t.name.clone(),
                serde_json::json!(t.source).as_str().unwrap().to_owned(),
            ]
        };
        table(["THEME", "NAME", "SOURCE"], self.themes.iter().map(row))
    }
}

commands! {
    "icons" "File icon themes.";
    window {
        /// List the file icon themes.
        ///
        /// An asterisk marks the one in use.
        List "list" Layout on Nothing -> IconList, covers [] {}
        /// Use an icon theme in Files and Editor.
        ///
        /// The default theme is material.
        Use "use" Manage on Nothing -> IconInfo, covers ["setting.file_icons"] {
            /// ID or name from icons list.
            theme: String = "THEME",
        }
        /// Rename an icon theme of your own.
        Rename "rename" Manage on Nothing -> IconInfo, covers [] {
            /// ID or name from icons list.
            theme: String = "THEME",
            /// The new name.
            name: String = "NAME",
        }
        /// Delete an icon theme of your own.
        ///
        /// If it is in use, the default theme replaces it.
        Delete "delete" Manage on Nothing -> Nothing, covers [] {
            /// ID or name from icons list.
            theme: String = "THEME",
            /// Confirm. The file cannot be restored.
            yes: bool = "--yes",
        }
        /// Import an icon theme and use it.
        ///
        /// Reads a .gladicons file, a VS Code .vsix file or the package.json of
        /// an extension folder.
        Import "import" Manage on Nothing -> IconInfo, covers [] {
            /// Theme file or folder of an extension.
            file: FilePath = "FILE",
            /// Name or number of the theme, if the file has several.
            theme: Option<String> = "--theme THEME",
            /// Name in GladTerm. The default is the name in the file.
            name: Option<String> = "--name NAME",
        }
        /// Export an icon theme to a file.
        ///
        /// The end of the file name decides the format: .gladicons for GladTerm
        /// or .vsix for VS Code.
        Export "export" Manage on Nothing -> Exported, covers [] {
            /// The file to write.
            file: FilePath = "FILE",
            /// ID or name from icons list. The default is the one in use.
            theme: Option<String> = "--theme THEME",
            /// Replace an existing file.
            replace: bool = "--replace",
        }
    }
    service {}
    launcher {}
}
