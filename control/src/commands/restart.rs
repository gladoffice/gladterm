//! `gladterm restart`
use super::Reply;

record! {
    pub struct Restart {
        /// asked if the user has to confirm it in the window, otherwise restarted
        pub state: String,
    }
}

impl Restart {
    pub fn asked() -> Self {
        Self {
            state: "asked".into(),
        }
    }

    pub fn restarted() -> Self {
        Self {
            state: "restarted".into(),
        }
    }
}

impl Reply for Restart {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        if self.state == "asked" {
            "The window shows what would end. The user confirms or cancels there.".into()
        } else {
            "Restarted.".into()
        }
    }
}

commands! {
    "restart" "Use the installed version after an update.";
    window {
        /// Start the installed program again with the same windows.
        ///
        /// Sessions keep running. All windows of the same process restart
        /// together. The command changes nothing if a window has unsaved edits,
        /// drafts, a running file operation or tabs of other hosts. The old
        /// windows stay if the new program cannot start.
        Window "window" Manage on Nothing -> Restart, covers ["setting.restart_window"] {}
        /// End every terminal and start the installed service.
        ///
        /// GladTerm lists the running programs in a window, and only the user can
        /// confirm there. Then the layout returns, shells start again in their
        /// folders and saved agent conversations continue. Without a window, the
        /// command prints the list and a value. Only a person can confirm with --yes VALUE.
        Service "service" Layout on Nothing -> Restart, covers ["setting.restart_service"] {
            /// Without a window, end exactly the sessions of the list with this value.
            yes: Option<String> = "--yes VALUE",
        }
    }
    service {}
    launcher {}
}
