//! `gladterm pane`
use super::{Reply, values::table};
use crate::PaneInfo;

record! {
    /// The panes of one window.
    pub struct PaneList {
        /// Number of the window
        pub window: u64,
        /// One entry per terminal pane: pane, session, instance, tab, title, active, watching, rows, cols
        pub panes: Vec<PaneInfo>,
    }
}

impl Reply for PaneList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |p: &PaneInfo| {
            [
                format!("{}{}", p.pane, if p.active { "*" } else { "" }),
                p.tab.to_string(),
                p.session.to_string(),
                format!("{}x{}", p.cols, p.rows),
                p.title.clone(),
            ]
        };
        table(
            ["PANE", "TAB", "SESSION", "SIZE", "TITLE"],
            self.panes.iter().map(row),
        )
    }
}

commands! {
    "pane" "Panes in the tabs of a window.";
    window {
        /// List the terminal panes of a window.
        ///
        /// An asterisk marks the active pane.
        List "list" Layout on Window -> PaneList, covers [] {}
    }
    service {}
    launcher {}
}
