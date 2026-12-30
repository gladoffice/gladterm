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

/// What a person saw in a session before agreeing to its end. `program` is empty
/// for a waiting shell and an ended session, and `Some(None)` if it is unknown.
/// Its process can change all the time, for example in a loop.
pub fn seen(id: u64, program: Option<Option<&str>>) -> String {
    match program {
        None => format!("{id}-idle-shell"),
        Some(None) => format!("{id}-status-unknown"),
        // Without a hyphen, no name looks like the two above. Two names must not
        // look the same either.
        Some(Some(name)) => {
            let part = |c: char| match c.is_alphanumeric() {
                true => c.to_string(),
                false => format!("_{:x}_", u32::from(c)),
            };
            format!("{id}-{}", name.chars().map(part).collect::<String>())
        }
    }
}

#[test]
fn different_programs_never_look_the_same() {
    let seen = |name| seen(1, Some(Some(name)));
    assert_eq!(seen("sleep"), "1-sleep");
    assert_eq!(seen("a-b"), "1-a_2d_b");
    assert_ne!(seen("a-b"), seen("a_b"));
    assert_ne!(seen("a-b"), seen("a_2d_b"));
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
