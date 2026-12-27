//! `gladterm dock`
use super::{Nothing, Reply, values::table};
use crate::Direction;

choices! {
    pub enum Side {
        Left "left",
        Right "right",
        Bottom "bottom",
    }
}

choices! {
    /// Where a view can go.
    pub enum Place {
        Left "left",
        Right "right",
        Bottom "bottom",
        Tab "tab",
        Window "window",
    }
}

choices! {
    /// Views that can be open several times.
    pub enum Tool {
        Files "files",
        Editor "editor",
        Git "git",
        Sessions "sessions",
    }
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Left, Self::Right, Self::Bottom]
            .into_iter()
            .find(|side| side.name() == name)
    }
}

record! {
    /// One dock of a window.
    pub struct DockInfo {
        /// Number of the window
        pub window: u64,
        /// left, right or bottom
        pub side: String,
        /// Chosen width in pixels, for the bottom dock the height
        pub size: f32,
        /// Pixels in the window now. A small window shows less. 0 if the dock is empty
        pub shown: f32,
        /// The views in each stack. The first name of a stack is its first tab
        pub stacks: Vec<Vec<String>>,
        /// The view that was selected last
        pub active: Option<String>,
    }
}

record! {
    /// Files, Editor, Git, Sessions or a plugin view.
    pub struct ViewInfo {
        /// Number of the window
        pub window: u64,
        /// Name for other commands, such as files:5
        pub name: String,
        /// Its number, also for --view N of other groups. Null for plugins
        pub view: Option<u64>,
        /// Title in the window
        pub title: String,
        /// left, right, bottom or tab. closed after dock toggle
        pub place: String,
        /// Position of the tab from 1, for a view in a tab
        pub tab: Option<usize>,
        /// Pane number, for a view in a tab
        pub pane: Option<u64>,
        /// All views and terminals in the same stack, in order. Terminals are pane numbers
        pub stack: Vec<String>,
        /// Whether it is on the screen and not behind another one
        pub visible: bool,
        /// Folder of Files and Git, file of Editor
        pub path: Option<String>,
    }
}

record! {
    pub struct DockList {
        /// Number of the window
        pub window: u64,
        /// The three docks: window, side, size, shown, stacks, active
        pub docks: Vec<DockInfo>,
        /// Views in docks and tabs: window, name, view, title, place, tab, pane, stack, visible, path
        pub views: Vec<ViewInfo>,
    }
}

impl DockInfo {
    fn row(&self) -> [String; 5] {
        let stacks: Vec<_> = self.stacks.iter().map(|stack| stack.join(", ")).collect();
        [
            self.side.clone(),
            format!("{:.0}", self.size),
            format!("{:.0}", self.shown),
            self.active.clone().unwrap_or_default(),
            stacks.join(" | "),
        ]
    }
}

const DOCKS: [&str; 5] = ["DOCK", "SIZE", "SHOWN", "ACTIVE", "VIEWS"];

impl Reply for DockInfo {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        table(DOCKS, [self.row()])
    }
}

impl ViewInfo {
    fn spot(&self) -> String {
        match (self.tab, self.pane) {
            (Some(tab), Some(pane)) => format!("tab {tab}, pane {pane}"),
            _ => self.place.clone(),
        }
    }
}

impl Reply for ViewInfo {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        let hidden = self.place != "closed" && !self.visible;
        format!(
            "{}  {}  window {}{}",
            self.name.escape_debug(),
            self.spot(),
            self.window,
            if hidden { "  not visible" } else { "" }
        )
    }
}

impl Reply for DockList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        let docks = table(DOCKS, self.docks.iter().map(DockInfo::row));
        if self.views.is_empty() {
            return docks;
        }
        let views = self.views.iter().map(|view| {
            [
                view.name.clone(),
                view.spot(),
                if view.visible { "yes" } else { "no" }.to_owned(),
                view.path.clone().unwrap_or_default(),
            ]
        });
        format!(
            "{docks}\n\n{}",
            table(["VIEW", "PLACE", "VISIBLE", "PATH"], views)
        )
    }
}

commands! {
    "dock" "Docks and the views in them: Files, Editor, Git and Sessions.";
    window {
        /// List the docks and all views of a window.
        ///
        /// Other commands take the names in the VIEW column, such as files:5, or only
        /// the number. files alone works while the window has only one.
        List "list" Layout on Window -> DockList, covers [] {}

        /// Show a view.
        ///
        /// Opens a closed view in its usual dock, or brings the tab of an open one
        /// to the front of its stack. VIEW is files, editor, git, sessions,
        /// plugin:NAME or a name from dock list. Without --focus the selected pane
        /// stays in front, so a view behind it stays hidden.
        /// Opening a plugin view needs the permission "input".
        Show "show" Layout on Window focus -> ViewInfo, covers [] {
            /// The view.
            view: String = "VIEW",
        }

        /// Open another Files, Editor, Git or Sessions view.
        ///
        /// In the left dock, an Editor opens to the right of the other tools unless
        /// --split or --beside names another place.
        /// For example: dock new files --to tab --split right --beside 3
        New "new" Layout on Window focus -> ViewInfo, covers [] {
            /// The kind of view.
            tool: Tool = "TOOL",
            /// Where to open it, the left dock by default.
            to: Option<Place> = "--to PLACE",
            /// Split off this side instead of adding a tab to the stack.
            split: Option<Direction> = "--split SIDE",
            /// The stack to join or split: a view such as files:5, or a pane number
            /// with --to tab.
            beside: Option<String> = "--beside TARGET",
        }

        /// Close a view or all views in a dock.
        ///
        /// Refuses if a file has unsaved changes. The next dock show opens Files
        /// with the same folders.
        Hide "hide" Layout on Window -> Nothing, covers [] {
            /// A view, or left, right or bottom for a whole dock.
            target: String = "TARGET",
        }

        /// Close a view if it is visible, otherwise show it.
        ///
        /// Like dock hide and dock show.
        Toggle "toggle" Layout on Window focus -> ViewInfo, covers [] {
            /// The view.
            view: String = "VIEW",
        }

        /// Move a view to a dock, a tab or another window.
        ///
        /// Joins the active stack of a dock. In the left dock, an Editor stays to the
        /// right of the other tools unless --split or --beside names another place.
        /// PLACE tab makes a tab of its own, or joins or splits a pane with --beside.
        /// PLACE window opens a new window.
        /// A window without any view or terminal left closes, as with the mouse.
        /// The view with the keyboard needs --focus if typed text would reach another pane.
        Move "move" Layout on Window focus -> ViewInfo, covers ["menu.tab.MoveDock"] {
            /// The view.
            view: String = "VIEW",
            /// The place.
            to: Place = "PLACE",
            /// Split off this side instead of adding a tab to the stack.
            split: Option<Direction> = "--split SIDE",
            /// The stack to join or split: a view such as files:5, or a pane number
            /// with PLACE tab.
            beside: Option<String> = "--beside TARGET",
            /// Position in the stack, from 1. Also reorders within the same stack.
            position: Option<usize> = "--position N",
            /// Move into this open window.
            to_window: Option<u64> = "--to-window N",
        }

        /// Pin a view in a tab to the window.
        ///
        /// Moves its whole stack to a dock, like the pin button. A stack that also
        /// has terminals keeps them and moves only the view.
        Pin "pin" Layout on Window focus -> ViewInfo, covers ["menu.tab.Pin"] {
            /// The view.
            view: String = "VIEW",
            /// The dock. By default the one next to the view.
            side: Option<Side> = "--to SIDE",
        }

        /// Move a view and its stack from a dock into the visible tab.
        ///
        /// The new pane keeps its side and size, like the unpin button.
        Unpin "unpin" Layout on Window focus -> ViewInfo, covers ["menu.tab.Unpin"] {
            /// The view.
            view: String = "VIEW",
        }

        /// Resize a dock or a stack in a dock.
        ///
        /// Use one of --size, --by, --percent and --reset. The window limits the
        /// size, see SHOWN. A view name resizes its stack within a split dock and
        /// takes --percent or --reset.
        Resize "resize" Layout on Window -> DockInfo, covers [] {
            /// left, right or bottom, or a view in a split dock.
            target: String = "TARGET",
            /// Width in pixels, for the bottom dock the height.
            size: Option<f32> = "--size PIXELS",
            /// Grow by this many pixels. Negative numbers shrink, as in --by=-40.
            by: Option<f32> = "--by PIXELS",
            /// Share of the window, or of the split for a view.
            percent: Option<f32> = "--percent N",
            /// Restore the default size.
            reset: bool = "--reset",
        }

        /// Give the stacks of a dock equal shares at every divider.
        Balance "balance" Layout on Window -> DockInfo, covers [] {
            /// The dock.
            side: Side = "SIDE",
        }

        /// Add Files, Git and Sessions to the left dock.
        ///
        /// Like the sidebar button. Views that are open already stay where they are.
        Sidebar "sidebar" Layout on Window focus -> DockInfo, covers [] {}
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Code, find, parse};

    fn read(command: &str, line: &str) -> Result<InWindow, Code> {
        let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        let parsed = parse(find(command).unwrap(), &words).map_err(|e| e.code)?;
        let name = command.strip_prefix("dock ").unwrap();
        InWindow::parse(name, &parsed.call.args)
            .unwrap()
            .map_err(|e| e.code)
    }

    #[test]
    fn a_move_names_its_place_stack_and_position() {
        let request = read(
            "dock move",
            "files:5 tab --split left --beside 3 --position 2 --to-window 9",
        );
        assert!(matches!(
            request,
            Ok(InWindow::Move {
                to: Place::Tab,
                split: Some(Direction::Left),
                position: Some(2),
                to_window: Some(9),
                ..
            })
        ));
        for wrong in ["files", "files middle", "files left --split sideways"] {
            assert_eq!(read("dock move", wrong).unwrap_err(), Code::Usage);
        }
    }

    #[test]
    fn a_dock_can_shrink() {
        let request = read("dock resize", "left --by=-40");
        assert!(matches!(request, Ok(InWindow::Resize { by: Some(by), .. }) if by == -40.));
    }

    #[test]
    fn sides_have_the_names_of_the_command_line() {
        for name in ["left", "right", "bottom"] {
            let side = Side::named(name).unwrap();
            assert_eq!(serde_json::to_value(side).unwrap(), name);
        }
        assert_eq!(Side::named("top"), None);
    }
}
