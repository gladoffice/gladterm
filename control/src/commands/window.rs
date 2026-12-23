//! `gladterm window`
use super::{Call, Failure, FilePath, Reply, find, tab::TabPlace, tab::Tool, values::table};
use crate::Client;
use serde_json::Value as Json;
use std::io;

choices! {
    /// The new state of a window, on by default.
    pub enum Switch {
        On "on",
        Off "off",
        Toggle "toggle",
    }
}

choices! {
    /// The pages of the settings window.
    pub enum Page {
        Appearance "appearance",
        Language "language",
        Fonts "fonts",
        Acp "acp",
        Hosts "hosts",
        Plugins "plugins",
        Keys "keys",
        Terminal "terminal",
        Search "search",
        Tools "tools",
        About "about",
    }
}

choices! {
    /// The sections of the search window.
    pub enum Section {
        Terminals "terminals",
        Files "files",
        Conversations "conversations",
        Commands "commands",
        Help "help",
    }
}

record! {
    /// One window.
    pub struct WindowEntry {
        /// Number for --window
        pub window: u64,
        /// The chosen title or that of the visible tab
        pub title: String,
        /// Whether it shows the calling terminal
        pub current: bool,
        /// Whether it has the keyboard, or null if the window is older than this command
        pub focused: Option<bool>,
        /// Number of tabs, or null if the window is older than this command
        pub tabs: Option<usize>,
        /// Number of local terminal panes
        pub panes: usize,
    }
}

record! {
    /// Every window of this user.
    pub struct WindowList {
        /// One entry per window: window, title, current, focused, tabs, panes
        pub windows: Vec<WindowEntry>,
    }
}

impl Reply for WindowList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |w: &WindowEntry| {
            [
                format!("{}{}", w.window, if w.current { "*" } else { "" }),
                w.tabs.map_or_else(String::new, |n| n.to_string()),
                w.panes.to_string(),
                w.title.clone(),
            ]
        };
        table(
            ["WINDOW", "TABS", "PANES", "TITLE"],
            self.windows.iter().map(row),
        )
    }
}

record! {
    /// The state of one window.
    pub struct WindowState {
        /// Number of the window
        pub window: u64,
        /// The chosen title or that of the visible tab
        pub title: String,
        /// The title that someone chose, or null
        pub name: Option<String>,
        /// Whether it has the keyboard
        pub focused: bool,
        /// Whether it is maximized
        pub maximized: bool,
        /// Whether it is full screen
        pub fullscreen: bool,
        /// Width in logical pixels
        pub width: u32,
        /// Height in logical pixels
        pub height: u32,
        /// Number of tabs
        pub tabs: usize,
        /// The visible tab from 1, or null without tabs
        pub tab: Option<usize>,
        /// The selected pane, or null without tabs
        pub pane: Option<u64>,
        /// The project folder of the window
        pub project: String,
        /// Why commands that change tabs have to wait, or null
        pub blocked: Option<String>,
    }
}

impl Reply for WindowState {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut state = Vec::new();
        for (on, name) in [
            (self.focused, "focused"),
            (self.maximized, "maximized"),
            (self.fullscreen, "full screen"),
        ] {
            if on {
                state.push(name);
            }
        }
        let number = |n: Option<u64>| n.map_or("-".to_owned(), |n| n.to_string());
        let mut lines = vec![
            format!("window   {}", self.window),
            format!("title    {}", self.title.escape_debug()),
            format!("size     {}x{}", self.width, self.height),
            format!("tab      {} of {}", number(self.tab.map(|n| n as u64)), self.tabs),
            format!("pane     {}", number(self.pane)),
            format!("project  {}", self.project.escape_debug()),
        ];
        if !state.is_empty() {
            lines.push(format!("state    {}", state.join(", ")));
        }
        if let Some(reason) = &self.blocked {
            lines.push(format!("blocked  {reason}"));
        }
        lines.join("\n")
    }
}

commands! {
    "window" "Desktop windows.";
    window {
        /// Show the state of a window: size, visible tab and project folder.
        Get "get" Layout on Window -> WindowState, covers [] {}
        /// Open a window with a shell, a program, an agent or a tool.
        ///
        /// It belongs to the desktop of the selected window. Start the first window with
        /// gladterm open. The desktop environment can still raise a new window.
        New "new" Layout on Window focus -> TabPlace, covers ["menu.tab.NewWindow"] {
            /// Start an agent from the New menu, such as claude, codex or opencode.
            agent: Option<String> = "--agent NAME",
            /// Open a tool instead of a terminal.
            tool: Option<Tool> = "--tool NAME",
            /// Folder to start in.
            directory: Option<FilePath> = "--directory DIR",
            /// Title of the window.
            title: Option<String> = "--title TEXT",
            /// Program and arguments.
            argv: Vec<String> = "-- COMMAND ...",
        }
        /// Close a window with all its tabs.
        ///
        /// Say what happens to running sessions with --keep or --end, unless Settings
        /// already keeps them. Unsaved files and drafts stop the command without --discard.
        /// Sessions without a tab always keep running.
        Close "close" Layout on Window -> super::Nothing, covers [] {
            /// Leave the sessions running in the background.
            keep: bool = "--keep",
            /// End the sessions and delete their history. Asks for permission.
            end: bool = "--end",
            /// Lose unsaved files and drafts. Asks for permission.
            discard: bool = "--discard",
        }
        /// Raise a window and give it the keyboard, also after minimizing.
        Focus "focus" Layout on Window -> super::Nothing, covers [] {}
        /// Set the title of a window or restore the automatic one.
        Rename "rename" Layout on Window -> super::Nothing, covers [] {
            /// One line of up to 80 characters.
            title: Option<String> = "TITLE",
            /// Restore the automatic title.
            reset: bool = "--reset",
        }
        /// Change the size of a window in logical pixels.
        ///
        /// The desktop environment can choose another size. See window get.
        Resize "resize" Layout on Window -> super::Nothing, covers [] {
            /// At least 540.
            width: Option<u32> = "--width N",
            /// At least 360.
            height: Option<u32> = "--height N",
        }
        /// Minimize a window. window focus brings it back.
        Minimize "minimize" Layout on Window -> super::Nothing, covers ["window.minimize"] {}
        /// Maximize a window or restore its size.
        Maximize "maximize" Layout on Window -> super::Nothing, covers ["window.maximize"] {
            /// on, off or toggle. The default is on.
            state: Option<Switch> = "STATE",
        }
        /// Show a window full screen or restore its size.
        Fullscreen "fullscreen" Layout on Window -> super::Nothing, covers ["window.fullscreen"] {
            /// on, off or toggle. The default is on.
            state: Option<Switch> = "STATE",
        }
        /// Open the settings window for the user, which takes the keyboard.
        ///
        /// An open dialog or unsaved change there can keep its page.
        Settings "settings" Layout on Window -> super::Nothing, covers [] {
            /// The page to show. The default is the last one.
            page: Option<Page> = "PAGE",
        }
        /// Open the search window for the user, which takes the keyboard.
        Search "search" Layout on Window -> super::Nothing, covers ["commands.open", "help.open"] {
            /// The section to show. The default is terminals.
            section: Option<Section> = "SECTION",
        }
    }
    service {}
    launcher {
        /// List the windows of this user.
        ///
        /// An asterisk marks the window with the calling terminal.
        List "list" Layout on Nothing -> WindowList, covers [] {}
    }
}

/// Answer in the `gladterm` program, because no window knows all others.
pub fn launch(request: InLauncher) -> Result<Json, Failure> {
    let InLauncher::List {} = request;
    let caller = std::env::var("GLADTERM_SESSION").ok();
    let state = Call::new(find("window get").unwrap());
    let windows = Client::windows()?
        .into_iter()
        .map(|info| {
            // A window can close meanwhile or run an older version.
            let details = Client::connect(Some(info.window))
                .map_err(Failure::from)
                .and_then(|window| window.command(&state, |_| Ok(())))
                .ok()
                .and_then(|value| serde_json::from_value::<WindowState>(value).ok());
            let active = || info.panes.iter().find(|pane| pane.active);
            let title = match &details {
                Some(state) => state.title.clone(),
                None => info
                    .title
                    .clone()
                    .or_else(|| active().map(|pane| pane.title.clone()))
                    .unwrap_or_default(),
            };
            WindowEntry {
                window: info.window,
                title,
                current: info.panes.iter().any(|pane| {
                    !pane.watching
                        && caller.as_deref()
                            == Some(&format!("{}:{}", pane.instance, pane.session))
                }),
                focused: details.as_ref().map(|state| state.focused),
                tabs: details.as_ref().map(|state| state.tabs),
                panes: info.panes.len(),
            }
        })
        .collect();
    serde_json::to_value(WindowList { windows }).map_err(|e| io::Error::from(e).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{WindowRequest, parse};

    #[test]
    fn a_state_is_optional_and_checked() {
        let spec = find("window maximize").unwrap();
        let state = |words: &[&str]| {
            let words: Vec<_> = words.iter().map(|w| (*w).to_owned()).collect();
            let call = parse(spec, &words)?.call;
            match WindowRequest::new(&call)? {
                WindowRequest::Window(InWindow::Maximize { state }) => Ok(state),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(state(&[]), Ok::<_, Failure>(None));
        assert_eq!(state(&["off"]), Ok(Some(Switch::Off)));
        assert_eq!(
            state(&["maybe"]).unwrap_err().code,
            crate::commands::Code::Usage
        );
    }

    #[test]
    fn an_older_window_leaves_its_details_empty() {
        let list = WindowList {
            windows: vec![WindowEntry {
                window: 42,
                title: "a\nb".into(),
                current: true,
                focused: None,
                tabs: None,
                panes: 3,
            }],
        };
        let text = list.text();
        assert_eq!(text.lines().count(), 2);
        assert!(text.ends_with("42*     -     3      a\\nb"), "{text}");
    }
}

/// Commands that need no window or several of them, also in other processes.
pub fn launch(request: InLauncher) -> Result<serde_json::Value, super::Failure> {
    match request {}
}
