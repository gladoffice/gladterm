//! `gladterm agent`
use super::{FilePath, Reply, values::table};
use crate::Direction;

choices! {
    /// Programs whose saved conversations can be read.
    pub enum Program {
        Claude "claude",
        Codex "codex",
        OpenCode "opencode",
        Antigravity "agy",
    }
}

choices! {
    /// A state to wait for. One can stand for several states of a session.
    pub enum Until {
        Approval "approval",
        Ready "ready",
        Working "working",
        Failed "failed",
        Exited "exited",
    }
}

impl Until {
    pub fn named(name: &str) -> Option<Self> {
        serde_json::from_value(name.into()).ok()
    }

    /// The states of a session that satisfy this one.
    pub fn states(self) -> &'static [&'static str] {
        match self {
            Self::Approval => &["approval", "blocked"],
            Self::Ready => &["ready", "completed"],
            Self::Working => &["working"],
            Self::Failed => &["failed", "interrupted"],
            Self::Exited => &["exited"],
        }
    }
}

/// Whether the agent that was there first is gone. It can start later than the
/// wait, and an editor can cover it for a moment.
pub fn replaced(first: &mut Option<String>, now: Option<String>) -> bool {
    match first {
        Some(first) => now.as_ref() != Some(first),
        None => {
            *first = now;
            false
        }
    }
}

/// Whether a source reports the state itself. The others only look at the
/// screen or the shell, so that "ready" does not prove that a turn ended.
pub fn certain(source: &str) -> bool {
    matches!(source, "events" | "program" | "exit")
}

fn hedge(state: &str, certain: bool) -> String {
    if certain {
        state.into()
    } else {
        format!("{state}?")
    }
}

record! {
    /// One agent in a terminal.
    pub struct AgentInfo {
        /// Number of the session
        pub session: u64,
        /// Pane in this window, null elsewhere
        pub pane: Option<u64>,
        /// Name of the program
        pub agent: String,
        /// approval, blocked, ready, completed, working, failed, interrupted, unavailable or unknown
        pub state: String,
        /// Where the state comes from: events, program, shell, screen or none
        pub source: String,
        /// Whether the agent reports the state itself
        pub certain: bool,
        /// Folder of the agent
        pub directory: Option<String>,
        /// ID for agent resume and agent show, null until there is something to continue
        pub conversation: Option<String>,
        /// Title of the conversation
        pub title: Option<String>,
    }
}

record! {
    pub struct AgentList {
        /// Number of the window that answered
        pub window: u64,
        /// One entry per agent: session, pane, agent, state, source, certain, directory, conversation, title
        pub agents: Vec<AgentInfo>,
    }
}

impl Reply for AgentList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        table(
            [
                "SESSION",
                "PANE",
                "AGENT",
                "STATE",
                "CONVERSATION",
                "DIRECTORY",
                "TITLE",
            ],
            self.agents.iter().map(|a| {
                [
                    a.session.to_string(),
                    a.pane.map_or_else(String::new, |pane| pane.to_string()),
                    a.agent.clone(),
                    hedge(&a.state, a.certain),
                    a.conversation.clone().unwrap_or_default(),
                    a.directory.clone().unwrap_or_default(),
                    a.title.clone().unwrap_or_default(),
                ]
            }),
        )
    }
}

record! {
    pub struct InstalledAgent {
        /// Name for agent start
        pub name: String,
        /// Name in the New menu
        pub title: String,
        /// What GladTerm runs
        pub command: Vec<String>,
        /// Whether GladTerm talks to it over the Agent Client Protocol
        pub acp: bool,
    }
}

record! {
    pub struct InstalledList {
        /// In the order of the New menu: name, title, command, acp
        pub agents: Vec<InstalledAgent>,
        /// Why agents added by the user are missing
        pub warning: Option<String>,
    }
}

impl Reply for InstalledList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = table(
            ["NAME", "TITLE", "COMMAND"],
            self.agents
                .iter()
                .map(|a| [a.name.clone(), a.title.clone(), a.command.join(" ")]),
        );
        if let Some(warning) = &self.warning {
            text.push_str("\n\n");
            text.push_str(warning);
        }
        text
    }
}

record! {
    pub struct Started {
        /// Number of the new session
        pub session: u64,
        /// Its pane, null without a window
        pub pane: Option<u64>,
        /// Whether the first message arrived: confirmed, written, or null without a message
        pub delivery: Option<String>,
    }
}

impl Reply for Started {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = format!("session {}", self.session);
        if let Some(pane) = self.pane {
            text.push_str(&format!(", pane {pane}"));
        }
        if let Some(delivery) = &self.delivery {
            text.push_str(&format!(", message {delivery}"));
        }
        text
    }
}

/// A message can contain anything. Keep escape sequences out of the caller's
/// terminal. --json has the exact text.
fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.replace("\r\n", "\n").chars() {
        if c.is_control() && !matches!(c, '\n' | '\t') {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

record! {
    pub struct Sent {
        /// Number of the session
        pub session: u64,
        /// confirmed: the agent reported the message. written: typed with Enter, but not reported
        pub delivery: String,
        /// State after the command, as in agent list
        pub state: String,
        /// Where the state comes from, as in agent list
        pub source: String,
        /// Whether the agent reports the state itself
        pub certain: bool,
        /// The reply with --wait, null if the agent wrote none
        pub reply: Option<String>,
    }
}

impl Reply for Sent {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        match &self.reply {
            Some(reply) => printable(reply),
            None => format!(
                "Message {}. The agent is {}.",
                self.delivery,
                hedge(&self.state, self.certain)
            ),
        }
    }
}

record! {
    pub struct AgentState {
        /// Number of the session
        pub session: u64,
        /// State, as in agent list
        pub state: String,
        /// Where the state comes from, as in agent list
        pub source: String,
        /// Whether the agent reports the state itself. If not, ready does not prove that a turn ended
        pub certain: bool,
    }
}

impl Reply for AgentState {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        hedge(&self.state, self.certain)
    }
}

record! {
    pub struct ChatMessage {
        /// Position in the conversation, from 1
        pub number: usize,
        /// user or assistant
        pub speaker: String,
        /// Time in UTC, null if unknown
        pub time: Option<String>,
        /// Text, null for a prompt that GladTerm did not see
        pub text: Option<String>,
    }
}

record! {
    pub struct ChatText {
        /// Name of the program
        pub agent: String,
        /// ID of the conversation, null before it is saved
        pub conversation: Option<String>,
        /// Number of messages in the conversation
        pub total: usize,
        /// The chosen messages: number, speaker, time, text
        pub messages: Vec<ChatMessage>,
        /// Use this with --from for the messages that did not fit, else null
        pub next: Option<usize>,
    }
}

impl Reply for ChatText {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let one = self.messages.len() == 1;
        let mut parts: Vec<_> = self
            .messages
            .iter()
            .map(|m| {
                let text = printable(m.text.as_deref().unwrap_or("(text unknown)"));
                // One message is most useful without a heading.
                if one {
                    return text;
                }
                let time = m.time.as_deref().unwrap_or_default();
                format!("[{}] {} {time}", m.number, m.speaker).trim_end().to_owned() + "\n" + &text
            })
            .collect();
        if let Some(next) = self.next {
            parts.push(format!("(More messages. Continue with --from {next}.)"));
        }
        if parts.is_empty() {
            return "No messages.".into();
        }
        parts.join("\n\n")
    }
}

record! {
    pub struct SavedConversation {
        /// ID for agent resume and agent show
        pub conversation: String,
        /// claude, codex, opencode or agy
        pub agent: String,
        /// Title, or null
        pub title: Option<String>,
        /// Folder of the conversation
        pub directory: Option<String>,
        /// Time of the first record in UTC
        pub started: Option<String>,
        /// Time of the last record in UTC
        pub updated: Option<String>,
    }
}

record! {
    pub struct SavedList {
        /// Newest first: conversation, agent, title, directory, started, updated
        pub conversations: Vec<SavedConversation>,
        /// Whether --limit left out older ones
        pub more: bool,
        /// Why those of an agent are missing
        pub warning: Option<String>,
    }
}

impl Reply for SavedList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let rows = self.conversations.iter().map(|c| {
            [
                c.conversation.clone(),
                c.agent.clone(),
                c.updated.clone().unwrap_or_default(),
                c.directory.clone().unwrap_or_default(),
                c.title.clone().unwrap_or_default(),
            ]
        });
        let mut text = table(
            ["CONVERSATION", "AGENT", "UPDATED", "DIRECTORY", "TITLE"],
            rows,
        );
        if self.more {
            text.push_str("\n\n(There are older ones. Use a higher --limit.)");
        }
        if let Some(warning) = &self.warning {
            text.push_str("\n\n");
            text.push_str(warning);
        }
        text
    }
}

choices! {
    /// What the pane of an agent can show.
    pub enum View {
        Chat "chat",
        Terminal "terminal",
    }
}

record! {
    pub struct Shown {
        /// Number of the terminal session
        pub session: u64,
        /// Pane of the terminal
        pub pane: u64,
        /// chat or terminal
        pub view: String,
        /// Whether a switch still waits, for example for an input method. The pane says what to press
        pub pending: bool,
    }
}

impl Reply for Shown {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let pending = if self.pending { " (switch pending)" } else { "" };
        format!("{}{pending}", self.view)
    }
}

record! {
    pub struct Drafted {
        /// Number of the terminal session
        pub session: u64,
        /// Pane of the Chat
        pub pane: u64,
        /// Whether it took the place of another draft
        pub replaced: bool,
    }
}

impl Reply for Drafted {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        format!("Draft in pane {}, not sent", self.pane)
    }
}

commands! {
    "agent" "Coding agents in terminals and their conversations.";
    window {
        /// List the running agents.
        ///
        /// Includes agents without a pane. A question mark after the state means
        /// that it was read from the screen or the shell, not reported by the agent.
        List "list" Layout on Nothing -> AgentList, covers [] {}

        /// List the installed agents of the New menu.
        Installed "installed" Layout on Nothing -> InstalledList, covers [] {}

        /// Start an agent in a new tab, a split or without a pane.
        ///
        /// With --message, wait until the agent takes input and send the message. If that
        /// fails, the agent keeps running and the error names its session. An agent with
        /// both ACP and a terminal program starts over ACP. For the terminal program use
        /// tab new, such as gladterm tab new -- opencode.
        Start "start" Input on Nothing focus -> Started, covers ["chat.claude", "chat.codex", "chat.opencode"] {
            /// Name from agent installed, such as claude or codex.
            name: String = "NAME",
            /// First message.
            message: Option<String> = "--message TEXT",
            /// Folder to work in. Default: the folder of the caller's or the active terminal.
            cwd: Option<FilePath> = "--cwd DIR",
            /// Split a pane on this side instead of opening a tab.
            split: Option<Direction> = "--split SIDE",
            /// Pane to split. Default: the caller's pane, else the active one.
            beside: Option<u64> = "--beside PANE",
            /// Open no pane. Find it later in Sessions.
            detached: bool = "--detached",
            /// Model, for claude and codex.
            model: Option<String> = "--model NAME",
            /// Seconds to wait before the first message. Default: 30.
            timeout: Option<f64> = "--timeout SECONDS",
        }

        /// Send a message to an agent, as Chat does.
        ///
        /// Refused without typing anything if the agent waits for approval, is busy (Claude
        /// Code accepts messages while it works), shows a dialog or has an unsent draft.
        /// Exit code 4 means that the result is unknown. Check the terminal and do not
        /// send again. Commands such as "/model opus" work for claude and codex.
        Message "message" Input on Terminal -> Sent, covers [] {
            /// Text of the message.
            text: String = "TEXT",
            /// Wait for the end of the turn and print the reply.
            wait: bool = "--wait",
            /// Give up waiting after this time. The message stays sent.
            timeout: Option<f64> = "--timeout SECONDS",
        }

        /// Put text into the input box of Chat without sending it.
        ///
        /// The user reviews and sends it. Refused if the terminal does not show Chat, see
        /// agent view, or if the user has a draft or the keyboard there.
        Draft "draft" Input on Terminal -> Drafted, covers [] {
            /// Text of the draft.
            text: String = "TEXT",
            /// Take the place of an existing draft. Use Undo in Chat to restore it before sending.
            replace: bool = "--replace",
        }

        /// Show an agent in Chat or in its original program, as F6 does.
        ///
        /// Without VIEW, print the current one. For an agent over ACP, terminal is the
        /// connection log. Drafts stay, and nothing is typed or sent. The pane with the
        /// keyboard needs --focus, because typed text would reach another place.
        /// Example: gladterm agent view chat --session 4
        View "view" Layout on Terminal focus -> Shown, covers ["chat.log"] {
            /// chat or terminal.
            view: Option<View> = "VIEW",
        }

        /// Read the conversation of a running agent.
        ///
        /// Prints the last reply without other options.
        Read "read" Read on Terminal -> ChatText, covers [] {
            /// Only this message.
            message: Option<usize> = "--message N",
            /// First message of a range.
            from: Option<usize> = "--from N",
            /// Last message of a range.
            to: Option<usize> = "--to N",
            /// The last N messages.
            last: Option<usize> = "--last N",
            /// Only messages with this text, ignoring case.
            find: Option<String> = "--find TEXT",
            /// The whole conversation.
            all: bool = "--all",
        }

        /// Stop the current turn of an agent.
        ///
        /// For claude, codex and agents over ACP. Refused if the agent does not work or
        /// waits for approval, since the same key would answer the question.
        Interrupt "interrupt" Input on Terminal -> AgentState, covers [] {}

        /// Continue a saved conversation in a new tab, a split or without a pane.
        ///
        /// Refused if the conversation is already open in another program. For opencode and
        /// agy this opens Chat over ACP.
        Resume "resume" Input on Nothing focus -> Started, covers [] {
            /// ID from agent conversations.
            conversation: String = "ID",
            /// Split a pane on this side instead of opening a tab.
            split: Option<Direction> = "--split SIDE",
            /// Pane to split. Default: the caller's pane, else the active one.
            beside: Option<u64> = "--beside PANE",
            /// Open no pane. Find it later in Sessions.
            detached: bool = "--detached",
            /// Continue even if GladTerm cannot check whether another program has it open.
            closed_elsewhere: bool = "--closed-elsewhere",
        }

        /// List the saved conversations of Claude Code, Codex, OpenCode and Antigravity.
        ///
        /// Find one by its text with gladterm search conversations.
        Conversations "conversations" Read on Nothing -> SavedList, covers [] {
            /// Only of this program.
            agent: Option<Program> = "--agent NAME",
            /// Only in this folder and below.
            directory: Option<FilePath> = "--directory DIR",
            /// How many. Default: 20.
            limit: Option<usize> = "--limit N",
        }

        /// Read a saved conversation of one of these agents.
        ///
        /// Prints it from the start without other options.
        Show "show" Read on Nothing -> ChatText, covers [] {
            /// ID from agent conversations.
            conversation: String = "ID",
            /// Only this message.
            message: Option<usize> = "--message N",
            /// First message of a range.
            from: Option<usize> = "--from N",
            /// Last message of a range.
            to: Option<usize> = "--to N",
            /// The last N messages.
            last: Option<usize> = "--last N",
            /// Only messages with this text, ignoring case.
            find: Option<String> = "--find TEXT",
        }
    }
    service {
        /// Wait until an agent reaches a state.
        ///
        /// Returns at once if it already has that state. "approval" is also a question and
        /// "failed" also an interruption. Exit code 4 means that there is no status.
        Wait "wait" Layout on Terminal -> AgentState, covers [] {
            /// State to wait for. Repeat it for several. Default: ready.
            until: Vec<Until> = "--until STATE",
            /// Give up after this time.
            timeout: Option<f64> = "--timeout SECONDS",
        }
    }
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{find, parse};

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_reply_never_controls_the_terminal_of_the_caller() {
        assert_eq!(printable("a\r\n\tb\u{1b}]52;c;eA==\u{7}"), "a\n\tb\\u{1b}]52;c;eA==\\u{7}");
    }

    #[test]
    fn only_reported_states_are_certain() {
        for source in ["events", "program", "exit"] {
            assert!(certain(source));
        }
        for source in ["screen", "shell", "none"] {
            assert!(!certain(source));
        }
        let state = |certain| AgentState {
            session: 1,
            state: "ready".into(),
            source: "screen".into(),
            certain,
        };
        assert_eq!(state(true).text(), "ready");
        assert_eq!(state(false).text(), "ready?");
    }

    #[test]
    fn every_state_to_wait_for_has_a_name() {
        for name in ["approval", "ready", "working", "failed", "exited"] {
            assert!(Until::named(name).unwrap().states().contains(&name));
        }
        assert_eq!(Until::named("done"), None);
        let spec = find("agent wait").unwrap();
        assert!(parse(spec, &words("--until ready --until failed")).is_ok());
        assert!(parse(spec, &words("--until done")).is_err());
    }

    #[test]
    fn a_message_is_one_argument() {
        let spec = find("agent message").unwrap();
        let parsed = parse(spec, &words("--session 3 hello --wait")).unwrap();
        assert_eq!(parsed.call.args["text"], "hello");
        assert_eq!(parsed.call.target.session, Some(3));
        assert!(parse(spec, &words("two words")).is_err());
        assert!(parse(spec, &[]).is_err());
    }

    #[test]
    fn one_message_is_plain_text_and_several_have_headings() {
        let message = |number, text: Option<&str>| ChatMessage {
            number,
            speaker: "assistant".into(),
            time: None,
            text: text.map(str::to_owned),
        };
        let mut chat = ChatText {
            agent: "claude".into(),
            conversation: None,
            total: 3,
            messages: vec![message(2, Some("Done."))],
            next: None,
        };
        assert_eq!(chat.text(), "Done.");
        chat.messages.push(message(3, None));
        chat.next = Some(4);
        assert_eq!(
            chat.text(),
            "[2] assistant\nDone.\n\n[3] assistant\n(text unknown)\n\n(More messages. Continue with --from 4.)"
        );
    }
}

#[test]
fn a_shell_does_not_take_the_place_of_its_agent() {
    let mut first = None;
    let mut look = |now: Option<&str>| replaced(&mut first, now.map(str::to_owned));
    assert!(!look(None));
    assert!(!look(Some("claude")));
    assert!(look(None) && look(Some("codex")));
    assert!(!look(Some("claude")));
}
