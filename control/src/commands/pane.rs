//! `gladterm pane`
use super::{Failure, FilePath, Kind, Nothing, Reply, Value, values::table};
use crate::Direction;
use serde::{Deserialize, Serialize, de::Error};

/// A length in cells or percent, or a change of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Cells(u32),
    Percent(f32),
    MoreCells(i32),
    MorePercent(f32),
}

impl Size {
    fn read(text: &str) -> Option<Self> {
        let change = text.starts_with(['+', '-']);
        let size = if let Some(number) = text.strip_suffix('%') {
            let number: f32 = number.parse().ok()?;
            if !number.is_finite() || number == 0. || number.abs() > 100. {
                return None;
            }
            if change {
                Self::MorePercent(number)
            } else {
                Self::Percent(number)
            }
        } else if change {
            Self::MoreCells(text.parse().ok().filter(|n| *n != 0)?)
        } else {
            Self::Cells(text.parse().ok().filter(|n| *n != 0)?)
        };
        Some(size)
    }
}

impl std::fmt::Display for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cells(n) => write!(f, "{n}"),
            Self::Percent(n) => write!(f, "{n}%"),
            Self::MoreCells(n) => write!(f, "{n:+}"),
            Self::MorePercent(n) => write!(f, "{n:+}%"),
        }
    }
}

impl Serialize for Size {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Size {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Lua can pass a plain number.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Input {
            Cells(u32),
            Text(String),
        }
        let text = match Input::deserialize(deserializer)? {
            Input::Cells(cells) => cells.to_string(),
            Input::Text(text) => text,
        };
        Self::read(&text).ok_or_else(|| {
            D::Error::custom(format!(
                "Use a size such as 80, 40%, +5 or -10%, not {text:?}."
            ))
        })
    }
}

impl Value for Size {
    const KIND: Kind = Kind::Text;
}

choices! {
    pub enum Toward {
        Left "left",
        Right "right",
        Up "up",
        Down "down",
        Next "next",
        Previous "previous",
    }
}

choices! {
    pub enum Tool {
        Files "files",
        Editor "editor",
        Git "git",
        Sessions "sessions",
    }
}

record! {
    /// A pane of a tab, with a terminal or a tool.
    pub struct Pane {
        /// Number of the pane in its window
        pub pane: u64,
        /// Position of its tab, from 1
        pub tab: usize,
        /// terminal, files, editor, git, sessions, plugin or agent
        pub kind: String,
        /// Number of the terminal session
        pub session: Option<u64>,
        /// The service that runs the session
        pub instance: Option<String>,
        /// The remote host of the terminal
        pub host: Option<String>,
        /// Title of the tab
        pub title: String,
        /// Selected in the visible tab
        pub active: bool,
        /// On the screen now
        pub visible: bool,
        /// Fills its tab
        pub zoomed: bool,
        /// The other panes that share its place as a stack
        pub stack: Vec<u64>,
        /// Shown without control of the terminal
        pub watching: bool,
        /// Lines of the terminal, or what would fit into a tool
        pub rows: usize,
        /// Columns of the terminal, or what would fit into a tool
        pub cols: usize,
    }
}

record! {
    /// The panes of one window.
    pub struct PaneList {
        /// Number of the window
        pub window: u64,
        /// One entry per pane: pane, tab, kind, session, instance, host, title, active, visible, zoomed, stack, watching, rows, cols
        pub panes: Vec<Pane>,
    }
}

impl Reply for PaneList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |p: &Pane| {
            [
                format!("{}{}", p.pane, if p.active { "*" } else { "" }),
                p.tab.to_string(),
                p.session.map_or_else(String::new, |id| id.to_string()),
                p.kind.clone(),
                format!("{}x{}", p.cols, p.rows),
                p.title.clone(),
            ]
        };
        table(
            ["PANE", "TAB", "SESSION", "KIND", "SIZE", "TITLE"],
            self.panes.iter().map(row),
        )
    }
}

record! {
    /// Where a pane is after a command.
    pub struct Placed {
        /// Number of its window
        pub window: u64,
        /// Position of its tab, from 1
        pub tab: usize,
        /// Number of the pane. It changes when a pane moves to another window
        pub pane: u64,
        /// Number of its terminal session
        pub session: Option<u64>,
        /// Lines that fit into the pane
        pub rows: usize,
        /// Columns that fit into the pane
        pub cols: usize,
    }
}

impl Reply for Placed {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let session = self
            .session
            .map_or_else(String::new, |id| format!(", session {id}"));
        format!(
            "Pane {}, tab {}, window {}{session}, {}x{}",
            self.pane, self.tab, self.window, self.cols, self.rows
        )
    }
}

record! {
    /// The text size of a terminal pane.
    pub struct Font {
        /// Number of the pane
        pub pane: u64,
        /// Size in pixels
        pub size: f32,
    }
}

impl Reply for Font {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        format!("{} px", self.size)
    }
}

/// The place that `pane move` puts a pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Beside(u64, Direction, Option<Size>),
    Stack(u64),
    Tab(usize, Direction, Option<Size>),
    NewTab,
    NewWindow,
}

/// The options of `pane move`, before they are checked.
#[derive(Default)]
pub struct Destination {
    pub beside: Option<u64>,
    pub stack: Option<u64>,
    pub to_tab: Option<usize>,
    pub new_tab: bool,
    pub to_window: Option<u64>,
    pub new_window: bool,
    pub side: Option<Direction>,
    pub size: Option<Size>,
}

impl Destination {
    pub fn place(&self) -> Result<Place, Failure> {
        let side = self.side.unwrap_or(Direction::Right);
        let mut places = [
            self.beside.map(|pane| Place::Beside(pane, side, self.size)),
            self.stack.map(Place::Stack),
            self.to_tab.map(|tab| Place::Tab(tab, side, self.size)),
            self.new_tab.then_some(Place::NewTab),
            self.new_window.then_some(Place::NewWindow),
        ]
        .into_iter()
        .flatten();
        let place = match (places.next(), self.to_window) {
            (Some(Place::NewWindow), Some(_)) => None,
            (None, Some(_)) => Some(Place::NewTab),
            (place, _) => place,
        };
        let Some(place) = place.filter(|_| places.next().is_none()) else {
            return Err(Failure::usage(
                "Choose one of --beside, --stack, --to-tab, --new-tab and --new-window. --to-window can be alone or with one of the first four.",
            ));
        };
        if (self.side.is_some() || self.size.is_some())
            && !matches!(place, Place::Beside(..) | Place::Tab(..))
        {
            return Err(Failure::usage(
                "--side and --size need --beside or --to-tab.",
            ));
        }
        split_size(self.size)?;
        Ok(place)
    }
}

/// A new pane has no size yet that could change.
pub fn split_size(size: Option<Size>) -> Result<(), Failure> {
    match size {
        Some(Size::MoreCells(_) | Size::MorePercent(_)) => Err(Failure::usage(
            "Use --size with a size such as 80 or 40%, without a sign.",
        )),
        _ => Ok(()),
    }
}

/// Check NAME=VALUE.
pub fn variables(env: &[String]) -> Result<(), Failure> {
    let valid = |item: &String| {
        item.split_once('=').is_some_and(|(name, _)| {
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    // Do not repeat the text. It can be a secret.
    if env.iter().all(valid) {
        Ok(())
    } else {
        Err(Failure::usage("Use --env NAME=VALUE."))
    }
}

commands! {
    "pane" "Panes in the tabs of a window.";
    window {
        /// List the panes of a window.
        ///
        /// An asterisk marks the active pane.
        List "list" Layout on Window -> PaneList, covers [] {}

        /// Open a new terminal, agent or tool beside a pane.
        ///
        /// It starts in the folder of that pane. Without a program it runs your shell.
        /// A program, an agent and --env need the permission input.
        /// Example: gladterm pane split right --size 40% -- make test
        Split "split" Layout on Pane focus -> Placed,
            covers ["pane.split_right", "pane.split_down", "pane.split_left", "pane.split_up"] {
            /// Where the new pane appears.
            side: Direction = "SIDE",
            /// Columns, or lines for up and down, or percent of the divided space. Half by default.
            size: Option<Size> = "--size SIZE",
            /// Divide the whole tab instead of one pane, such as for a terminal below all panes.
            whole_tab: bool = "--whole-tab",
            /// Start in this folder.
            directory: Option<FilePath> = "--directory DIR",
            /// Set an environment variable. Can be repeated.
            env: Vec<String> = "--env NAME=VALUE",
            /// Open Chat with this agent, such as claude, codex or opencode.
            agent: Option<String> = "--agent NAME",
            /// Open a tool instead of a terminal.
            tool: Option<Tool> = "--tool TOOL",
            /// The program and its arguments.
            argv: Vec<String> = "-- COMMAND ...",
        }

        /// Show an existing session in a new pane.
        ///
        /// See terminal list for the sessions.
        Attach "attach" Layout on Pane focus -> Placed, covers [] {
            /// Number of the session to show.
            show: u64 = "SESSION",
            /// Where the new pane appears. Right by default.
            side: Option<Direction> = "--side SIDE",
            /// Columns, or lines for up and down, or percent of the divided pane. Half by default.
            size: Option<Size> = "--size SIZE",
            /// Only watch, for a session that another window controls.
            watch: bool = "--watch",
        }

        /// Close a pane.
        ///
        /// Without --keep or --end, the setting for closing tabs decides about the session. If it is
        /// "ask", choose one. A running program, a changed file or a message draft is never lost
        /// without the option for it. --end needs the permission manage, also --discard if
        /// something gets lost. --save needs input if a file has changed.
        Close "close" Layout on Pane -> Nothing, covers ["pane.close", "pane.detach", "menu.close.Pane", "menu.close.Detach"] {
            /// Leave the session and its program running in the background.
            keep: bool = "--keep",
            /// End the session and delete its history.
            end: bool = "--end",
            /// With --end, also stop a running program.
            force: bool = "--force",
            /// Save changed files first. With --keep, also keep the draft of a message for later.
            save: bool = "--save",
            /// Lose changed files and the draft of a message.
            discard: bool = "--discard",
        }

        /// Select a pane, its tab and its place in a stack.
        ///
        /// Without TOWARD, select the pane itself. The window does not come to the front.
        /// Example: gladterm pane focus --pane 3
        Focus "focus" Layout on Pane -> Placed,
            covers ["pane.left", "pane.right", "pane.up", "pane.down", "pane.next", "pane.previous"] {
            /// Select the pane in this direction instead.
            toward: Option<Toward> = "TOWARD",
        }

        /// Move a pane with its running program.
        ///
        /// Choose one place. In another window the pane gets a new number, see the result.
        /// The pane with the keyboard needs --focus if typed text would reach another pane.
        /// Example: gladterm pane move --pane 3 --beside 1 --side down
        Move "move" Layout on Pane focus -> Placed, covers ["pane.to_tab"] {
            /// Beside this pane.
            beside: Option<u64> = "--beside PANE",
            /// Into the same place as this pane, as a stack with a row of tabs.
            stack: Option<u64> = "--stack PANE",
            /// Beside the selected pane of this tab, from 1.
            to_tab: Option<usize> = "--to-tab TAB",
            /// Into a tab of its own.
            new_tab: bool = "--new-tab",
            /// Into this window. The numbers above then belong to that window.
            to_window: Option<u64> = "--to-window WINDOW",
            /// Into a new window.
            new_window: bool = "--new-window",
            /// The side for --beside and --to-tab. Right by default.
            side: Option<Direction> = "--side SIDE",
            /// Columns, or lines for up and down, or percent of the divided pane. Half by default.
            size: Option<Size> = "--size SIZE",
        }

        /// Exchange the places of two panes.
        ///
        /// They can be in different tabs of the window.
        /// The pane with the keyboard needs --focus if typed text would reach another pane.
        Swap "swap" Layout on Pane focus -> Placed, covers [] {
            /// The nearest pane in this direction.
            toward: Option<Toward> = "TOWARD",
            /// Or the pane with this number.
            with: Option<u64> = "--with PANE",
        }

        /// Move every pane of a tab to the next place.
        ///
        /// The division of the tab stays as it is.
        Rotate "rotate" Layout on Tab -> Nothing, covers ["pane.rotate"] {}

        /// Change the size of a pane.
        ///
        /// SIZE is a number of cells or percent of the tab: 80, 40%. With a sign it changes the
        /// current size: +5, -10%. The neighbor on the other side of the divider gets the rest.
        Resize "resize" Layout on Pane -> Placed,
            covers ["pane.widen", "pane.narrow", "pane.taller", "pane.shorter"] {
            /// New width.
            cols: Option<Size> = "--cols SIZE",
            /// New height.
            rows: Option<Size> = "--rows SIZE",
        }

        /// Give both sides of every divider in a tab the same space.
        Balance "balance" Layout on Tab -> Nothing, covers ["pane.balance"] {
            /// Only the divider next to the pane.
            nearest: bool = "--nearest",
        }

        /// Let a pane fill its tab.
        ///
        /// The other panes keep running. A pane that is not selected needs --focus.
        Zoom "zoom" Layout on Pane focus -> Nothing, covers ["pane.zoom", "menu.tab.ZoomPane"] {
            /// Show all panes again.
            off: bool = "--off",
        }

        /// Name the session in a pane.
        ///
        /// Sessions shows the name. For the title of a tab use tab rename.
        Rename "rename" Layout on Pane -> Nothing, covers [] {
            /// The new name.
            title: Option<String> = "TITLE",
            /// Restore the default name.
            reset: bool = "--reset",
        }

        /// Show or change the text size of a terminal pane.
        ///
        /// Without an option, print the size. The setting for new terminals does not change.
        Font "font" Layout on Pane -> Font, covers ["font.increase", "font.decrease", "font.reset"] {
            /// Pixels from 10 to 32, or a change such as +1 or -2.
            size: Option<String> = "--size SIZE",
            /// Return to the size in Settings.
            reset: bool = "--reset",
        }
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

    fn read(line: &str) -> Result<InWindow, Failure> {
        let mut words = line.split_whitespace().map(str::to_owned);
        let spec = find(&format!("pane {}", words.next().unwrap())).unwrap();
        let parsed = parse(spec, &words.collect::<Vec<_>>())?;
        match WindowRequest::new(&parsed.call)? {
            WindowRequest::Pane(request) => Ok(request),
            _ => unreachable!(),
        }
    }

    #[test]
    fn sizes_are_cells_or_percent_and_a_sign_changes_them() {
        for (text, size) in [
            ("80", Size::Cells(80)),
            ("40%", Size::Percent(40.)),
            ("12.5%", Size::Percent(12.5)),
            ("+5", Size::MoreCells(5)),
            ("-10%", Size::MorePercent(-10.)),
        ] {
            assert_eq!(Size::read(text), Some(size), "{text}");
            assert_eq!(size.to_string(), text);
            let json = serde_json::to_value(size).unwrap();
            assert_eq!(serde_json::from_value::<Size>(json).unwrap(), size);
        }
        for text in ["", "0", "0%", "-0", "101%", "NaN%", "4.5", "x", "--5", "%"] {
            assert_eq!(Size::read(text), None, "{text}");
        }
        assert_eq!(
            serde_json::from_value::<Size>(80.into()).unwrap(),
            Size::Cells(80)
        );
    }

    #[test]
    fn a_split_takes_a_size_variables_and_a_literal_program() {
        let request = read("split left --size 30% --whole-tab --env A=1 --env B= -- make --size 3").unwrap();
        let InWindow::Split {
            side,
            size,
            whole_tab: true,
            env,
            argv,
            ..
        } = request
        else {
            panic!("{request:?}");
        };
        assert_eq!((side, size), (Direction::Left, Some(Size::Percent(30.))));
        assert_eq!(env, ["A=1", "B="]);
        assert_eq!(argv, ["make", "--size", "3"]);
        assert!(variables(&env).is_ok());
        for bad in ["A", "=1", "1A=2", "A-B=1", "--split-string=x"] {
            let error = variables(&[bad.to_owned()]).unwrap_err();
            assert_eq!(error.code, Code::Usage);
            // It does not repeat the text.
            assert_eq!(error.message, "Use --env NAME=VALUE.");
        }
        assert_eq!(read("split left --size wide").unwrap_err().code, Code::Usage);
        assert!(split_size(Some(Size::MoreCells(5))).is_err());
    }

    #[test]
    fn a_negative_change_needs_no_separator() {
        assert!(matches!(
            read("resize --cols -5 --rows 50%"),
            Ok(InWindow::Resize {
                cols: Some(Size::MoreCells(-5)),
                rows: Some(Size::Percent(50.)),
            })
        ));
    }

    #[test]
    fn a_move_needs_exactly_one_place() {
        let place = |change: fn(&mut Destination)| {
            let mut destination = Destination::default();
            change(&mut destination);
            destination.place()
        };
        assert_eq!(
            place(|d| d.beside = Some(3)).unwrap(),
            Place::Beside(3, Direction::Right, None)
        );
        assert_eq!(place(|d| d.to_window = Some(3)).unwrap(), Place::NewTab);
        assert_eq!(
            place(|d| (d.to_window, d.stack) = (Some(3), Some(4))).unwrap(),
            Place::Stack(4)
        );
        for wrong in [
            place(|_| ()),
            place(|d| (d.beside, d.stack) = (Some(1), Some(2))),
            place(|d| (d.to_window, d.new_window) = (Some(1), true)),
            place(|d| (d.new_tab, d.side) = (true, Some(Direction::Up))),
            place(|d| (d.beside, d.size) = (Some(1), Some(Size::MoreCells(1)))),
        ] {
            assert_eq!(wrong.unwrap_err().code, Code::Usage);
        }
    }

    #[test]
    fn only_a_program_needs_more_than_the_layout_permission() {
        for spec in GROUP.commands() {
            assert_eq!(spec.level, Level::Layout, "{}", spec.name());
        }
    }
}
