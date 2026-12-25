//! `gladterm tab`
use super::{FilePath, Reply, values::table};

choices! {
    /// The tools that can be opened from the toolbar.
    pub enum Tool {
        Files "files",
        Editor "editor",
        Git "git",
        Sessions "sessions",
    }
}

choices! {
    /// The color of a tab. The theme decides about the exact shade.
    #[derive(Default)]
    pub enum TabColor {
        #[default]
        None "none",
        Red "red",
        Yellow "yellow",
        Green "green",
        Blue "blue",
        Purple "purple",
    }
}

impl TabColor {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Red,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
    ];

    pub fn is_none(&self) -> bool {
        *self == Self::None
    }
}

record! {
    /// One tab of a window.
    pub struct TabInfo {
        /// Position in the window, from 1
        pub tab: usize,
        /// The title on the tab
        pub title: String,
        /// The title that someone chose, or null
        pub name: Option<String>,
        /// none, red, yellow, green, blue or purple
        pub color: TabColor,
        /// Whether this tab is visible
        pub active: bool,
        /// The selected pane
        pub pane: u64,
        /// Every pane in the tab, tools included
        pub panes: Vec<u64>,
        /// The local sessions in the tab
        pub sessions: Vec<u64>,
        /// files, editor, git or sessions if the selected pane is that tool, otherwise null
        pub tool: Option<Tool>,
    }
}

record! {
    /// The tabs of one window.
    pub struct TabList {
        /// Number of the window
        pub window: u64,
        /// One entry per tab: tab, title, name, color, active, pane, panes, sessions, tool
        pub tabs: Vec<TabInfo>,
    }
}

impl Reply for TabList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let numbers = |list: &[u64]| {
            let list: Vec<_> = list.iter().map(u64::to_string).collect();
            list.join(",")
        };
        let row = |t: &TabInfo| {
            [
                format!("{}{}", t.tab, if t.active { "*" } else { "" }),
                numbers(&t.panes),
                numbers(&t.sessions),
                t.title.clone(),
            ]
        };
        table(
            ["TAB", "PANES", "SESSIONS", "TITLE"],
            self.tabs.iter().map(row),
        )
    }
}

record! {
    /// Where a tab is now.
    pub struct TabPlace {
        /// Number of the window
        pub window: u64,
        /// Position in the window, from 1
        pub tab: usize,
        /// The selected pane
        pub pane: u64,
        /// The session in that pane, or null for a tool
        pub session: Option<u64>,
        /// Whether the tab is visible in its window
        pub active: bool,
    }
}

impl Reply for TabPlace {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = format!("window {}  tab {}  pane {}", self.window, self.tab, self.pane);
        if let Some(session) = self.session {
            text.push_str(&format!("  session {session}"));
        }
        text
    }
}

commands! {
    "tab" "Tabs of a window.";
    window {
        /// List the tabs of a window.
        ///
        /// An asterisk marks the visible tab.
        List "list" Layout on Window -> TabList, covers [] {}
        /// Open a tab with a shell, a program, an agent, a tool or a running session.
        ///
        /// A shell starts in the folder of the calling terminal. Without --focus the
        /// tab opens in the background. Several calls can run at the same time.
        New "new" Layout on Window focus -> TabPlace, covers [
            "tab.new", "menu.tab.Launch", "menu.tab.Open", "menu.tab.ForegroundAcp", "chat.acp",
        ] {
            /// Start an agent from the New menu, such as claude, codex or opencode.
            agent: Option<String> = "--agent NAME",
            /// Open a tool instead of a terminal.
            tool: Option<Tool> = "--tool NAME",
            /// Attach a session that runs without a tab, see terminal list.
            attach: Option<u64> = "--attach SESSION",
            /// Only watch the attached session. Another window can keep control.
            watch: bool = "--watch",
            /// Folder to start in.
            directory: Option<FilePath> = "--directory DIR",
            /// Position from 1. The default is the end.
            position: Option<usize> = "--position N",
            /// Title of the tab.
            title: Option<String> = "--title TEXT",
            /// Program and arguments.
            argv: Vec<String> = "-- COMMAND ...",
        }
        /// Close a tab, all others or those to its right.
        ///
        /// Say what happens to running sessions with --keep or --end, unless Settings
        /// already keeps them. A kept session appears in terminal list and returns with
        /// tab new --attach. Unsaved files and drafts stop the command without --discard.
        Close "close" Layout on Tab -> super::Nothing, covers [
            "tab.close", "tab.close_others", "tab.close_right",
            "menu.tab.Close", "menu.close.Tab", "menu.close.EndTab", "menu.close.Others", "menu.close.Right",
        ] {
            /// Close every other tab instead.
            others: bool = "--others",
            /// Close the tabs to the right instead.
            right: bool = "--right",
            /// Leave the sessions running in the background.
            keep: bool = "--keep",
            /// End the sessions and delete their history. Asks for permission.
            end: bool = "--end",
            /// Lose unsaved files and drafts. Asks for permission.
            discard: bool = "--discard",
        }
        /// Show a tab in its window.
        ///
        /// window focus also raises the window.
        Focus "focus" Layout on Tab -> TabPlace, covers ["menu.tab.Select", "menu.tab.Visit", "menu.tab.OpenMessage"] {}
        /// Show the next tab, after the last one the first.
        Next "next" Layout on Window -> TabPlace, covers ["tab.next"] {}
        /// Show the previous tab, before the first one the last.
        Previous "previous" Layout on Window -> TabPlace, covers ["tab.previous"] {}
        /// Show the tab that was visible before this one.
        Last "last" Layout on Window -> TabPlace, covers ["tab.last"] {}
        /// Move a tab within its window, to another window or to a new one.
        ///
        /// Sessions, drafts and open files move with it. Pane numbers change in another
        /// window. Both windows must belong to the same running desktop.
        /// The visible tab needs --focus to leave its window if typed text would reach
        /// another tab.
        Move "move" Layout on Tab focus -> TabPlace, covers [
            "tab.move_left", "tab.move_right", "menu.tab.MoveTab",
        ] {
            /// New position from 1.
            position: Option<usize> = "--position N",
            /// One position toward the start.
            left: bool = "--left",
            /// One position toward the end.
            right: bool = "--right",
            /// Another window, see window list. It can be combined with --position.
            to_window: Option<u64> = "--to-window N",
            /// A new window.
            new_window: bool = "--new-window",
        }
        /// Set the title of a tab or restore the automatic one.
        Rename "rename" Layout on Tab -> super::Nothing, covers ["tab.rename", "menu.tab.RenameTab"] {
            /// One line of up to 80 characters.
            title: Option<String> = "TITLE",
            /// Restore the automatic title.
            reset: bool = "--reset",
        }
        /// Give a tab a color.
        Color "color" Layout on Tab -> super::Nothing, covers ["tab.color", "menu.tab.ColorTab"] {
            /// Name of the color, or none.
            color: TabColor = "COLOR",
        }
        /// Open a copy of a tab beside it.
        ///
        /// The copy has the same folders, splits, title and color. Terminals start a new
        /// shell and agents a new conversation. Programs and commands that ran in a shell
        /// do not start again. Copying an agent needs the input permission.
        Duplicate "duplicate" Layout on Tab focus -> TabPlace, covers [
            "tab.duplicate", "menu.tab.DuplicateTab",
        ] {}
        /// Open the tab that was closed last in this window.
        ///
        /// Tabs with a terminal on another host are skipped. Reopen those in the window.
        /// Sessions that still run come back. Others start a new shell in the same folder,
        /// and agents continue their saved conversation when the tab is shown, which needs
        /// the input permission. A window remembers its last 10 closed tabs until it closes.
        Reopen "reopen" Layout on Window focus -> TabPlace, covers ["tab.reopen"] {}
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        commands::{Code, WindowRequest, find, parse},
        permission::Level,
    };

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_new_tab_reads_its_options_and_a_program_counts_as_input() {
        let spec = find("tab new").unwrap();
        let parsed = parse(
            spec,
            &words("--title Build --position 2 --focus -- make --jobs 4"),
        )
        .unwrap();
        assert!(parsed.call.focus);
        assert_eq!(parsed.call.level(spec), Level::Input);
        let Ok(WindowRequest::Tab(InWindow::New {
            title,
            position,
            argv,
            tool,
            ..
        })) = WindowRequest::new(&parsed.call)
        else {
            panic!("not a new tab");
        };
        assert_eq!((title.as_deref(), position), (Some("Build"), Some(2)));
        assert_eq!(argv, ["make", "--jobs", "4"]);
        assert_eq!(tool, None);
        let plain = parse(spec, &[]).unwrap();
        assert_eq!(plain.call.level(spec), Level::Layout);
        let wrong = parse(spec, &words("--tool browser")).unwrap_err();
        assert_eq!(wrong.code, Code::Usage);
    }

    #[test]
    fn a_color_is_one_of_the_list_and_none_removes_it() {
        let spec = find("tab color").unwrap();
        for (name, color) in [("none", TabColor::None), ("purple", TabColor::Purple)] {
            let parsed = parse(spec, &words(name)).unwrap();
            let Ok(WindowRequest::Tab(InWindow::Color { color: found })) =
                WindowRequest::new(&parsed.call)
            else {
                panic!("not a color");
            };
            assert_eq!(found, color);
        }
        assert_eq!(parse(spec, &words("#ff0000")).unwrap_err().code, Code::Usage);
    }

    #[test]
    fn text_names_the_place_for_later_commands() {
        let mut place = TabPlace {
            window: 9,
            tab: 2,
            pane: 5,
            session: Some(7),
            active: false,
        };
        assert_eq!(place.text(), "window 9  tab 2  pane 5  session 7");
        place.session = None;
        assert_eq!(place.text(), "window 9  tab 2  pane 5");
    }
}
