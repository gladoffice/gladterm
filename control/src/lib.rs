//! Commands shared by desktop, keymaps and external clients. No GPUI dependency.
mod client;
pub use client::{
    Client, Direction, MAX_REQUEST, PaneInfo, Request, WindowGuard, WindowInfo, app_id,
    bind_window, executable, private_dir, runtime_dir,
};

use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Spec {
    pub action: Action,
    pub group: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub keys: &'static [&'static str],
}

// The declaration generates the typed identifiers, their wire names and help.
// Values that identify a specific window or session do not belong in keymaps.
macro_rules! catalog {
    ($($group:literal => { $($variant:ident $id:literal $title:literal $help:literal [$($key:literal),*];)+ })+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub enum Action {
            $($(#[serde(rename=$id)] $variant,)+)+
        }
        impl Action {
            pub const ALL: &'static [Spec] = &[$($(Spec {
                action:Self::$variant,group:$group,title:$title,detail:$help,keys:&[$($key),*],
            },)+)+];
            pub fn spec(self) -> &'static Spec { &Self::ALL[self as usize] }
            pub const fn id(self) -> &'static str { match self { $($(Self::$variant=>$id,)+)+ } }
            pub fn named(name:&str)->Option<Self> {match name {$($($id=>Some(Self::$variant),)+)+ _=>None}}
        }
    }
}

catalog! {
    "Tabs" => {
        NewTab "tab.new" "New tab" "Start a shell in the launch directory of this session." ["ctrl-shift-t"];
        Search "tab.search" "Search tabs" "Filter open tabs by name or session number." ["ctrl-shift-g"];
        Rename "tab.rename" "Rename tab" "Set a label for this tab and all its panes." ["ctrl-shift-r"];
        Next "tab.next" "Next tab" "Select the next tab, wrapping at the end." ["ctrl-tab","ctrl-pagedown"];
        Previous "tab.previous" "Previous tab" "Select the previous tab, wrapping at the start." ["ctrl-shift-tab","ctrl-pageup"];
        Last "tab.last" "Last active tab" "Return to the tab you were using before this one." [];
        MoveLeft "tab.move_left" "Move tab left" "Move this tab one position toward the start." [];
        MoveRight "tab.move_right" "Move tab right" "Move this tab one position toward the end." [];
        CloseTab "tab.close" "Close tab" "Detach this tab and its panes. Sessions stay on the host." [];
        CloseOthers "tab.close_others" "Close other tabs" "Keep this tab and detach all other tabs." [];
        CloseRight "tab.close_right" "Close tabs to the right" "Detach all tabs after the current tab." [];
        Detach "pane.detach" "Detach pane" "Remove this pane while keeping its session on the host." ["ctrl-shift-w"];
    }
    "Panes" => {
        SplitRight "pane.split_right" "Split right" "Open a new shell to the right of this pane." ["ctrl-shift-right"];
        SplitDown "pane.split_down" "Split below" "Open a new shell below this pane." ["ctrl-shift-down"];
        SplitLeft "pane.split_left" "Split left" "Open a new shell to the left of this pane." [];
        SplitUp "pane.split_up" "Split above" "Open a new shell above this pane." [];
        PreviousPane "pane.previous" "Previous pane" "Cycle backwards through visible panes, including a docked Yazi." [];
        Cycle "pane.next" "Next pane" "Cycle through visible panes, including a docked Yazi." ["ctrl-shift-space"];
        Zoom "pane.zoom" "Toggle pane zoom" "Expand a split pane or restore the original proportions." ["ctrl-shift-z"];
        Left "pane.left" "Focus pane left" "Move to the closest pane on the left." ["ctrl-alt-left"];
        Right "pane.right" "Focus pane right" "Move to the closest pane on the right." ["ctrl-alt-right"];
        Up "pane.up" "Focus pane above" "Move to the closest pane above." ["ctrl-alt-up"];
        Down "pane.down" "Focus pane below" "Move to the closest pane below." ["ctrl-alt-down"];
        Wider "pane.widen" "Widen pane" "Grow this pane at the closest vertical divider." [];
        Narrower "pane.narrow" "Narrow pane" "Shrink this pane at the closest vertical divider." [];
        Taller "pane.taller" "Increase pane height" "Grow this pane at the closest horizontal divider." [];
        Shorter "pane.shorter" "Reduce pane height" "Shrink this pane at the closest horizontal divider." [];
        Balance "pane.balance" "Balance splits" "Restore a half and half ratio at every divider in this tab." [];
        Rotate "pane.rotate" "Rotate panes" "Move each terminal to the next position in this split layout." [];
        Promote "pane.to_tab" "Move pane to new tab" "Keep the process, selection and local draft in their own tab." [];
    }
    "Sessions" => {
        Board "session.overview" "Workspaces" "Browse this host, monitor agents and check your inbox." ["ctrl-shift-m"];
        Sessions "session.list" "Sessions" "Attach, watch or return to an existing session." ["ctrl-shift-o"];
        Hosts "host.connect" "Connect to host" "Choose an SSH destination or return to this machine." ["ctrl-shift-h"];
        Claude "chat.claude" "New Claude Code" "Launch the original Claude Code with its local event adapter." ["ctrl-shift-a"];
        OpenCode "chat.opencode" "New OpenCode" "Start OpenCode over ACP in a local tab." [];
        Codex "chat.codex" "New Codex" "Launch the original Codex with its local event adapter." ["ctrl-shift-d"];
        Reconnect "session.reconnect" "Reconnect" "Reconnect a disconnected pane to the same host service." [];
    }
    "Workspace" => {
        Layout "layout.menu" "Layout" "Choose a split, dock or installed view." ["ctrl-shift-l"];
        DockLeft "dock.left" "Toggle left dock" "Show or hide the left dock. Opens Files on first use." ["ctrl-shift-b"];
        DockRight "dock.right" "Toggle right dock" "Show or hide the right dock. Opens Text on first use." ["ctrl-shift-k"];
        DockBottom "dock.bottom" "Toggle bottom dock" "Show or hide the bottom dock. Opens Diff on first use." ["ctrl-shift-j"];
        Files "view.files" "Explorer" "Browse files in the local window project." [];
        Text "view.text" "Text preview" "Read the selected file with syntax highlighting." [];
        Hex "view.hex" "Hex preview" "Inspect bytes of the selected file." [];
        History "view.history" "Git history" "List commits for the local project or selected file." [];
        Diff "view.diff" "Git diff" "Review a local change or the selected commit." [];
        Yazi "view.yazi" "Open Yazi" "Run the installed Yazi file manager in a docked PTY." [];
    }
    "Terminal" => {
        Find "terminal.find" "Search in terminal" "Search scrollback and jump to a matching line." ["ctrl-shift-f"];
        QuickSelect "terminal.quick_select" "Quick Select" "Find and copy URLs, paths and commit IDs from terminal history." [];
        ClearScrollback "terminal.clear_scrollback" "Clear scrollback" "Delete this session’s earlier rows for everyone. Keep the live screen." [];
        Copy "terminal.copy" "Copy selection" "Copy selected terminal text to the clipboard." ["ctrl-shift-c","ctrl-insert"];
        Paste "terminal.paste" "Paste clipboard" "Paste using the normal terminal checks. No extra Enter." ["ctrl-shift-v"];
        Primary "terminal.primary" "Paste primary selection" "Paste the Linux primary selection using normal checks." ["shift-insert"];
        LineUp "scroll.line_up" "Scroll one line up" "Move up one row in normal history." [];
        LineDown "scroll.line_down" "Scroll one line down" "Move down one row in normal history." [];
        PageUp "scroll.up" "Scroll page up" "Move up one screen in normal history." ["shift-pageup"];
        PageDown "scroll.down" "Scroll page down" "Move down one screen in normal history." ["shift-pagedown"];
        Start "scroll.start" "Scroll to top" "Jump to the oldest retained row." ["shift-home"];
        End "scroll.end" "Scroll to bottom" "Return to the live terminal." ["shift-end"];
        FontUp "font.increase" "Increase font size" "Enlarge the active terminal grid." ["ctrl-=","ctrl-shift-+"];
        FontDown "font.decrease" "Decrease font size" "Reduce the active terminal grid." ["ctrl--"];
        FontReset "font.reset" "Reset font size" "Use the configured terminal size." ["ctrl-0"];
    }
    "Window" => {
        Minimize "window.minimize" "Minimize window" "Minimize this window and keep its sessions attached." [];
        Maximize "window.maximize" "Toggle maximization" "Maximize this window or restore its previous size." [];
        Fullscreen "window.fullscreen" "Toggle fullscreen" "Enter fullscreen or restore the previous window size." [];
        Settings "settings.open" "Settings" "Edit fonts, colors, theme and scrolling." ["ctrl-,"];
        Plugins "plugins.open" "Plugins" "Choose, install or disable a Reader and rules." ["ctrl-shift-p"];
        Palette "commands.open" "Command palette" "Search actions by name, identifier or shortcut." ["ctrl-shift-x"];
        Keys "keys.open" "Keyboard shortcuts" "Record a key, remove a binding or restore the default." ["ctrl-alt-k"];
        Help "help.open" "Help and shortcuts" "Browse contextual controls and learn about each command." ["ctrl-alt-h"];
    }
}

impl Action {
    pub fn is_grid(self) -> bool {
        use Action::*;
        matches!(
            self,
            Copy | Paste
                | ClearScrollback
                | Primary
                | LineUp
                | LineDown
                | PageUp
                | PageDown
                | Start
                | End
                | FontUp
                | FontDown
                | FontReset
        )
    }
}

pub fn markdown() -> String {
    let mut out = String::from(
        "# Desktop actions\n\nGenerated by `gladterm actions --markdown`. Bind these actions in Keyboard shortcuts. The local control API excludes clipboard operations, clearing scrollback and closing tabs.\n",
    );
    let mut group = "";
    for row in Action::ALL {
        if row.group != group {
            group = row.group;
            writeln!(
                out,
                "\n## {group}\n\n| Action | Default keys | Description |\n|---|---|---|"
            )
            .unwrap();
        }
        writeln!(
            out,
            "| `{}` | {} | **{}** {} |",
            row.action.id(),
            row.keys.join(", "),
            row.title,
            row.detail
        )
        .unwrap();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_identifiers_roundtrip() {
        for row in Action::ALL {
            let id = row.action.id();
            assert_eq!(Action::named(id), Some(row.action));
            assert_eq!(row.action.spec().title, row.title);
            assert_eq!(serde_json::to_value(row.action).unwrap(), id);
        }
    }
}
