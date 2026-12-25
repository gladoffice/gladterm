//! `gladterm screenshot`
use super::{FilePath, Reply};

choices! {
    pub enum Which {
        Main "main",
        Search "search",
        Settings "settings",
        Notifications "notifications",
    }
}

record! {
    pub struct Picture {
        /// Path of the PNG file
        pub path: String,
        /// Width in pixels
        pub width: u32,
        /// Height in pixels
        pub height: u32,
        /// Pixels per unit of the layout, null for a picture from the desktop. A tall picture can
        /// have fewer than the window
        pub scale: Option<f32>,
        /// Whether it is also in the clipboard
        pub copied: bool,
    }
}

record! {
    pub struct Color {
        /// The color, such as #3366cc
        pub color: String,
        /// Whether it is also in the clipboard
        pub copied: bool,
    }
}

impl Reply for Picture {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.path.clone()
    }
}

impl Reply for Color {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.color.clone()
    }
}

commands! {
    "screenshot" "Pictures and colors of the window.";
    window {
        /// Save a picture of a pane.
        ///
        /// A terminal can be in the background. Files, Editor, Git and Chat must be visible
        /// unless you use --all. For the text of a terminal use gladterm terminal read.
        Pane "pane" Read on Pane -> Picture, covers ["screenshot.all"] {
            /// PNG file or folder. Default: a new file in the folder of Settings. An agent needs
            /// the permission input to choose it.
            file: Option<FilePath> = "FILE",
            /// The whole history of a terminal, or the whole file or diff.
            all: bool = "--all",
            /// Replace FILE.
            replace: bool = "--replace",
            /// Also copy the picture to the clipboard.
            copy: bool = "--copy",
        }

        /// Save a picture of the visible tab with all its panes.
        ///
        /// Needs the permission read for terminals other than the caller's. --focus first
        /// selects a tab in the background.
        Tab "tab" Layout on Tab focus -> Picture, covers [] {
            /// PNG file or folder. Default: a new file in the folder of Settings. An agent needs
            /// the permission input to choose it.
            file: Option<FilePath> = "FILE",
            /// Replace FILE.
            replace: bool = "--replace",
            /// Also copy the picture to the clipboard.
            copy: bool = "--copy",
        }

        /// Save a picture of a GladTerm window.
        ///
        /// Other windows on top of it do not matter, but it must not be minimized.
        Window "window" Read on Window -> Picture, covers [] {
            /// PNG file or folder. Default: a new file in the folder of Settings. An agent needs
            /// the permission input to choose it.
            file: Option<FilePath> = "FILE",
            /// The window with the tabs, or its search, Settings or Notifications window. Default: main.
            of: Option<Which> = "--of NAME",
            /// Replace FILE.
            replace: bool = "--replace",
            /// Also copy the picture to the clipboard.
            copy: bool = "--copy",
        }

        /// Open the screenshot dialog of the desktop and save what the user selects.
        ///
        /// The only way to a picture of the screen or of other applications. Waits for the
        /// user.
        Screen "screen" Read on Nothing -> Picture, covers ["screenshot.area"] {
            /// PNG file or folder. Default: a new file in the folder of Settings. An agent needs
            /// the permission input to choose it.
            file: Option<FilePath> = "FILE",
            /// Replace FILE.
            replace: bool = "--replace",
            /// Also copy the picture to the clipboard.
            copy: bool = "--copy",
        }

        /// Join a scrolling part of the screen into one tall picture.
        ///
        /// Opens the dialog of the desktop. The user chooses the area, scrolls and presses
        /// Stop. Saves in the folder of Settings and waits until the picture is saved.
        Scroll "scroll" Read on Nothing -> Picture, covers ["screenshot.scroll"] {
            /// Stop a running one and save it.
            stop: bool = "--stop",
            /// Also copy the picture to the clipboard.
            copy: bool = "--copy",
        }

        /// Print the color at a point of a GladTerm window.
        ///
        /// X and Y count the pixels of screenshot window from its top left corner.
        Color "color" Read on Window -> Color, covers [] {
            /// Pixels from the left, from 0.
            x: u32 = "X",
            /// Pixels from the top, from 0.
            y: u32 = "Y",
            /// The window with the tabs, or its search, Settings or Notifications window. Default: main.
            of: Option<Which> = "--of NAME",
        }

        /// Let the user pick a color anywhere on the screen.
        ///
        /// Opens the color picker of the desktop and waits for the user.
        Pick "pick" Read on Nothing -> Color, covers ["tools.color"] {
            /// Also copy the color to the clipboard.
            copy: bool = "--copy",
        }
    }
    service {}
    launcher {}
}
