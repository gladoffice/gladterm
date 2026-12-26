//! `gladterm notification`
use super::{Nothing, Reply, values::table};

choices! {
    pub enum Urgency {
        Low "low",
        Normal "normal",
        Critical "critical",
    }
}

record! {
    /// Where a new notification appeared.
    pub struct Added {
        /// Number of the notification
        pub id: u64,
        /// Whether the window shows it now. The list has it unless the session is muted
        pub window: bool,
        /// Whether the desktop environment was asked to show it
        pub system: bool,
    }
}

impl Reply for Added {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        self.id.to_string()
    }
}

record! {
    /// An entry of the list under the bell.
    pub struct Entry {
        /// Number of the notification
        pub id: u64,
        /// Seconds since 1970
        pub time: f64,
        /// Agent that sent it, "terminal" for another program in a session, null for the user or GladTerm
        pub from: Option<String>,
        /// Session that it belongs to, null if it runs on another host
        pub session: Option<u64>,
        /// Pane that a click selects
        pub pane: Option<u64>,
        /// Status of the session that caused it, such as approval, null for a message
        pub status: Option<String>,
        /// low, normal or critical, null for a status
        pub urgency: Option<Urgency>,
        /// Title of a message, or the program for a status
        pub title: String,
        /// More text of a message
        pub text: Option<String>,
    }
}

record! {
    /// The notifications of one window.
    pub struct Notifications {
        /// Number of the window
        pub window: u64,
        /// One entry per notification, the newest first: id, time, from, session, pane, status, urgency, title, text
        pub notifications: Vec<Entry>,
        /// Muted sessions
        pub muted: Vec<u64>,
    }
}

impl Reply for Notifications {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        let number = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
        let row = |e: &Entry| {
            [
                e.id.to_string(),
                number(e.session),
                number(e.pane),
                e.from.clone().unwrap_or_default(),
                e.status.clone().unwrap_or_default(),
                match &e.text {
                    Some(text) => format!("{}: {text}", e.title),
                    None => e.title.clone(),
                },
            ]
        };
        let mut text = table(
            ["ID", "SESSION", "PANE", "FROM", "STATUS", "TEXT"],
            self.notifications.iter().map(row),
        );
        if !self.muted.is_empty() {
            let muted: Vec<_> = self.muted.iter().map(u64::to_string).collect();
            text.push_str(&format!("\nMuted sessions: {}", muted.join(", ")));
        }
        text
    }
}

record! {
    pub struct Changed {
        /// Numbers of the notifications that changed
        pub notifications: Vec<u64>,
    }
}

impl Reply for Changed {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        String::new()
    }
}

/// The longest title and text, in characters.
pub const TITLE: usize = 80;
pub const TEXT: usize = 500;

commands! {
    "notification" "Notifications of a window, and the list of them.";
    window {
        /// Show a notification that leads to a pane.
        ///
        /// It names its sender. It appears in the window and stays in the list until
        /// it is read. A click selects the pane: the caller's own, or the one you
        /// choose. The desktop environment also shows it while the window is in the
        /// background, with critical always and with low never. critical stays until
        /// it is closed. Title and text are single lines of up to 80 and 500
        /// characters. A session can send 10 per minute. The window skips it while it
        /// shows something else.
        Show "show" Layout on Pane -> Added, covers [] {
            /// Title.
            title: String = "TITLE",
            /// More text.
            text: Option<String> = "TEXT",
            /// How important it is. normal by default.
            urgency: Option<Urgency> = "--urgency LEVEL",
        }

        /// Open the list of notifications under the bell in the title bar.
        ///
        /// Without --focus the keyboard stays where it is, and the list closes with
        /// the next key or click in the window.
        Open "open" Layout on Window focus -> super::Nothing, covers ["session.notifications"] {}

        /// List the notifications of a window.
        ///
        /// It has only those that nobody has read. Changes of the status of other
        /// sessions appear within a few seconds. Use events or wait to follow them.
        List "list" Read on Window -> Notifications, covers [] {}

        /// Mark notifications as read. They leave the list.
        ///
        /// Numbers that have left the list or belong to another window are skipped.
        /// An agent needs the manage permission for those of other sessions.
        MarkRead "mark-read" Layout on Window -> Changed, covers [] {
            /// Numbers from notification list. All by default.
            ids: Vec<u64> = "ID ...",
        }

        /// Remove notifications from the list without reading them.
        ///
        /// Listeners get notification.cleared instead of notification.read.
        /// Numbers that have left the list or belong to another window are skipped.
        /// An agent needs the manage permission for those of other sessions.
        Clear "clear" Layout on Window -> Changed, covers [] {
            /// Numbers from notification list. All by default.
            ids: Vec<u64> = "ID ...",
        }

        /// Stop notifications of a session from asking for attention.
        ///
        /// They count as read and never reach the list. events still reports them.
        /// This lasts until GladTerm closes and applies to all of its windows.
        Mute "mute" Manage on Pane -> Nothing, covers [] {}

        /// Let a muted session ask for attention again.
        Unmute "unmute" Manage on Pane -> Nothing, covers [] {}
    }
    service {}
    launcher {}
}
