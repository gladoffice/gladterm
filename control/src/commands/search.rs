//! `gladterm search`
use super::{FilePath, NO_MATCHES, Reply, agent::Program, values::table};

choices! {
    /// Part of the search window.
    pub enum Section {
        Terminals "terminals",
        Files "files",
        Conversations "conversations",
        Commands "commands",
        Help "help",
    }
}

choices! {
    /// Who wrote a message.
    pub enum Speaker {
        User "user",
        Assistant "assistant",
    }
}

choices! {
    /// Up to now.
    pub enum Period {
        Today "today",
        Week "week",
        Month "month",
        Year "year",
    }
}

choices! {
    pub enum State {
        On "on",
        Off "off",
    }
}

record! {
    pub struct TerminalHit {
        /// Number of the session
        pub session: u64,
        /// Service that the session number belongs to
        pub instance: String,
        /// SSH host, null on this computer
        pub host: Option<String>,
        /// Pane that shows it, null without one in this window
        pub pane: Option<u64>,
        /// Tab of that pane, from 1
        pub tab: Option<usize>,
        /// Title of the tab or name of the session
        pub title: String,
        /// Line in the kept output, from 1. A long wrapped line counts once
        pub line: usize,
        /// Column of the first match in characters, from 1
        pub column: usize,
        /// The line. A very long one is cut around the match
        pub text: String,
        /// Lines before it, with --context
        pub before: Vec<String>,
        /// Lines after it, with --context
        pub after: Vec<String>,
    }
}

record! {
    pub struct TerminalHits {
        /// Newest line of each terminal first: session, instance, host, pane, tab, title, line, column, text, before, after
        pub matches: Vec<TerminalHit>,
        /// Number of terminals that were read
        pub searched: usize,
        /// Terminals that could not be read, with the reason
        pub unavailable: Vec<String>,
        /// Whether --limit left out matches
        pub truncated: bool,
    }
}

record! {
    pub struct FileHit {
        /// Absolute path
        pub path: String,
        /// Whether the match is the name of a folder
        pub directory: bool,
        /// Line of the match, from 1, null for a match in the name
        pub line: Option<usize>,
        /// Column of the first match in characters, from 1, null for a match in the name
        pub column: Option<usize>,
        /// The line or the path below the folder. A very long line is cut around the match
        pub text: String,
        /// Lines before it, with --context
        pub before: Vec<String>,
        /// Lines after it, with --context
        pub after: Vec<String>,
    }
}

record! {
    pub struct FileHits {
        /// The searched folder, null with --all
        pub directory: Option<String>,
        /// Files in no fixed order: path, directory, line, column, text, before, after
        pub matches: Vec<FileHit>,
        /// Number of files and folders that could not be read
        pub skipped: usize,
        /// Whether an index answered. It can be older than the files
        pub indexed: bool,
        /// Whether --limit left out matches
        pub truncated: bool,
    }
}

record! {
    pub struct ConversationHit {
        /// claude, codex, opencode or agy
        pub agent: String,
        /// ID of the conversation
        pub conversation: String,
        /// user or assistant
        pub speaker: String,
        /// Time in UTC
        pub time: String,
        /// Folder of the conversation
        pub directory: Option<String>,
        /// Position of the message, for search window --at
        pub at: u64,
        /// The part of the message around the match
        pub text: String,
    }
}

record! {
    pub struct ConversationHits {
        /// Newest message first: agent, conversation, speaker, time, directory, at, text
        pub matches: Vec<ConversationHit>,
        /// Number of files and records that could not be read
        pub skipped: usize,
        /// Whether --limit left out matches
        pub truncated: bool,
        /// Why the results have nothing of an agent
        pub warning: Option<String>,
    }
}

record! {
    pub struct Shown {
        /// Pane of the terminal
        pub pane: u64,
        /// Number of the line
        pub line: usize,
        /// The line
        pub text: String,
    }
}

record! {
    pub struct IndexInfo {
        /// The folder
        pub directory: String,
        /// Whether it also helps to search in files
        pub contents: bool,
        /// Number of files and folders in it
        pub entries: u64,
        /// Size on disk
        pub bytes: u64,
        /// Number of files and folders that could not be read
        pub skipped: u64,
    }
}

record! {
    pub struct IndexList {
        /// The folders in Settings, Search: directory, contents, entries, bytes, skipped
        pub indexes: Vec<IndexInfo>,
        /// Folders that an indexed search leaves out
        pub excluded: Vec<String>,
        /// Whether GladTerm refreshes the indexes itself
        pub refresh: bool,
    }
}

/// A file or a program can print anything. Keep it on its line and out of the
/// caller's terminal.
fn clean(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && c != '\t' {
            line.extend(c.escape_default());
        } else {
            line.push(c);
        }
    }
    line
}

/// One match like grep shows it, with its context.
fn lines(out: &mut Vec<String>, at: &str, line: usize, text: &str, around: [&[String]; 2]) {
    let [before, after] = around;
    if !(before.is_empty() && after.is_empty()) && !out.is_empty() {
        out.push("--".into());
    }
    let first = line.saturating_sub(before.len());
    for (i, text) in before.iter().enumerate() {
        out.push(format!("{at}-{}- {}", first + i, clean(text)));
    }
    out.push(format!("{at}:{line}: {}", clean(text)));
    for (i, text) in after.iter().enumerate() {
        out.push(format!("{at}-{}- {}", line + 1 + i, clean(text)));
    }
}

fn notices(out: &mut Vec<String>, truncated: bool, skipped: usize) {
    if out.is_empty() {
        out.push(NO_MATCHES.into());
    }
    if truncated {
        out.push("There are more matches. Refine the search or raise --limit.".into());
    }
    if skipped > 0 {
        out.push(format!("{skipped} could not be read."));
    }
}

impl Reply for TerminalHits {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    /// SESSION:LINE: TEXT
    fn text(&self) -> String {
        let mut out = vec![];
        for hit in &self.matches {
            let at = match &hit.host {
                Some(host) => format!("{}@{}", hit.session, clean(host)),
                None => hit.session.to_string(),
            };
            lines(
                &mut out,
                &at,
                hit.line,
                &hit.text,
                [&hit.before, &hit.after],
            );
        }
        notices(&mut out, self.truncated, 0);
        out.extend(self.unavailable.iter().map(|reason| clean(reason)));
        out.join("\n")
    }
}

impl Reply for FileHits {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    /// PATH or PATH:LINE: TEXT
    fn text(&self) -> String {
        let mut out = vec![];
        for hit in &self.matches {
            let path = clean(&hit.path);
            match hit.line {
                Some(line) => lines(&mut out, &path, line, &hit.text, [&hit.before, &hit.after]),
                None if hit.directory => out.push(format!("{path}/")),
                None => out.push(path),
            }
        }
        notices(&mut out, self.truncated, self.skipped);
        if self.indexed {
            out.push("The index answered. It can be older than the files.".into());
        }
        out.join("\n")
    }
}

impl Reply for ConversationHits {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut out = vec![];
        for hit in &self.matches {
            out.push(format!(
                "{} {} --at {} {} {}: {}",
                hit.agent,
                hit.conversation,
                hit.at,
                hit.time,
                hit.speaker,
                clean(&hit.text)
            ));
        }
        notices(&mut out, self.truncated, self.skipped);
        out.extend(self.warning.clone());
        out.join("\n")
    }
}

impl Reply for Shown {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        clean(&self.text)
    }
}

impl Reply for IndexList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = table(
            ["ENTRIES", "BYTES", "CONTENTS", "DIRECTORY"],
            self.indexes.iter().map(|index| {
                [
                    index.entries.to_string(),
                    index.bytes.to_string(),
                    if index.contents { "yes" } else { "no" }.into(),
                    index.directory.clone(),
                ]
            }),
        );
        for path in &self.excluded {
            text.push_str(&format!("\nExcluded: {}", clean(path)));
        }
        let refresh = if self.refresh { "on" } else { "off" };
        text.push_str(&format!("\nAutomatic refresh: {refresh}"));
        text
    }
}

commands! {
    "search" "Search terminals, files and conversations.";
    window {
        /// Search the kept output of terminals.
        ///
        /// Searches the terminal of the caller, or the active one outside GladTerm. Other
        /// terminals need the permission read, which is asked once for all of them.
        /// Continue with: gladterm search go LINE --pane N.
        Terminals "terminals" Layout on Nothing -> TerminalHits, covers [] {
            /// Text to find.
            query: String = "QUERY",
            /// The terminal of the caller, also together with others.
            current: bool = "--current",
            /// Terminal in this pane. Repeat it for several.
            pane: Vec<u64> = "--pane N",
            /// Terminals in this tab, from 1. Repeat it for several.
            tab: Vec<usize> = "--tab N",
            /// Session of this computer, also without a window. Repeat it for several.
            session: Vec<u64> = "--session N",
            /// Every terminal of the window and every session of its services.
            all: bool = "--all",
            /// Tell uppercase from lowercase.
            case: bool = "--case",
            /// Only whole words.
            word: bool = "--word",
            /// QUERY is a regular expression.
            regex: bool = "--regex",
            /// How many matching lines, up to 10000. Default: 200.
            limit: Option<usize> = "--limit N",
            /// Lines to add before and after each match, up to 20.
            context: Option<usize> = "--context N",
        }

        /// Search names and contents of files, as in the search window.
        ///
        /// Includes unsaved text of open editors. Without --regex, * and ? in a name
        /// stand for any characters.
        Files "files" Read on Nothing -> FileHits, covers [] {
            /// Text to find.
            query: String = "QUERY",
            /// Folder to search. Default: the caller's folder.
            directory: Option<FilePath> = "--directory DIR",
            /// The folders of Settings, Search instead of one folder.
            all: bool = "--all",
            /// Only names of files and folders.
            names: bool = "--names",
            /// Only text in files.
            contents: bool = "--contents",
            /// Tell uppercase from lowercase.
            case: bool = "--case",
            /// Only whole words.
            word: bool = "--word",
            /// QUERY is a regular expression.
            regex: bool = "--regex",
            /// Only files with such a name or path, such as "*.rs" or "src/**/*.ts".
            glob: Option<String> = "--glob PATTERN",
            /// Also hidden files.
            hidden: bool = "--hidden",
            /// Also files that .gitignore leaves out.
            ignored: bool = "--ignored",
            /// Use the index of the folder if there is one.
            indexed: bool = "--indexed",
            /// How many matches, up to 10000. Default: 200.
            limit: Option<usize> = "--limit N",
            /// Lines to add before and after each match in a file, up to 20.
            context: Option<usize> = "--context N",
        }

        /// Search saved conversations of Claude Code, Codex, OpenCode and Google Antigravity.
        ///
        /// Open a result with: gladterm search window --conversation ID --at N.
        Conversations "conversations" Read on Nothing -> ConversationHits, covers [
            "menu.filter.Agent", "menu.filter.Sender", "menu.filter.Time",
        ] {
            /// Text to find.
            query: String = "QUERY",
            /// Only conversations of this folder and below. Default: all.
            directory: Option<FilePath> = "--directory DIR",
            /// Only of this program.
            agent: Option<Program> = "--agent NAME",
            /// Only messages that the user or the assistant wrote.
            speaker: Option<Speaker> = "--speaker NAME",
            /// Only messages of today or of the last 7 days, 30 days or 12 months.
            time: Option<Period> = "--time PERIOD",
            /// Only the conversation with this ID. Its beginning is enough.
            conversation: Option<String> = "--conversation ID",
            /// Tell uppercase from lowercase.
            case: bool = "--case",
            /// Only whole words.
            word: bool = "--word",
            /// QUERY is a regular expression.
            regex: bool = "--regex",
            /// How many messages, up to 10000. Default: 50.
            limit: Option<usize> = "--limit N",
        }

        /// Find the prompts after which an agent asked to edit a file.
        ///
        /// Shows what was requested, not whether the file changed.
        Edits "edits" Read on Nothing -> ConversationHits, covers [] {
            /// The file.
            file: FilePath = "FILE",
            /// How many prompts, up to 10000. Default: 50.
            limit: Option<usize> = "--limit N",
        }

        /// Scroll a terminal to a line.
        ///
        /// Take LINE from search terminals. Lines move up once the terminal drops old
        /// output, so pass the text too. The terminal then scrolls only if the line still
        /// contains it. --focus also shows the pane.
        Go "go" Read on Terminal focus -> Shown, covers [] {
            /// Number of the line, from 1.
            line: usize = "LINE",
            /// Column in characters, from 1, for a long wrapped line.
            column: Option<usize> = "--column N",
            /// Text that the line must contain.
            text: Option<String> = "--text TEXT",
        }

        /// Open the search window or change what it shows.
        ///
        /// A new window takes the keyboard, so opening one needs --focus. Without --focus
        /// this changes a window that is already open. The sections commands and help are
        /// the command palette and the shortcuts, and take no other options.
        Window "window" Layout on Window focus -> super::Nothing, covers [
            "terminal.search_window", "file.search", "history.search",
            "commands.open", "help.open",
            "menu.search.Conversation", "menu.search.All", "menu.search.Folder",
        ] {
            /// Text to find. Default: keep the current text.
            query: Option<String> = "QUERY",
            /// What to search. Default: terminals.
            section: Option<Section> = "--section NAME",
            /// Folder for files and conversations.
            directory: Option<FilePath> = "--directory DIR",
            /// All terminals, all conversations or the folders of Settings, Search.
            all: bool = "--all",
            /// Tell uppercase from lowercase.
            case: bool = "--case",
            /// Only whole words, for files and conversations.
            word: bool = "--word",
            /// QUERY is a regular expression.
            regex: bool = "--regex",
            /// Only names of files and folders.
            names: bool = "--names",
            /// Only files with such a name or path.
            glob: Option<String> = "--glob PATTERN",
            /// Also hidden files.
            hidden: bool = "--hidden",
            /// Also files that .gitignore leaves out.
            ignored: bool = "--ignored",
            /// Use the index of the folder if there is one.
            indexed: bool = "--indexed",
            /// List the prompts for edits of this file.
            edits: Option<FilePath> = "--edits FILE",
            /// Open this saved conversation.
            conversation: Option<String> = "--conversation ID",
            /// Message of that conversation, from search conversations. Default: the last one.
            at: Option<u64> = "--at N",
        }

        /// Close the search window.
        Close "close" Layout on Window -> super::Nothing, covers [] {}

        /// List the folders of Settings, Search and their indexes.
        Indexes "indexes" Read on Nothing -> IndexList, covers [] {}

        /// Build, refresh or delete the index of a folder.
        Index "index" Manage on Nothing -> IndexList, covers [] {
            /// The folder.
            directory: FilePath = "DIR",
            /// The index for text in files instead of names.
            contents: bool = "--contents",
            /// Delete the index. The files stay.
            delete: bool = "--delete",
        }

        /// Leave a folder out of every indexed search.
        Exclude "exclude" Manage on Nothing -> IndexList, covers [] {
            /// The folder.
            directory: FilePath = "DIR",
            /// Search it again.
            undo: bool = "--undo",
        }

        /// Turn the automatic refresh of the indexes on or off.
        Refresh "refresh" Manage on Nothing -> IndexList, covers [] {
            /// on or off.
            state: State = "STATE",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_print_with_context_and_without_control_characters() {
        let hit = |line, text: &str, before: &[&str]| TerminalHit {
            session: 3,
            instance: "i".into(),
            host: None,
            pane: Some(1),
            tab: Some(1),
            title: "Build".into(),
            line,
            column: 1,
            text: text.into(),
            before: before.iter().map(|s| (*s).into()).collect(),
            after: vec![],
        };
        let mut hits = TerminalHits {
            matches: vec![
                hit(9, "error\x1b]52;c;x\x07", &[]),
                hit(4, "error", &["a", "b"]),
            ],
            searched: 1,
            unavailable: vec![],
            truncated: true,
        };
        assert_eq!(
            hits.text(),
            "3:9: error\\u{1b}]52;c;x\\u{7}\n--\n3-2- a\n3-3- b\n3:4: error\n\
             There are more matches. Refine the search or raise --limit."
        );
        hits.matches.clear();
        hits.truncated = false;
        assert_eq!(hits.text(), "No matches.");
    }
}
