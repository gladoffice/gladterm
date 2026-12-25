//! `gladterm terminal`
use super::{NO_MATCHES, Nothing, Reply, values::table};
use std::fmt::Write;

record! {
    /// One session of the service.
    pub struct TerminalInfo {
        /// Number of the session
        pub session: u64,
        /// Program in the foreground
        pub program: Option<String>,
        /// Recognized agent
        pub agent: Option<String>,
        /// Status, as in `gladterm wait`
        pub state: String,
        /// Whether a window or another client controls the terminal
        pub controlled: bool,
        /// Folder in which the session started
        pub directory: Option<String>,
        /// Name from terminal rename
        pub name: Option<String>,
        /// Title that the program set
        pub title: Option<String>,
    }
}

record! {
    pub struct TerminalList {
        /// Identity of the service. Session numbers belong to it
        pub instance: String,
        /// One entry per session: session, program, agent, state, controlled, directory, name, title
        pub terminals: Vec<TerminalInfo>,
    }
}

impl Reply for TerminalList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |t: &TerminalInfo| {
            [
                t.session.to_string(),
                t.agent.clone().or_else(|| t.program.clone()).unwrap_or_default(),
                t.state.clone(),
                if t.controlled { "yes" } else { "no" }.into(),
                t.directory.clone().unwrap_or_default(),
            ]
        };
        table(
            ["SESSION", "PROGRAM", "STATE", "CONTROLLED", "DIRECTORY"],
            self.terminals.iter().map(row),
        )
    }
}

record! {
    /// Everything about one terminal except its text.
    pub struct TerminalDetails {
        /// Number of the session
        pub session: u64,
        /// Identity of the service
        pub instance: String,
        /// Process with which the session started
        pub pid: u32,
        /// Program in the foreground
        pub program: Option<String>,
        /// Recognized agent
        pub agent: Option<String>,
        /// Status, as in `gladterm wait`
        pub state: String,
        /// Name from terminal rename
        pub name: Option<String>,
        /// Title that the program set
        pub title: Option<String>,
        /// Workspace
        pub workspace: Option<String>,
        /// Whether a window or another client controls the terminal
        pub controlled: bool,
        /// Folder in which the session started
        pub directory: Option<String>,
        /// Folder of the shell now
        pub current_directory: Option<String>,
        /// Engine that interprets the output, `libghostty` or `alacritty`
        pub engine: String,
        /// Columns
        pub cols: u16,
        /// Rows of the screen
        pub rows: u16,
        /// Row number of the cursor
        pub cursor_row: Option<u64>,
        /// Column of the cursor, from 1
        pub cursor_col: Option<usize>,
        /// Oldest row in the history
        pub first_row: Option<u64>,
        /// First row of the screen
        pub screen_row: Option<u64>,
        /// Last row with text
        pub last_row: Option<u64>,
        /// Rows that the view is scrolled up
        pub scrolled: usize,
        /// Whether a full-screen program uses the alternate screen
        pub alternate: bool,
        /// `prompt` or `running` if the shell marks its commands (OSC 133)
        pub shell: Option<String>,
        /// Exit code of the last command, if the shell reported it
        pub last_exit_code: Option<i32>,
        /// How the session ended
        pub ended: Option<String>,
    }
}

impl Reply for TerminalDetails {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let fields = serde_json::to_value(self).unwrap_or_default();
        let mut out = String::new();
        // In the order of the definition.
        for (name, _) in Self::FIELDS {
            let text = match &fields[*name] {
                serde_json::Value::Null => continue,
                serde_json::Value::String(text) => text.escape_debug().to_string(),
                other => other.to_string(),
            };
            writeln!(out, "{name:<18} {text}").unwrap();
        }
        out.truncate(out.trim_end().len());
        out
    }
}

record! {
    /// Text of a terminal. Rows have numbers that stay with their text.
    pub struct Output {
        /// Number of the session
        pub session: u64,
        /// The lines, without trailing spaces
        pub text: String,
        /// Row number of the first line
        pub first: Option<u64>,
        /// Row number of the last line
        pub last: Option<u64>,
        /// Pass it to --after to continue without missing anything
        pub position: u64,
        /// Lines before `first` were left out because of a limit
        pub earlier: bool,
        /// Lines after `last` were left out because of a limit
        pub more: bool,
        /// Requested rows are no longer in the history
        pub gap: bool,
    }
}

impl Output {
    /// Tell a person what is missing. Programs read the fields.
    fn notices(&self) -> String {
        let mut out = String::new();
        if self.gap {
            out.push_str("\n[Some earlier output is no longer in the history.]");
        }
        if let (true, Some(first)) = (self.earlier, self.first) {
            write!(out, "\n[Earlier lines exist. Read them with --to {}.]", first - 1).unwrap();
        }
        if self.more {
            write!(out, "\n[More lines exist. Continue with --after {}.]", self.position).unwrap();
        }
        out
    }
}

impl Reply for Output {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        format!("{}{}", self.text, self.notices())
    }
}

record! {
    /// Input went to the terminal.
    pub struct Sent {
        /// Number of the session
        pub session: u64,
        /// Row of the cursor before the input. Pass it to --after of read or wait
        pub position: u64,
    }
}

impl Reply for Sent {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        String::new()
    }
}

record! {
    /// A command that ended.
    pub struct Finished {
        /// Number of the session
        pub session: u64,
        /// Exit code, null if nobody reported it
        pub exit_code: Option<i32>,
        /// Who reported the end: `shell` marks, the `session` itself, or only the `process` list
        pub source: String,
        /// Output: session, text, first, last, position, earlier, more, gap
        pub output: Output,
    }
}

impl Reply for Finished {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let code = match self.exit_code {
            Some(code) => format!("[Exit code {code}]"),
            None => "[Exit code unknown. The shell does not report it.]".to_owned(),
        };
        let output = self.output.text();
        if output.is_empty() {
            code
        } else {
            format!("{output}\n{code}")
        }
    }
}

record! {
    /// A session that this command started.
    pub struct Started {
        /// Number of the session
        pub session: u64,
        /// Identity of the service
        pub instance: String,
        /// Process of the program
        pub pid: u32,
        /// With --wait: session, exit_code, source, output
        pub finished: Option<Finished>,
    }
}

impl Reply for Started {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        match &self.finished {
            Some(finished) => finished.text(),
            None => self.session.to_string(),
        }
    }
}

record! {
    /// What ended the wait.
    pub struct Waited {
        /// Number of the session
        pub session: u64,
        /// `text`, `silence`, `command` or `end`
        pub reason: String,
        /// The line with the text
        pub line: Option<String>,
        /// Row number of that line
        pub row: Option<u64>,
        /// Exit code of the command or the session, null if unknown
        pub exit_code: Option<i32>,
        /// Pass it to --after to continue without missing anything
        pub position: u64,
        /// Output between --after and the first searched row is no longer in the history
        pub gap: bool,
    }
}

impl Reply for Waited {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        match (&self.line, self.exit_code) {
            (Some(line), _) => line.clone(),
            (None, Some(code)) => format!("{} (exit code {code})", self.reason),
            (None, None) if self.reason == "silence" => self.reason.clone(),
            (None, None) => format!("{} (exit code unknown)", self.reason),
        }
    }
}

record! {
    /// One line with the text.
    pub struct Match {
        /// Row number
        pub row: u64,
        /// The whole line
        pub line: String,
    }
}

record! {
    pub struct Matches {
        /// Number of the session
        pub session: u64,
        /// One entry per line: row, line
        pub matches: Vec<Match>,
        /// More matches exist after `position`
        pub more: bool,
        /// Pass it to --after to continue
        pub position: u64,
    }
}

impl Reply for Matches {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut lines: Vec<_> = self
            .matches
            .iter()
            .map(|m| format!("{}: {}", m.row, m.line))
            .collect();
        if self.more {
            lines.push(format!(
                "[More matches exist. Continue with --after {}.]",
                self.position
            ));
        } else if lines.is_empty() {
            lines.push(NO_MATCHES.into());
        }
        lines.join("\n")
    }
}

record! {
    pub struct Selected {
        /// Number of the session
        pub session: u64,
        /// The selected text, null without a selection
        pub text: Option<String>,
    }
}

impl Reply for Selected {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.text.clone().unwrap_or_default()
    }
}

record! {
    pub struct FontSize {
        /// Font size of the terminal in pixels
        pub size: f32,
    }
}

impl Reply for FontSize {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.size.to_string()
    }
}

choices! {
    pub enum ScrollTo {
        Up "up",
        Down "down",
        Start "start",
        End "end",
    }
}

choices! {
    pub enum FontChange {
        Increase "increase",
        Decrease "decrease",
        Reset "reset",
    }
}

choices! {
    pub enum Signal {
        Interrupt "interrupt",
        Quit "quit",
        Terminate "terminate",
        Kill "kill",
        Hangup "hangup",
        Stop "stop",
        Continue "continue",
    }
}

commands! {
    "terminal" "Terminal sessions, with or without a window.";
    window {
        /// Print the text selected with the mouse.
        Selection "selection" Read on Terminal -> Selected, covers [] {}
        /// Copy the selected text to the clipboard.
        Copy "copy" Input on Terminal -> Nothing, covers ["terminal.copy", "menu.terminal.Copy"] {}
        /// Change the font size of one terminal.
        ///
        /// Settings has the size of new terminals.
        Font "font" Layout on Terminal -> FontSize,
            covers ["font.increase", "font.decrease", "font.reset"] {
            /// Change by one pixel or return to the size in Settings.
            change: FontChange = "CHANGE",
        }
    }
    service {
        /// List the sessions of the service.
        ///
        /// Includes sessions that no window shows.
        List "list" Layout on Nothing -> TerminalList, covers ["session.list"] {}
        /// Show size, cursor, folder, program, title and status.
        Get "get" Layout on Terminal -> TerminalDetails, covers [] {}
        /// Print text from a terminal. Without options: the screen.
        ///
        /// Wrapped lines are joined. Row numbers stay with their text, also when it scrolls.
        /// After a change of the width only positions from recent answers stay valid.
        Read "read" Read on Terminal -> Output, covers [] {
            /// Start with the oldest line in the history.
            history: bool = "--history",
            /// The last command that the shell marked, and only its output.
            command: bool = "--command",
            /// Lines after this position from an earlier answer.
            after: Option<u64> = "--after N",
            /// First row.
            from: Option<u64> = "--from N",
            /// Last row.
            to: Option<u64> = "--to N",
            /// Only the last N lines, by default of the whole history.
            lines: Option<usize> = "--lines N",
            /// Keep wrapped rows apart.
            wrapped: bool = "--wrapped",
            /// Keep colors and styles as escape sequences.
            ansi: bool = "--ansi",
            /// Lines in one answer, by default 1000.
            limit: Option<usize> = "--limit N",
        }
        /// Search the history and the screen of one terminal.
        Find "find" Read on Terminal -> Matches, covers ["terminal.find"] {
            /// Text to find.
            text: String = "TEXT",
            /// TEXT is a regular expression.
            regex: bool = "--regex",
            /// Ignore upper and lower case.
            ignore_case: bool = "--ignore-case",
            /// Only lines after this position.
            after: Option<u64> = "--after N",
            /// Matching lines in one answer, by default 100.
            limit: Option<usize> = "--limit N",
        }
        /// Send text as a paste, without Enter.
        ///
        /// Several lines need a program with bracketed paste, as in the window.
        /// Refused while an agent in the terminal waits for approval.
        Send "send" Input on Terminal -> Sent, covers [] {
            /// Text. Use $'one\ntwo' in Bash for several lines.
            text: String = "TEXT",
            /// Press Enter after the text.
            enter: bool = "--enter",
            /// Only if this program is in the foreground.
            program: Option<String> = "--program NAME",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Press keys, such as enter, ctrl-c, shift-tab, alt-left or f5.
        ///
        /// They reach the program in the encoding it asked for.
        Key "key" Input on Terminal -> Sent, covers [] {
            /// Keys in this order. Modifiers are ctrl, alt, shift and super.
            keys: Vec<String> = "KEY ...",
            /// Press all of them N times.
            repeat: Option<u16> = "--repeat N",
            /// Only if this program is in the foreground.
            program: Option<String> = "--program NAME",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Run a command at the prompt of a shell and wait for its end.
        ///
        /// The exit code needs a shell that marks its commands (OSC 133). Otherwise it is
        /// unknown. terminal new --wait always knows it.
        Run "run" Input on Terminal -> Finished, covers [] {
            /// Command line, as typed.
            command: String = "COMMAND",
            /// Stop waiting after this many seconds. The command continues.
            timeout: Option<f64> = "--timeout SECONDS",
            /// Last lines of the output in the answer, by default 1000.
            lines: Option<usize> = "--lines N",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Start a session without a window.
        ///
        /// Without a command it starts your shell.
        New "new" Layout on Nothing -> Started, covers [] {
            /// Folder, by default the caller's.
            cwd: Option<super::FilePath> = "--cwd DIR",
            /// Workspace.
            workspace: Option<String> = "--workspace NAME",
            /// Name of the session.
            name: Option<String> = "--name NAME",
            /// Columns, by default 80.
            cols: Option<u16> = "--cols N",
            /// Rows, by default 24.
            rows: Option<u16> = "--rows N",
            /// Wait for the end of the program and print its output and exit code.
            wait: bool = "--wait",
            /// Stop waiting after this many seconds. The program continues.
            timeout: Option<f64> = "--timeout SECONDS",
            /// With --wait: last lines of the output in the answer, by default 1000.
            lines: Option<usize> = "--lines N",
            /// With --wait: remove the session after the program ended. It stays if you stop
            /// waiting before that, also through --timeout. Then use terminal close.
            close: bool = "--close",
            /// Program and arguments.
            argv: Vec<String> = "-- COMMAND ...",
        }
        /// Wait for text, silence, or the end of a command or the session.
        ///
        /// The first condition that is met ends the wait. Pass the position of send, read or run
        /// to --after, so that nothing in between is missed. Without it the screen counts too.
        Wait "wait" Read on Terminal -> Waited, covers [] {
            /// A line with this text.
            text: Option<String> = "--text TEXT",
            /// A line that matches this regular expression.
            regex: Option<String> = "--regex PATTERN",
            /// No output for this many seconds.
            silence: Option<f64> = "--silence SECONDS",
            /// The end of the running command.
            command: bool = "--command",
            /// The end of the session.
            end: bool = "--end",
            /// Only output after this position.
            after: Option<u64> = "--after N",
            /// Give up after this many seconds.
            timeout: Option<f64> = "--timeout SECONDS",
        }
        /// Delete the history. The screen stays.
        Clear "clear" Manage on Terminal -> Nothing, covers ["terminal.clear_scrollback"] {
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Reset screen, history, colors and modes after a program left them broken.
        ///
        /// The program does not notice it. Press ctrl-l to redraw a prompt.
        Reset "reset" Manage on Terminal -> Nothing, covers [] {
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Move the view through the history.
        Scroll "scroll" Layout on Terminal -> Nothing, covers [
            "scroll.line_up", "scroll.line_down", "scroll.up", "scroll.down",
            "scroll.start", "scroll.end",
        ] {
            /// Direction or end of the history.
            to: Option<ScrollTo> = "PLACE",
            /// Rows for up and down, by default one screen.
            by: Option<u32> = "--by N",
            /// Show this row at the top.
            row: Option<u64> = "--row N",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Change the size of a terminal that no window shows.
        Resize "resize" Layout on Terminal -> Nothing, covers [] {
            /// Columns, 2 to 400.
            cols: u16 = "COLS",
            /// Rows, 1 to 200.
            rows: u16 = "ROWS",
        }
        /// Name a session. An empty name removes it.
        Rename "rename" Layout on Terminal -> Nothing, covers [] {
            /// Name.
            name: String = "NAME",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// Send a signal to the program in the foreground.
        ///
        /// Press ctrl-c with terminal key to interrupt a command as a person does.
        Signal "signal" Manage on Terminal -> Nothing, covers [] {
            /// Signal.
            signal: Signal = "SIGNAL",
            /// Only if this program is in the foreground.
            program: Option<String> = "--program NAME",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
        /// End a session and its programs.
        Close "close" Manage on Terminal -> Nothing, covers [] {
            /// Also while something runs in it.
            force: bool = "--force",
            /// Also while a client on another device controls the terminal.
            shared: bool = "--shared",
        }
    }
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{find, parse};
    use crate::permission::Level;

    fn level(line: &str) -> Level {
        let words: Vec<_> = line.split(' ').map(str::to_owned).collect();
        let spec = find(&format!("terminal {}", words[0])).unwrap();
        parse(spec, &words[1..]).unwrap().call.level(spec)
    }

    #[test]
    fn levels_follow_what_a_command_can_do() {
        for (line, expected) in [
            ("get", Level::Layout),
            ("read --history", Level::Read),
            ("wait --end", Level::Read),
            ("send text", Level::Input),
            ("key ctrl-c", Level::Input),
            ("run make", Level::Input),
            ("new", Level::Layout),
            ("new --wait -- make", Level::Input),
            ("clear", Level::Manage),
            ("signal kill", Level::Manage),
            ("close", Level::Manage),
        ] {
            assert_eq!(level(line), expected, "{line}");
        }
    }

    #[test]
    fn a_person_sees_what_is_missing() {
        let mut output = Output {
            session: 1,
            text: "a".into(),
            first: Some(7),
            last: Some(7),
            position: 7,
            earlier: false,
            more: false,
            gap: false,
        };
        assert_eq!(output.text(), "a");
        (output.earlier, output.more, output.gap) = (true, true, true);
        let text = output.text();
        assert!(text.contains("--to 6") && text.contains("--after 7"), "{text}");
        let mut finished = Finished {
            session: 1,
            exit_code: None,
            source: "process".into(),
            output,
        };
        assert!(finished.text().contains("unknown"));
        finished.exit_code = Some(3);
        assert!(finished.text().ends_with("[Exit code 3]"));
    }
}
