//! Commands shared by desktop, keymaps and external clients. No GPUI dependency.
mod client;
pub mod commands;
mod conversation;
#[cfg(any(windows, test))]
pub mod crash_log;
pub mod files;
pub mod git;
pub mod json;
mod launcher;
#[cfg(unix)]
pub mod no_locks;
pub mod permission;
#[cfg_attr(target_os = "macos", path = "platform/macos.rs")]
#[cfg_attr(windows, path = "platform/windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "platform/linux.rs")]
mod platform;
pub mod readable;
#[cfg(unix)]
pub mod save;
#[cfg(feature = "search")]
pub mod search;
#[cfg(unix)]
#[path = "platform/unix.rs"]
mod unix;

/// Why the service cannot show a terminal now. Its session still exists.
pub const BUSY: &str =
    "This terminal is still busy with earlier output. Nothing was done. Try again.";

pub use client::{
    AgentPath, Client, Direction, MAX_REQUEST, PaneInfo, Request, WindowGuard, WindowInfo,
    acp_program, agent_command, app_id, bind_window, exchange, lost_reply, note_active,
    runtime_dir, runtime_dir_of, stream,
};
pub use conversation::{
    ANTIGRAVITY, Conversation, Note, REQUESTS, claude_home, plain_program, program_stem,
};
pub use launcher::{is_ours, session_program};
#[cfg(target_os = "macos")]
pub use platform::in_desktop_session;
pub use platform::{
    Listening, SocketFile, UnixListener, UnixStream, config_home, exec, executable, file,
    hand_over, is_private, peer_pid, private_dir, privileged, program_name, random, shells,
    spawn_service, without_console,
};
#[cfg(windows)]
pub use platform::{
    add_folders, batch, find_program, ignore_interrupts, keep_handles, program_command, program_in,
    refuse_elevated, thread_time, user_variables,
};

/// A window that starts its successor keeps plugins in folders off with this
/// variable. An installed older version ignores it, but refuses an unknown option.
pub const NO_PLUGINS: &str = "GLADTERM_RESTART_NO_PLUGINS";

/// Why GladTerm on Windows does not start. The desktop translates it.
pub const ELEVATED: &str = "GladTerm does not run as administrator. Open it from the Start menu. For commands that need administrator rights, use sudo in a tab.";

/// The exit code of `gladterm` then. The Start menu program and the installer
/// compare it.
pub const ELEVATED_CODE: u8 = 77;

/// A shell that the user can choose for a new terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub name: String,
    pub argv: Vec<String>,
}

use serde::{Deserialize, Serialize};
use std::fmt::Write;

/// An absolute path on this system for one of Unix.
#[cfg(test)]
fn native(path: &str) -> String {
    if cfg!(windows) {
        format!("C:{}", path.replace('/', "\\"))
    } else {
        path.into()
    }
}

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
            pub fn named(name:&str)->Option<Self> {match name {$($($id=>Some(Self::$variant),)+)+
                // The name until 1.0.0-alpha.0.dev.8, in saved keys and scripts.
                "session.inbox"=>Some(Self::Notifications),
                _=>None}}
        }
    }
}

catalog! {
    "Tabs" => {
        NewTab "tab.new" "New tab" "Start a shell in the last active terminal’s current folder." ["ctrl-shift-t"];
        Rename "tab.rename" "Rename tab" "Set a label for this tab and all its panes." ["ctrl-shift-r"];
        Next "tab.next" "Next tab" "Select the next tab, wrapping at the end." ["ctrl-tab","ctrl-pagedown"];
        Previous "tab.previous" "Previous tab" "Select the previous tab, wrapping at the start." ["ctrl-shift-tab","ctrl-pageup"];
        Last "tab.last" "Last active tab" "Return to the tab you were using before this one." [];
        MoveLeft "tab.move_left" "Move tab left" "Move this tab one position toward the start." ["ctrl-shift-pageup"];
        MoveRight "tab.move_right" "Move tab right" "Move this tab one position toward the end." ["ctrl-shift-pagedown"];
        TabColor "tab.color" "Tab color" "Mark this tab with a color." [];
        DuplicateTab "tab.duplicate" "Duplicate tab" "Open new terminals with the same folders and layout next to this tab." [];
        ReopenTab "tab.reopen" "Reopen last closed" "Bring back the tab, pane or view closed last in this window." ["ctrl-alt-shift-t"];
        CloseTab "tab.close" "Close tab" "Close this tab and its panes using your session preferences." [];
        CloseOthers "tab.close_others" "Close other tabs" "Close all other tabs using your session preferences." [];
        CloseRight "tab.close_right" "Close tabs to the right" "Close tabs to the right using your session preferences." [];
        ClosePane "pane.close" "Close pane" "Close the selected pane using your session preferences." ["ctrl-shift-w"];
        Detach "pane.detach" "Detach pane" "Close the selected view. Terminal sessions stay on the host." [];
    }
    "Panes" => {
        SplitRight "pane.split_right" "Split right" "Open a new shell to the right of this pane." [];
        SplitDown "pane.split_down" "Split below" "Open a new shell below this pane." [];
        SplitLeft "pane.split_left" "Split left" "Open a new shell to the left of this pane." [];
        SplitUp "pane.split_up" "Split above" "Open a new shell above this pane." [];
        PreviousPane "pane.previous" "Previous pane" "Cycle backwards through visible panes." [];
        Cycle "pane.next" "Focus next pane" "Cycle through visible panes." ["ctrl-shift-space"];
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
        Rotate "pane.rotate" "Rotate panes" "Move each pane and its tabs to the next position in the layout." [];
        Promote "pane.to_tab" "Move pane to new tab" "Move the selected view to its own tab without closing it." [];
    }
    "Sessions" => {
        Notifications "session.notifications" "Notifications" "Open or close the list of notifications." ["ctrl-shift-m"];
        Sessions "session.list" "Sessions" "Browse sessions by project, monitor agents and manage connections." ["ctrl-shift-o"];
        Hosts "host.connect" "Connect to host" "Choose an SSH destination or return to this machine." ["ctrl-shift-h"];
        Claude "chat.claude" "New Claude Code" "Launch the original Claude Code with its local event adapter." ["ctrl-shift-a"];
        OpenCode "chat.opencode" "New OpenCode" "Start OpenCode over ACP in a local tab." [];
        Codex "chat.codex" "New Codex" "Launch the original Codex with its local event adapter." ["ctrl-shift-d"];
        AcpChat "chat.acp" "New ACP conversation" "Start a separate conversation with the agent in this terminal. It opens in a new tab in the same folder." [];
        ConnectionLog "chat.log" "Connection log" "Show the read-only terminal of the connection in a Chat over ACP." [];
        PreviousUserMessage "chat.previous_user_message" "Previous user message" "Jump to your previous message in Chat." ["alt-shift-pageup"];
        NextUserMessage "chat.next_user_message" "Next user message" "Jump to your next message in Chat." ["alt-shift-pagedown"];
        Reconnect "session.reconnect" "Reconnect" "Reconnect a disconnected pane to the same host service." [];
    }
    "Workspace" => {
        Search "terminal.search_window" "Search tabs and terminal output" "Search this window by tab name, session number or terminal output." ["ctrl-alt-p"];
        FileSearch "file.search" "Search files" "Search file names and contents." ["ctrl-alt-f"];
        HistorySearch "history.search" "AI conversations" "Search saved prompts and replies." ["ctrl-alt-a"];
        Files "view.files" "Files" "Browse files in the local window project." ["ctrl-shift-b"];
        FilesIcons "files.icons" "Files as icons" "Show large icons and previews in Files." [];
        FilesList "files.list" "Files as a list" "Show the folders as a tree in Files." [];
        FilesDetails "files.details" "Files as a table" "Show columns for sizes, dates and more in Files." [];
        FilesHidden "files.hidden" "Toggle hidden files" "Show or hide files whose names start with a dot." [];
        FilesIgnored "files.ignored" "Toggle ignored files" "Show or hide files that Git ignores." [];
        HostFiles "view.host_files" "Files on the host" "Browse the project of this SSH terminal on its host and edit its text files." [];
        Editor "view.editor" "Editor" "Edit text or binary files." ["ctrl-shift-k"];
        Git "view.git" "Git" "Browse commits and review changes." ["ctrl-shift-g"];
        ChooseProject "project.choose" "Choose project…" "Choose a recent folder or the folder of a session for Files and Git." [];
        ToggleBookmark "bookmark.toggle" "Add or remove bookmark" "Bookmark the file in Editor or the folder in Files, whichever was used last. Run it again to remove the bookmark." [];
    }
    "Editor" => {
        Fold "editor.fold" "Fold" "Hide the block around the caret. Run it again for the block outside it." ["ctrl-{"];
        Unfold "editor.unfold" "Unfold" "Show the block that is folded at the caret." ["ctrl-}"];
        FoldAll "editor.fold_all" "Fold all" "Fold all headings and blocks in the document." [];
        UnfoldAll "editor.unfold_all" "Unfold all" "Show all hidden lines in the document." [];
        FoldLevel1 "editor.fold_level_1" "Fold to level 1" "In Markdown, show the headings up to this level. In code, fold blocks from this depth." [];
        FoldLevel2 "editor.fold_level_2" "Fold to level 2" "In Markdown, show the headings up to this level. In code, fold blocks from this depth." [];
        FoldLevel3 "editor.fold_level_3" "Fold to level 3" "In Markdown, show the headings up to this level. In code, fold blocks from this depth." [];
    }
    "Terminal" => {
        Find "terminal.find" "Search in terminal" "Search scrollback and jump to a matching line." ["ctrl-shift-f"];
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
        FontReset "font.reset" "Reset font size" "Use the configured terminal font size." ["ctrl-0"];
    }
    "Tools" => {
        Tools "tools.open" "Tools" "Open the Tools menu with screenshots and a color picker." ["ctrl-shift-j"];
        ScreenshotArea "screenshot.area" "Screenshot an area" "Select any part of your screens in the system dialog." ["ctrl-shift-s"];
        ScreenshotAll "screenshot.all" "Screenshot the whole view" "Save everything in the current view as one tall picture, including scrollback." [];
        ScreenshotScroll "screenshot.scroll" "Scroll select" "Scroll and join the pictures into one. Run it again to stop. Experimental." [];
        PickColor "tools.color" "Pick a color" "Copy the color of any point on your screens as #rrggbb." [];
    }
    "Window" => {
        NewWindow "window.new" "New window" "Start a shell in the last active terminal’s current folder." ["ctrl-shift-n"];
        Minimize "window.minimize" "Minimize window" "Minimize this window and keep its sessions attached." [];
        Maximize "window.maximize" "Toggle maximization" "Maximize this window or restore its previous size." [];
        Fullscreen "window.fullscreen" "Toggle fullscreen" "Enter fullscreen or restore the previous window size." [];
        Settings "settings.open" "Settings" "Edit fonts, colors, theme and scrolling." ["ctrl-,"];
        Plugins "plugins.open" "Plugins" "Review and update plugins, turn them on or off, or open a Chat adapter." ["ctrl-shift-x"];
        Palette "commands.open" "Command palette" "Search actions by name, identifier or shortcut." ["ctrl-shift-p"];
        Keys "keys.open" "Keyboard shortcuts" "Record a key, remove a binding or restore the default." ["ctrl-alt-k"];
        Help "help.open" "Help and shortcuts" "Browse contextual controls and learn about each command." ["ctrl-alt-h"];
        TabMenu "launcher.tab" "New tab menu" "Choose what to open and where." ["ctrl-alt-shift-n"];
        PaneMenu "launcher.pane" "New pane menu" "Choose what to open and where." ["ctrl-alt-shift-p"];
        Permission "permission.focus" "Go to permission question" "Answer an agent with the keyboard. Deny is selected first." ["ctrl-alt-g"];
        Buttons "buttons.focus" "Go to the buttons" "Move the keyboard to the buttons at the top, and again to those of the pane. The arrow keys and Tab move, Enter presses and Esc returns." ["ctrl-alt-j"];
        PluginsOff "plugins.off" "Turn off all plugins" "Stop every plugin in a folder. Settings keeps them installed." [];
        CheckUpdates "updates.check" "Check for updates" "Ask GitHub for the latest release." [];
    }
}

impl Action {
    /// The Editor owns these keys only while its text has the focus.
    pub fn is_editor(self) -> bool {
        self.spec().group == "Editor"
    }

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

/// Whether the host of a `file://` address means this computer.
pub fn is_this_computer(host: &str) -> bool {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || NAME.get_or_init(host_name).eq_ignore_ascii_case(host)
}

#[cfg(unix)]
fn host_name() -> String {
    let mut name = [0u8; 256];
    // SAFETY: the last byte stays NUL if a longer name is cut.
    unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) };
    std::ffi::CStr::from_bytes_until_nul(&name)
        .ok()
        .and_then(|name| name.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}

#[cfg(windows)]
fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

/// Whether an update goes to another folder, so that the programs in this one
/// never change.
pub fn is_fixed_installation(bin: &std::path::Path) -> bool {
    bin.starts_with("/nix/store") || in_snap(bin) || in_appimage_cache(bin)
}

/// Each revision of the snap has its own folder in one of these.
pub fn in_snap(bin: &std::path::Path) -> bool {
    bin.starts_with("/snap/gladterm") || bin.starts_with("/var/lib/snapd/snap/gladterm")
}

/// An AppImage runs from a copy in this cache.
pub fn in_appimage_cache(bin: &std::path::Path) -> bool {
    bin.parent()
        .is_some_and(|dir| dir.ends_with("gladterm/appimage"))
}

/// The settings in this folder. Nothing else than a file may be read, because a
/// pipe can wait forever.
fn settings(config: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let path = config.join("settings.json");
    if !std::fs::metadata(&path)?.is_file() {
        return Err(std::io::Error::other("Expected a regular file."));
    }
    std::fs::read(path)
}

/// One setting of the desktop in this folder, if the file can be read.
fn setting(config: &std::path::Path, key: &str) -> Option<serde_json::Value> {
    let bytes = settings(config).ok()?;
    let mut settings: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(settings.get_mut(key)?.take())
}

/// Whether shells mark prompts and commands, on unless somebody turned it off.
pub fn shell_marks(config: &std::path::Path) -> bool {
    setting(config, "shell_marks").is_none_or(|on| on != false)
}

/// The engine for new sessions. Without one the service chooses.
pub fn terminal_engine(config: &std::path::Path) -> Option<String> {
    match setting(config, "terminal_engine")? {
        serde_json::Value::String(name) => Some(name),
        _ => None,
    }
}

pub fn markdown() -> String {
    let mut out = String::from(
        "# Desktop actions\n\nGenerated by `gladterm actions --markdown`. Bind these actions in Keyboard shortcuts. The local control API excludes clipboard operations, selecting an area, picking a color, choosing a tab color, answering agents, going to the buttons, clearing scrollback and closing tabs.\n\nThe keys are those of Linux. [GladTerm on macOS](macos.md#keyboard) lists the keys that differ there. The others use Command instead of Ctrl.\n",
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
    fn some_installations_never_change() {
        for (bin, fixed) in [
            ("/nix/store/abc-gladterm-1.0.0/libexec/gladterm", true),
            ("/snap/gladterm/12/usr/libexec/gladterm", true),
            ("/var/lib/snapd/snap/gladterm/12/usr/libexec/gladterm", true),
            ("/home/me/.cache/gladterm/appimage/1f2e", true),
            ("/usr/libexec/gladterm", false),
            ("/home/me/.local/lib/gladterm", false),
        ] {
            assert_eq!(is_fixed_installation(bin.as_ref()), fixed, "{bin}");
        }
    }
    #[test]
    fn only_the_setting_turns_shell_marks_off() {
        let config = tempfile::tempdir().unwrap();
        assert!(shell_marks(config.path()));
        for (text, on) in [
            ("{", true),
            ("{}", true),
            (r#"{"shell_marks":true}"#, true),
            (r#"{"shell_marks":false}"#, false),
        ] {
            std::fs::write(config.path().join("settings.json"), text).unwrap();
            assert_eq!(shell_marks(config.path()), on, "{text}");
        }
    }
    #[test]
    fn only_a_readable_name_chooses_the_engine() {
        let config = tempfile::tempdir().unwrap();
        assert_eq!(terminal_engine(config.path()), None);
        for (text, name) in [
            ("{", None),
            ("[]", None),
            ("{}", None),
            (r#"{"terminal_engine":1}"#, None),
            (r#"{"terminal_engine":"alacritty"}"#, Some("alacritty")),
        ] {
            std::fs::write(config.path().join("settings.json"), text).unwrap();
            assert_eq!(terminal_engine(config.path()).as_deref(), name, "{text}");
        }
    }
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
