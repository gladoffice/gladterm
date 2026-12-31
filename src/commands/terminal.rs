//! `gladterm terminal`. `Server::write` and `Server::wait_until` are the only
//! ways to write to a terminal and to wait for one, also for other groups.
use super::{CHANGED, Order, done, next_change, time_limit, within};
use crate::{
    Server, activity,
    input::{self, Event, Key, Modes},
    process,
    screen::{At, Frame, Range, Size, Text, View},
    session::{Foreground, Ran, Session, soon},
    valid_label,
};
use gladterm_control::{
    commands::{
        Code, Failure, Nothing,
        terminal::{
            Finished, InService, Match, Matches, Output, ScrollTo, Sent, Signal, Started,
            TerminalDetails, TerminalInfo, TerminalList, Waited,
        },
    },
    permission::{Level, WAITS},
};
use regex_automata::{meta::Regex, util::syntax};
use serde_json::Value;
use std::{
    cell::Cell,
    collections::VecDeque,
    fs::File,
    io,
    path::PathBuf,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use tokio::time::sleep_until;

/// The same limit as for a paste in the window.
const MAX_INPUT: usize = 128 * 1024;
const MAX_OUTPUT: usize = 256 * 1024;
const LINES: usize = 1000;
const MATCHES: usize = 100;
/// A shell needs a moment between its prompt and waiting for input. Look after
/// this time and a few times more with twice the pause, then not until it
/// prints something.
const SETTLE: Duration = Duration::from_millis(100);
const LOOKS: u32 = 5;

/// What to type.
pub enum Typed<'a> {
    /// A paste, with Enter after it if asked for.
    Text(&'a str, bool),
    Keys(&'a [String], u16),
}

/// Conditions for writing. The default refuses the least likely mistakes only.
#[derive(Clone, Copy, Default)]
pub struct Guard<'a> {
    /// The program that must be in the foreground.
    pub program: Option<&'a str>,
    /// Also write while a client on another device controls the terminal.
    pub shared: bool,
    /// Refuse unless a shell waits at an empty prompt.
    pub prompt: bool,
}

/// The state right before a write. Waiting from here misses nothing.
#[derive(Clone, Copy, Default)]
pub struct Before {
    /// The row where the line with the cursor started.
    pub position: u64,
    /// Commands that had started and ended.
    counts: (u64, u64),
    marked: bool,
    /// The shell edited the line itself.
    edits: bool,
}

/// Until this `run` without marks is done, no other one may follow.
struct Reserved(Weak<Session>, bool);

impl Drop for Reserved {
    fn drop(&mut self) {
        if let Some(session) = self.0.upgrade()
            && session.ran.get() == Some(Ran::Waits)
        {
            session.ran.set(self.1.then_some(Ran::Edits))
        }
    }
}

/// What ends a wait. The first condition that is met counts.
#[derive(Default)]
pub struct Until<'a> {
    /// Only output after this position. Without it the screen counts too.
    pub after: Option<u64>,
    pub pattern: Option<&'a Regex>,
    /// No output for this time.
    pub silence: Option<Duration>,
    pub command: Option<Running>,
    pub end: bool,
}

/// The command that somebody waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Running {
    /// The shell marks this one, or its end is number `.1` of all ends.
    Marked(u64, u64),
    /// The shell marks nothing. Watch its processes once the cursor has left
    /// this row, and whether it edits the line again if it did.
    Process(u64, bool),
}

pub enum Reason {
    Text { row: u64, line: String },
    Silence,
    Command(Ended),
    End(Option<i32>),
}

pub struct Ended {
    /// `shell` or `process`.
    source: &'static str,
    exit: Option<i32>,
    output: Option<(At, At)>,
    /// See `Marked`.
    lost: bool,
}

pub struct Met {
    pub reason: Reason,
    pub position: u64,
    pub gap: bool,
}

/// `exit status: 2` as the service stores it.
fn exit_code(status: &str) -> Option<i32> {
    status.strip_prefix("exit status: ")?.parse().ok()
}

/// Text or a regular expression as a pattern for one line.
pub fn pattern(text: &str, regex: bool, ignore_case: bool) -> Result<Regex, Failure> {
    if text.is_empty() {
        return Err(Failure::usage("Expected some text to look for."));
    }
    let mut escaped = String::new();
    if !regex {
        for c in text.chars() {
            if r"\.+*?()|[]{}^$#&-~".contains(c) {
                escaped.push('\\');
            }
            escaped.push(c);
        }
    }
    Regex::builder()
        .configure(Regex::config().nfa_size_limit(Some(4 * 1024 * 1024)))
        .syntax(syntax::Config::new().case_insensitive(ignore_case))
        .build(if regex { text } else { &escaped })
        .map_err(|e| match e.syntax_error() {
            Some(e) => Failure::usage(format!("Invalid regular expression. {e}")),
            None => Failure::usage("Regular expression too complex. Use a shorter one."),
        })
}

/// Read a key such as `ctrl-shift-up`, `alt-x` or `A`.
fn key(name: &str) -> Result<Key<'static>, Failure> {
    const NAMES: &[&str] = &[
        "enter",
        "tab",
        "backspace",
        "escape",
        "space",
        "up",
        "down",
        "right",
        "left",
        "home",
        "end",
        "insert",
        "delete",
        "pageup",
        "pagedown",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
    ];
    // Lower case, text and text with Shift of every key that types ASCII.
    const TYPED: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
    const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut key = Key::default();
    let mut rest = name;
    while let Some((modifier, next)) = rest.split_once('-').filter(|(_, next)| !next.is_empty()) {
        match modifier {
            "ctrl" => key.control = true,
            "alt" => key.alt = true,
            "shift" => key.shift = true,
            "super" => key.platform = true,
            _ => break,
        }
        rest = next;
    }
    let find = |text: &'static str| text.find(rest).map(|i| &text[i..=i]);
    let lower = rest.to_ascii_lowercase();
    if let Some(name) = NAMES.iter().find(|name| **name == lower) {
        key.name = name;
        key.text = (*name == "space").then_some(" ");
    } else if rest.len() != 1 {
        return Err(Failure::usage(format!(
            "Unknown key {name:?}. Use one character or {}, with ctrl-, alt-, shift- or super- before it.",
            NAMES.join(", ")
        )));
    } else if let Some(text) = find(UPPER) {
        key.shift = true;
        key.name = find_lower(TYPED, text);
        key.text = Some(text);
    } else if let Some(text) = find(TYPED) {
        key.name = text;
        key.text = Some(text);
        if key.shift && text.as_bytes()[0].is_ascii_lowercase() {
            let i = (text.as_bytes()[0] - b'a') as usize;
            key.text = Some(&UPPER[i..=i]);
        }
    } else {
        return Err(Failure::usage(format!(
            "Use terminal send for the text {name:?}."
        )));
    }
    Ok(key)
}

fn find_lower(typed: &'static str, upper: &str) -> &'static str {
    let lower = upper.to_ascii_lowercase();
    let i = typed.find(&lower).unwrap_or_default();
    &typed[i..=i]
}

/// What the desktop sends for a press of this key.
fn press(key: Key, modes: Modes) -> Option<Vec<u8>> {
    let mut data = key
        .enhanced(modes, Event::Press)
        .or_else(|| key.plain(modes))
        .or_else(|| {
            let text = key.text.filter(|_| !key.control && !key.platform)?;
            Some(text.as_bytes().to_vec())
        })?;
    data.extend(key.enhanced(modes, Event::Release).unwrap_or_default());
    Some(data)
}

impl Typed<'_> {
    fn encode(&self, modes: Modes, bracketed: bool) -> Result<Vec<u8>, Failure> {
        let data = match self {
            Self::Text(text, enter) => {
                let mut data = if text.is_empty() {
                    vec![]
                } else {
                    input::paste(text, bracketed).map_err(|e| {
                        Failure::new(Code::Failed, if text.contains(['\n', '\t']) && !bracketed {
                            "The program does not accept several lines or tabs as a paste. Send one line at a time."
                        } else {
                            e
                        })
                    })?
                };
                if *enter {
                    data.extend(press(key("enter")?, modes).unwrap_or_default());
                }
                data
            }
            Self::Keys(names, repeat) => {
                let mut data = Vec::new();
                for name in *names {
                    data.extend(press(key(name)?, modes).ok_or_else(|| {
                        Failure::usage(format!("Terminals have no code for the key {name:?}."))
                    })?);
                }
                if data.len() * usize::from(*repeat) > MAX_INPUT {
                    return Err(Failure::usage("Send fewer keys at once."));
                }
                data.repeat((*repeat).into())
            }
        };
        if data.is_empty() {
            return Err(Failure::usage("Expected some text."));
        }
        if data.len() > MAX_INPUT {
            return Err(Failure::usage(
                "Send at most 128 KiB at once. Use a file for longer text.",
            ));
        }
        Ok(data)
    }
}

/// How much to return.
struct Limit {
    lines: usize,
    /// Keep the last lines instead of the first.
    tail: bool,
}

/// Collect the lines of a range. `gap` says that the caller missed rows.
fn collect(session: u64, vt: &mut View, mut range: Range, limit: Limit, gap: bool) -> Output {
    let place = vt.place();
    if range.from.0 < place.first {
        range.from = (place.first, 0);
    }
    let wanted = range.from.0;
    if limit.tail {
        let end = range.to.0 + u64::from(range.to.1 > 0);
        let start = if range.wrapped {
            end.saturating_sub(limit.lines as u64)
        } else {
            vt.back(end.min(place.bottom + 1), limit.lines, range.from.0)
        };
        if start > range.from.0 {
            range.from = (start, 0);
        }
    }
    let mut kept: VecDeque<Text> = VecDeque::new();
    let (mut bytes, mut more) = (0, false);
    vt.lines(range, |line| {
        if !limit.tail && !kept.is_empty() && kept.len() >= limit.lines
            || !limit.tail && !kept.is_empty() && bytes + line.text.len() > MAX_OUTPUT
        {
            more = true;
            return false;
        }
        bytes += line.text.len() + 1;
        kept.push_back(line);
        while limit.tail && bytes > MAX_OUTPUT && kept.len() > 1 {
            bytes -= kept.pop_front().map_or(0, |line| line.text.len() + 1);
        }
        true
    });
    let first = kept.front().map(|line| line.first);
    let last = kept.back().map(|line| line.last);
    // The line with the cursor can grow, so the next answer repeats it.
    let position = if more || range.to.0 <= place.line {
        last.unwrap_or(wanted - 1)
    } else {
        (place.line - 1).max(wanted - 1)
    };
    let mut text = String::with_capacity(bytes);
    for line in &kept {
        if line.first != first.unwrap_or_default() {
            text.push('\n');
        }
        text.push_str(&line.text);
    }
    Output {
        session,
        text,
        first,
        last,
        position: vt.give(position),
        earlier: limit.tail && first.is_some_and(|first| first > wanted),
        more,
        gap,
    }
}

impl Ended {
    /// The output of a command, by its marks or everything after `position`.
    fn output(&self, id: u64, session: &Session, position: u64, lines: Option<usize>) -> Output {
        let read = |vt: &mut View| {
            let (from, to, gap) = match self.output {
                _ if self.lost => {
                    let here = (vt.place().line, 0);
                    (here, here, true)
                }
                Some((from, to)) if from.0 != 0 && to.0 != 0 => {
                    (from, to, from.0 < vt.place().first)
                }
                lost => {
                    let (row, gap) = vt.after(position);
                    let place = vt.place();
                    // The new prompt is not output.
                    let to = if self.source == "session" {
                        (place.last + 1, 0)
                    } else {
                        (place.line, 0)
                    };
                    ((vt.next_line(row), 0), to, gap || lost.is_some())
                }
            };
            let range = Range {
                from,
                to,
                wrapped: false,
                ansi: false,
                prompt: false,
            };
            let limit = Limit {
                lines: lines.unwrap_or(LINES),
                tail: true,
            };
            collect(id, vt, range, limit, gap)
        };
        session.text(read).unwrap_or_else(|_| Output {
            session: id,
            text: String::new(),
            first: None,
            last: None,
            position: 0,
            earlier: false,
            more: false,
            gap: true,
        })
    }
}

impl Session {
    fn before(&self) -> Before {
        self.text(|vt| Before {
            position: vt.place().line,
            counts: vt.counts(),
            marked: vt.runs_command().is_some(),
            edits: !self.collects_lines(),
        })
        .unwrap_or_default()
    }

    /// The position before everything on the screen.
    fn above(&self) -> u64 {
        self.text(|vt| {
            let row = vt.line_start(vt.place().top) - 1;
            vt.give(row)
        })
        .unwrap_or(0)
    }

    /// The program that a signal would reach if this one is in the foreground.
    fn signal_target(
        &self,
        signal: Signal,
        foreground: Option<Foreground>,
    ) -> Result<Foreground, Failure> {
        let failed = |text| Err(Failure::new(Code::Failed, text));
        if self.idle_shell(foreground.as_ref()) {
            return failed("Only the shell runs here. End it with terminal close.");
        }
        let target = foreground
            .filter(|f| f.group > 1 && i32::try_from(f.group).is_ok())
            .ok_or_else(|| Failure::missing("No program is in the foreground."))?;
        // On Windows the foreground is a shell only if the list of processes had
        // none below it. Do not look for them again: a program that started
        // since then would make the shell look like a program to end.
        #[cfg(windows)]
        let shell = process::stays_after_commands(target.group, &target.program);
        #[cfg(unix)]
        let shell = target.group == self.pid
            && process::is_interactive_shell(target.group, &target.program);
        if shell && !matches!(signal, Signal::Interrupt | Signal::Continue) {
            return failed(
                "The shell itself runs this command. Send interrupt, or end the shell with terminal close --force.",
            );
        }
        Ok(target)
    }

    #[cfg(unix)]
    fn signal(&self, signal: Signal, target: &Foreground) -> io::Result<()> {
        let signal = match signal {
            Signal::Interrupt => libc::SIGINT,
            Signal::Quit => libc::SIGQUIT,
            Signal::Terminate => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
            Signal::Hangup => libc::SIGHUP,
            Signal::Stop => libc::SIGSTOP,
            Signal::Continue => libc::SIGCONT,
        };
        // SAFETY: kill has no memory effects. The kernel just told us
        // that this group is in the foreground of our terminal.
        if unsafe { libc::kill(-(target.group as i32), signal) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Windows knows only Ctrl+C and the end of a program with what it started.
    #[cfg(windows)]
    fn signal(&self, signal: Signal, target: &Foreground) -> io::Result<()> {
        match signal {
            Signal::Interrupt => self.input(b"\x03".to_vec(), None, None),
            Signal::Terminate | Signal::Kill => process::kill_tree(target.group, &target.program),
            _ => Err(io::Error::other(
                "Windows has no such signal. Use int, term or kill.",
            )),
        }
    }

    /// Whether the shell seems to wait for a command. Without marks a command of
    /// a shell on Windows looks the same, so never end a terminal because of this.
    fn at_prompt(&self, foreground: Option<&Foreground>) -> bool {
        let busy = self.updating()
            || self.reads_line()
            || self
                .text(|vt| vt.runs_command())
                .is_ok_and(|runs| runs == Some(true));
        !busy && self.only_shell(foreground)
    }

    /// The command that runs now or, after `position`, one that started since.
    fn running(&self, position: Option<u64>) -> Result<Running, Failure> {
        let marked = self.text(|vt| {
            let runs = vt.runs_command()?;
            let (begun, ended) = vt.counts();
            let known = position.map(|position| vt.after(position).0);
            // One that started or ended since then, or the one that runs.
            let command = vt.commands().find(|command| match (command.end, known) {
                (None, _) => true,
                (Some(end), Some(row)) => end.0 > row,
                (Some(_), None) => false,
            });
            Some(match command {
                Some(command) => Some(Running::Marked(command.number, ended)),
                None => (runs || known.is_some()).then_some(Running::Marked(begun + 1, ended)),
            })
        });
        match marked.unwrap_or(None) {
            Some(running) => running,
            None if position.is_none() && self.at_prompt(self.foreground().as_ref()) => None,
            None => Some(Running::Process(position.unwrap_or(0), false)),
        }
        .ok_or_else(|| {
            Failure::new(
                Code::Failed,
                "No command runs in this terminal. Pass --after with the position of the answer that started it.",
            )
        })
    }

    /// Whether the command ended. The terminal was quiet for this many looks.
    fn ended(&self, running: Running, looks: u32) -> Option<Ended> {
        match running {
            Running::Marked(number, before) => self
                .text(|vt| {
                    if let Some(command) = vt.commands().find(|c| c.number == number) {
                        return command.end.map(|end| Ended {
                            source: "shell",
                            exit: command.exit,
                            output: Some((command.start, end)),
                            lost: command.lost,
                        });
                    }
                    // Some shells report only the end. With several ends, the
                    // last code belongs to another command.
                    let (begun, ended) = vt.counts();
                    (begun >= number || ended > before).then(|| Ended {
                        source: "shell",
                        exit: vt
                            .last_exit()
                            .filter(|_| begun < number && ended == before + 1),
                        output: None,
                        lost: false,
                    })
                })
                .ok()?,
            Running::Process(row, edits) => {
                let (moved, prompt) = self
                    .text(|vt| vt.place())
                    .map_or((true, true), |at| (at.line != row, at.cursor.1 != 0));
                // A shell on Windows runs many commands itself. Until one
                // writes something, only the missing prompt tells that it runs.
                let settled = looks >= LOOKS || looks > 0 && (prompt || !cfg!(windows));
                let reads = edits && self.collects_lines();
                (settled && moved && !reads && self.at_prompt(self.foreground().as_ref()))
                    .then_some(Ended {
                        source: "process",
                        exit: None,
                        output: None,
                        lost: false,
                    })
            }
        }
    }

    /// Look at the lines after `seen` for the pattern. Moves `seen` behind the
    /// rows that cannot change any more.
    fn find(
        &self,
        seen: &Cell<u64>,
        pattern: &Regex,
    ) -> Result<(Option<(u64, String)>, bool), Failure> {
        Ok(self.text(|vt| {
            let (row, gap) = vt.after(seen.get());
            let place = vt.place();
            let mut found = None;
            let range = Range {
                from: (vt.next_line(row), 0),
                to: (place.last + 1, 0),
                wrapped: false,
                ansi: false,
                prompt: true,
            };
            vt.lines(range, |line| {
                let text = line.text.trim_end_matches(' ');
                if pattern.is_match(text) || pattern.is_match(&line.text) {
                    found = Some((line.first, text.to_owned()));
                    return false;
                }
                true
            });
            if let Some((first, text)) = found {
                // Behind this row the search skips the rest of the line.
                seen.set(first);
                return (Some((first, text)), gap);
            }
            // A full-screen program changes every row in place.
            if !place.alternate {
                seen.set(row.max(vt.line_start(place.top) - 1));
            }
            (None, gap)
        })?)
    }

    /// The screen that gets input, unless an agent on it waits for a person. It
    /// can have asked since `permit`. Logs and rules are read off this thread, so
    /// look again if anything changed meanwhile. The log stays locked while the
    /// caller has the file. Until it has written, the caller must not wait.
    async fn unasked(&self) -> Result<(Rc<Frame>, Option<File>), Failure> {
        for _ in 0..LOOKS {
            self.whole_for_input(3).await?;
            let frame = self
                .poll(u64::MAX, 0)
                .await?
                .ok_or_else(|| io::Error::other("No screen."))?;
            let job = activity::job(0, self, Some(true));
            match job.known() {
                Some(true) => return Err(Failure::denied(WAITS)),
                Some(false) => return Ok((frame, None)),
                None => {}
            }
            let seen = (self.revision(), self.foreground());
            let job = tokio::task::spawn_blocking(move || job.waits());
            let (waits, log) = job.await.map_err(io::Error::from)??;
            if waits {
                return Err(Failure::denied(WAITS));
            }
            if self.updating() || seen != (self.revision(), self.foreground()) {
                continue;
            }
            let Some(log) = log else {
                return Ok((frame, None));
            };
            let events = self.events.borrow();
            if let Some(file) = events.as_ref().and_then(|events| events.lock_current(log)) {
                return Ok((frame, Some(file)));
            }
        }
        Err(Failure::new(
            Code::Failed,
            "This terminal keeps changing. Nothing was sent. Try again.",
        ))
    }

    /// Never write where the user does not expect it. Returns the program if the
    /// guard needs it. Another one can be in the foreground a moment later.
    fn admit(&self, guard: Guard) -> Result<Option<Foreground>, Failure> {
        let failed = |text: String| Err(Failure::new(Code::Failed, text));
        if self.exit.borrow().is_some() {
            return Err(Failure::missing("The program in this terminal has ended."));
        }
        if !guard.shared && self.controlled_elsewhere() {
            return Err(Failure::denied(
                "A client on another device controls this terminal. Add --shared if the user wants input from both.",
            ));
        }
        if guard.program.is_none() && !guard.prompt {
            return Ok(None);
        }
        let foreground = self.foreground();
        if let Some(name) = guard.program {
            let now = foreground.as_ref().map(|f| f.program.as_str());
            // This looks at the foreground again.
            let agent = || activity::summary(0, self).agent.as_deref() == Some(name);
            if now != Some(name) && !(agent() && self.foreground() == foreground) {
                return failed(format!(
                    "{} is in the foreground, not {name}. Nothing was sent.",
                    now.unwrap_or("Another program")
                ));
            }
        }
        if guard.prompt {
            let (runs, typed, counts) = self
                .text(|vt| (vt.runs_command(), vt.typed(), vt.counts()))
                .unwrap_or_default();
            if runs.unwrap_or_else(|| !self.at_prompt(foreground.as_ref())) {
                return failed(format!(
                    "No shell waits for a command. {} is in the foreground. Use terminal send for its input.",
                    foreground.map_or("Another program".into(), |f| f.program)
                ));
            }
            let busy = match self.ran.get() {
                Some(Ran::Counts(begun, ended)) => runs.is_some() && counts == (begun, ended),
                Some(Ran::Waits) => runs.is_none(),
                // `at_prompt` has looked at the line.
                Some(Ran::Edits) | None => false,
            };
            if busy {
                return failed(
                    "The shell still works on the command of another terminal run. Nothing was sent. Try again.".into(),
                );
            }
            if typed {
                return failed(
                    "Unfinished text stands at the prompt. Clear it with terminal key ctrl-u or finish it.".into(),
                );
            }
        }
        Ok(foreground)
    }
}

impl Server {
    /// Write to a terminal. Check everything again right before that, because
    /// the caller can have waited. Nothing here retries.
    pub async fn write(
        &self,
        order: &Order,
        id: u64,
        typed: Typed<'_>,
        guard: Guard<'_>,
    ) -> Result<Before, Failure> {
        // An error in the arguments must not depend on the terminal.
        if let Typed::Keys(names, _) = typed {
            for name in names {
                key(name)?;
            }
        }
        let caller = self.permit(order, Level::Input, Some(id)).await?;
        let session = self.find_session(id)?;
        if session
            .events
            .borrow()
            .as_ref()
            .is_some_and(|events| events.reader.starts_with("acp:"))
        {
            return Err(Failure::denied(
                "This terminal shows a Chat without a terminal program. Use gladterm agent.",
            ));
        }
        let (frame, _log) = session.unasked().await?;
        // That can wait for output. Nothing after the checks may, or another
        // program could get the input.
        session.admit(guard)?;
        if !order.fits(id, &session) {
            return Err(Failure::denied(CHANGED));
        }
        let mode = |name| frame.modes.contains(&name);
        let modes = Modes {
            app_cursor: mode("app_cursor"),
            keyboard: frame.terminal.keyboard,
            modify_keys: frame.terminal.modify_keys,
        };
        let data = typed.encode(modes, mode("bracketed"))?;
        let before = session.before();
        // A paste first reads what the program has already written. If that changes
        // the screen, these checks no longer hold.
        let checked = crate::input::needs_brackets(&data).then(|| session.revision());
        session.input(data, checked, None)?;
        if guard.prompt {
            session.ran.set(Some(match before.marked {
                true => Ran::Counts(before.counts.0, before.counts.1),
                false => Ran::Waits,
            }));
        }
        self.questions.drives(&caller, Some(id), &order.call);
        // The one before includes the line of the cursor, see docs/cli.md.
        let _ = session.text(|vt| {
            vt.give(before.position.saturating_sub(1));
            vt.give(before.position)
        });
        Ok(before)
    }

    /// Wait for the first of several conditions, without polling. Text that
    /// came after `after` and before this call counts.
    pub async fn wait_until(&self, id: u64, until: &Until<'_>) -> Result<Met, Failure> {
        let session = self.find_session(id)?;
        if let Err(e) = session.settled().await {
            if until.end {
                return Ok(Met {
                    reason: Reason::End(None),
                    position: 0,
                    gap: false,
                });
            }
            return Err(e.into());
        }
        let start = until.after.unwrap_or_else(|| session.above());
        let seen = match session.text(|vt| vt.follow_position(start)) {
            Ok(seen) => seen,
            Err(e) if until.pattern.is_some() => return Err(e.into()),
            Err(_) => Rc::default(),
        };
        let mut gap = false;
        let mut quiet_since = Instant::now();
        let mut looks = 0;
        loop {
            let revision = session.revision();
            let mut met = None;
            // Judge only a whole screen, and no pause while output waits.
            let busy = session.behind();
            if let Some(pattern) = until.pattern.filter(|_| !busy) {
                let (found, lost) = session.find(&seen, pattern)?;
                gap |= lost;
                met = found.map(|(row, line)| Reason::Text { row, line });
            }
            if met.is_none() {
                met = until
                    .command
                    .filter(|_| !busy)
                    .and_then(|running| session.ended(running, looks))
                    .map(Reason::Command);
            }
            if met.is_none()
                && let Some(status) = session.exit.borrow().as_deref()
            {
                if until.end || until.command.is_some() || until.silence.is_some() {
                    met = Some(Reason::End(exit_code(status)));
                } else {
                    return Err(Failure::missing(
                        "The program ended before the text appeared.",
                    ));
                }
            }
            if met.is_none()
                && !busy
                && until
                    .silence
                    .is_some_and(|time| quiet_since.elapsed() >= time)
            {
                met = Some(Reason::Silence);
            }
            if let Some(reason) = met {
                let position = session.text(|vt| {
                    let position = match reason {
                        // The same match must not count again.
                        Reason::Text { .. } => seen.get(),
                        _ => (vt.place().line - 1).max(vt.after(start).0),
                    };
                    // The one before repeats a line that grows, see docs/cli.md.
                    vt.give(position.saturating_sub(1));
                    vt.give(position)
                });
                return Ok(Met {
                    reason,
                    position: position.unwrap_or(0),
                    gap,
                });
            }
            // The next output ends this pause.
            let pause = [
                until.silence.and_then(|time| quiet_since.checked_add(time)),
                (matches!(until.command, Some(Running::Process(..))) && looks < LOOKS)
                    .then(|| quiet_since + SETTLE * 2_u32.pow(looks)),
            ];
            let next = next_change(&session, revision);
            let change = match pause.into_iter().flatten().min().filter(|_| !busy) {
                Some(at) => tokio::select! {
                    change = next => Some(change),
                    _ = sleep_until(at.into()) => None,
                },
                None => Some(next.await),
            };
            match change {
                Some(Ok(_)) => {
                    quiet_since = Instant::now();
                    looks = 0;
                }
                // Closing a session ends it too.
                Some(Err(e)) if e.code == Code::Missing && until.end => {
                    return Ok(Met {
                        reason: Reason::End(None),
                        position: seen.get(),
                        gap,
                    });
                }
                Some(Err(e)) => return Err(e),
                None if quiet_since.elapsed() >= SETTLE => looks += 1,
                None => {}
            }
        }
    }

    /// Wait for a command and collect its output.
    async fn finish(
        &self,
        id: u64,
        before: Before,
        running: Option<Running>,
        lines: Option<usize>,
        limit: Option<Duration>,
    ) -> Result<Finished, Failure> {
        let until = Until {
            end: true,
            command: running,
            ..Default::default()
        };
        // The command has started, so this must not look like a wrong number.
        let gone = || {
            Failure::new(
                Code::Unknown,
                format!(
                    "Session {id} was closed before the result was known. The command may have run."
                ),
            )
        };
        let met = within(limit, self.wait_until(id, &until)).await;
        let met = met.map_err(|e| match e.code {
            Code::Timeout => Failure::new(
                Code::Timeout,
                format!(
                    "The time limit passed. The command still runs in session {id}. Continue with terminal wait --session {id} {} --after {}.",
                    if running.is_some() { "--command" } else { "--end" },
                    before.position
                ),
            ),
            Code::Missing => gone(),
            _ => e,
        })?;
        let session = self.find_session(id).map_err(|_| gone())?;
        let ended = match met.reason {
            Reason::Command(ended) => ended,
            Reason::End(exit) => Ended {
                source: "session",
                exit,
                output: None,
                lost: false,
            },
            Reason::Text { .. } | Reason::Silence => unreachable!("not asked for"),
        };
        Ok(Finished {
            session: id,
            exit_code: ended.exit,
            source: ended.source.into(),
            output: ended.output(id, &session, before.position, lines),
        })
    }

    /// A session whose screen shows all output that was read.
    async fn whole(&self, id: u64) -> Result<Rc<Session>, Failure> {
        let session = self.find_session(id)?;
        session.whole(3).await?;
        Ok(session)
    }

    /// Change something that only the controlling client may change.
    fn free(&self, id: u64, shared: bool) -> Result<Rc<Session>, Failure> {
        let session = self.find_session(id)?;
        if !shared && session.controlled_elsewhere() {
            return Err(Failure::denied(
                "A client on another device controls this terminal. Add --shared if the user wants this anyway.",
            ));
        }
        Ok(session)
    }

    pub(super) async fn terminal(
        &self,
        request: InService,
        order: &Order,
    ) -> Result<Value, Failure> {
        match request {
            InService::List {} => done(self.terminals().await?),
            InService::Get {} => done(self.details(order.session()?).await?),
            InService::Read {
                history,
                command,
                after,
                from,
                to,
                lines,
                wrapped,
                ansi,
                limit,
            } => {
                let id = order.session()?;
                let picked = [history, command, after.is_some(), from.is_some()];
                if picked.iter().filter(|set| **set).count() > 1 || to.is_some() && command {
                    return Err(Failure::usage(
                        "Choose one of --history, --command, --after and --from.",
                    ));
                }
                if lines == Some(0) || limit == Some(0) {
                    return Err(Failure::usage("Ask for at least one line."));
                }
                let session = self.whole(id).await?;
                done(session.text(|vt| {
                    let place = vt.place();
                    let mut gap = false;
                    let mut range = Range {
                        from: (place.first, 0),
                        to: (place.last + 1, 0),
                        wrapped,
                        ansi,
                        prompt: false,
                    };
                    if command {
                        let Some(command) = vt.commands().next_back() else {
                            return Err(Failure::new(
                                Code::Failed,
                                "The shell marked no command (OSC 133). Use --lines N or --after N.",
                            ));
                        };
                        if command.lost {
                            return Err(Failure::new(
                                Code::Failed,
                                "The width changed behind a full-screen program, so nobody knows where the output is. Use --lines N or --after N.",
                            ));
                        }
                        // A command that still runs ends at the cursor.
                        let end = command.end.unwrap_or(range.to);
                        gap = command.start.0 < place.first;
                        (range.from, range.to) = (command.start, end);
                    } else if let Some(position) = after {
                        let (row, lost) = if wrapped {
                            vt.next_row(position)
                        } else {
                            let (row, lost) = vt.after(position);
                            (vt.next_line(row), lost)
                        };
                        gap = lost;
                        range.from = (row, 0);
                    } else if let Some(row) = from {
                        gap = row < place.first;
                        range.from = (row, 0);
                    } else if !history && lines.is_none() && to.is_none() {
                        range.from = (place.top, 0);
                    }
                    if let Some(row) = to {
                        range.to = range.to.min((row.saturating_add(1), 0));
                    }
                    let tail = lines.is_some() || to.is_some() && from.is_none() && after.is_none();
                    let limit = Limit {
                        lines: lines.unwrap_or(usize::MAX).min(limit.unwrap_or(LINES)),
                        tail,
                    };
                    Ok(collect(id, vt, range, limit, gap))
                })??)
            }
            InService::Find {
                text,
                regex,
                ignore_case,
                after,
                limit,
            } => {
                let id = order.session()?;
                let pattern = pattern(&text, regex, ignore_case)?;
                let limit = limit.unwrap_or(MATCHES).max(1);
                done(self.whole(id).await?.text(|vt| {
                    let place = vt.place();
                    let row = after.map_or(0, |position| vt.after(position).0);
                    let mut found = Matches {
                        session: id,
                        matches: vec![],
                        more: false,
                        position: row,
                    };
                    let range = Range {
                        from: (vt.next_line(row), 0),
                        to: (place.last + 1, 0),
                        wrapped: false,
                        ansi: false,
                        prompt: false,
                    };
                    let mut bytes = 0;
                    vt.lines(range, |line| {
                        if !pattern.is_match(&line.text) {
                            return true;
                        }
                        bytes += line.text.len();
                        let full = found.matches.len() >= limit || bytes > MAX_OUTPUT;
                        if full && !found.matches.is_empty() {
                            found.more = true;
                            return false;
                        }
                        found.position = line.last;
                        found.matches.push(Match {
                            row: line.first,
                            line: line.text,
                        });
                        true
                    });
                    if !found.more {
                        found.position = (place.line - 1).max(row);
                    }
                    vt.give(found.position);
                    found
                })?)
            }
            InService::Send {
                text,
                enter,
                program,
                shared,
            } => {
                let guard = Guard {
                    program: program.as_deref(),
                    shared,
                    ..Guard::default()
                };
                self.sent(order, Typed::Text(&text, enter), guard).await
            }
            InService::Key {
                keys,
                repeat,
                program,
                shared,
            } => {
                let guard = Guard {
                    program: program.as_deref(),
                    shared,
                    ..Guard::default()
                };
                self.sent(order, Typed::Keys(&keys, repeat.unwrap_or(1)), guard)
                    .await
            }
            InService::Run {
                command,
                timeout,
                lines,
                shared,
            } => {
                let id = order.session()?;
                if command.trim().is_empty() {
                    return Err(Failure::usage("Expected a command."));
                }
                let limit = time_limit(timeout)?;
                let guard = Guard {
                    shared,
                    prompt: true,
                    ..Guard::default()
                };
                let before = self
                    .write(order, id, Typed::Text(&command, true), guard)
                    .await?;
                let _reserved = self
                    .find_session(id)
                    .map(|session| Reserved(Rc::downgrade(&session), before.edits));
                let running = if before.marked {
                    Running::Marked(before.counts.0 + 1, before.counts.1)
                } else {
                    Running::Process(before.position, before.edits)
                };
                done(self.finish(id, before, Some(running), lines, limit).await?)
            }
            InService::New {
                cwd,
                workspace,
                name,
                cols,
                rows,
                wait,
                timeout,
                lines,
                close,
                argv,
            } => {
                if wait && argv.is_empty() || !wait && (timeout.is_some() || close) {
                    return Err(Failure::usage(
                        "Use --wait with a program after --, and --timeout and --close only with --wait.",
                    ));
                }
                let limit = time_limit(timeout)?;
                let name = name.unwrap_or_default();
                check_name(&name)?;
                let cwd = cwd
                    .map(|path| PathBuf::from(path.0))
                    .or_else(|| process::directory(order.pid));
                let size = Size(cols.unwrap_or(80), rows.unwrap_or(24));
                let agent = order.caller.agent.clone();
                // Nobody gives up on this command, and a network folder can
                // take long to connect.
                let deadline = Instant::now() + Duration::from_secs(60);
                let (id, pid) = self
                    .spawn((argv, agent), cwd, workspace, (size, None), None, deadline)
                    .await?;
                if !name.is_empty() {
                    self.find_session(id)?.set_name(&name);
                }
                let mut started = Started {
                    session: id,
                    instance: self.instance.clone(),
                    pid,
                    finished: None,
                };
                if wait {
                    let before = Before::default();
                    started.finished = Some(self.finish(id, before, None, lines, limit).await?);
                    if close {
                        self.end(id)?;
                    }
                }
                done(started)
            }
            InService::Wait {
                text,
                regex,
                silence,
                command,
                end,
                after,
                timeout,
            } => {
                let id = order.session()?;
                let pattern = match (&text, &regex) {
                    (Some(_), Some(_)) => {
                        return Err(Failure::usage("Choose either --text or --regex."));
                    }
                    (Some(text), None) => Some(pattern(text, false, false)?),
                    (None, Some(regex)) => Some(self::pattern(regex, true, false)?),
                    (None, None) => None,
                };
                if pattern.is_none() && silence.is_none() && !command && !end {
                    return Err(Failure::usage(
                        "Choose --text, --regex, --silence, --command or --end.",
                    ));
                }
                let silence = silence
                    .map(Duration::try_from_secs_f64)
                    .transpose()
                    .map_err(|_| Failure::usage("Use zero or more seconds for --silence."))?;
                let limit = time_limit(timeout)?;
                let begin = Cell::new(after);
                let wait = async {
                    let session = self.find_session(id)?;
                    if session.settled().await.is_err() && (end || command) {
                        return Ok(Met {
                            reason: Reason::End(None),
                            position: 0,
                            gap: false,
                        });
                    }
                    let running = if command && session.exit.borrow().is_none() {
                        Some(session.running(after)?)
                    } else {
                        None
                    };
                    let after = after.unwrap_or_else(|| session.above());
                    begin.set(Some(after));
                    drop(session);
                    let until = Until {
                        after: Some(after),
                        pattern: pattern.as_ref(),
                        silence,
                        command: running,
                        end: end || command,
                    };
                    self.wait_until(id, &until).await
                };
                let met = within(limit, wait).await;
                let met = met.map_err(|e| match (e.code, begin.get()) {
                    (Code::Timeout, Some(after)) => Failure::new(
                        Code::Timeout,
                        format!("The time limit passed. Wait again with --after {after}."),
                    ),
                    _ => e,
                })?;
                let (reason, row, line, exit_code) = match met.reason {
                    Reason::Text { row, line } => ("text", Some(row), Some(line), None),
                    Reason::Silence => ("silence", None, None, None),
                    Reason::Command(ended) => ("command", None, None, ended.exit),
                    Reason::End(exit) => ("end", None, None, exit),
                };
                done(Waited {
                    session: id,
                    reason: reason.into(),
                    line,
                    row,
                    exit_code,
                    position: met.position,
                    gap: met.gap,
                })
            }
            InService::Clear { shared } => {
                self.free(order.session()?, shared)?.clear_scrollback()?;
                self.schedule_trim();
                done(Nothing)
            }
            InService::Reset { shared } => {
                self.free(order.session()?, shared)?.reset();
                done(Nothing)
            }
            InService::Scroll {
                to,
                by,
                row,
                shared,
            } => {
                if row.is_some() {
                    self.whole(order.session()?).await?;
                }
                let session = self.free(order.session()?, shared)?;
                let screen = i64::from(session.size().1);
                let by = by.map(i64::from);
                let delta = match (to, row) {
                    (Some(ScrollTo::Up), None) => by.unwrap_or(screen),
                    (Some(ScrollTo::Down), None) => -by.unwrap_or(screen),
                    (Some(ScrollTo::Start), None) if by.is_none() => i64::from(i32::MAX),
                    (Some(ScrollTo::End), None) if by.is_none() => i64::from(i32::MIN),
                    (None, Some(row)) if by.is_none() => session.text(|vt| {
                        let place = vt.place();
                        if !(place.first..=place.bottom).contains(&row) {
                            return Err(Failure::missing("This row is not in the history."));
                        }
                        Ok(place.top.saturating_sub(row) as i64 - vt.scrolled() as i64)
                    })??,
                    _ => {
                        return Err(Failure::usage(
                            "Use up or down with or without --by N, start, end, or --row N.",
                        ));
                    }
                };
                session.scroll(delta.clamp(i32::MIN.into(), i32::MAX.into()) as i32, None)?;
                done(Nothing)
            }
            InService::Resize { cols, rows } => {
                let session = self.find_session(order.session()?)?;
                if session.controlled() {
                    return Err(Failure::new(
                        Code::Failed,
                        "A window shows this terminal and decides about its size. Resize the pane.",
                    ));
                }
                session.resize(Size(cols, rows))?;
                done(Nothing)
            }
            InService::Rename { name, shared } => {
                let name = name.trim();
                check_name(name)?;
                self.free(order.session()?, shared)?.set_name(name);
                done(Nothing)
            }
            InService::Signal {
                signal,
                program,
                shared,
            } => {
                let id = order.session()?;
                // This can wait. A busy log of the agent must not hold up a signal.
                self.recognize(Some(id)).await;
                let session = self.free(id, shared)?;
                let guard = Guard {
                    program: program.as_deref(),
                    shared,
                    ..Guard::default()
                };
                // Windows has no signal for this, so it is typed.
                let _log = if cfg!(windows) && signal == Signal::Interrupt {
                    session.unasked().await?.1
                } else {
                    None
                };
                // The checks and the signal must not use an older list.
                #[cfg(windows)]
                process::look_again();
                let checked = session.admit(guard)?.or_else(|| session.foreground());
                let target = session.signal_target(signal, checked)?;
                if !order.fits(id, &session) {
                    return Err(Failure::denied(CHANGED));
                }
                session.signal(signal, &target)?;
                done(Nothing)
            }
            InService::Close { force, shared } => {
                let id = order.session()?;
                let session = self.free(id, shared)?;
                if !force
                    && session.exit.borrow().is_none()
                    && !session.idle_shell(session.foreground().as_ref())
                {
                    return Err(Failure::new(
                        Code::Failed,
                        if session.at_prompt(session.foreground().as_ref()) {
                            "This shell does not tell whether a command runs. Add --force to end it."
                        } else {
                            "A program runs in this terminal. Add --force to end it."
                        },
                    ));
                }
                self.end(id)?;
                done(Nothing)
            }
        }
    }

    async fn sent(
        &self,
        order: &Order,
        typed: Typed<'_>,
        guard: Guard<'_>,
    ) -> Result<Value, Failure> {
        let id = order.session()?;
        let before = self.write(order, id, typed, guard).await?;
        done(Sent {
            session: id,
            position: before.position,
        })
    }

    async fn details(&self, id: u64) -> Result<TerminalDetails, Failure> {
        self.recognize(Some(id)).await;
        let job = activity::job(id, &*self.find_session(id)?, Some(false));
        let summary = tokio::task::spawn_blocking(move || job.finish())
            .await
            .map_err(io::Error::from)?;
        let session = self.whole(id).await?;
        let Size(cols, rows) = session.size();
        let text = session
            .text(|vt| {
                (
                    vt.place(),
                    vt.scrolled(),
                    vt.runs_command(),
                    vt.last_exit(),
                    vt.reported_directory().map(str::to_owned),
                )
            })
            .ok();
        let place = text.as_ref().map(|text| text.0);
        let shell = text.as_ref().and_then(|text| text.2);
        let title = session.title();
        let current = match text.as_ref().and_then(|text| text.4.clone()) {
            Some(directory) => Some(directory),
            // The other facts matter too if this folder does not respond.
            None => session
                .inherited_directory(soon())
                .await
                .unwrap_or_default()
                .map(|directory| directory.to_string_lossy().into_owned()),
        };
        Ok(TerminalDetails {
            session: id,
            instance: self.instance.clone(),
            pid: summary.pid,
            program: summary.program,
            agent: summary.agent,
            state: state(summary.state)?,
            name: session.name.borrow().clone(),
            title: (!title.is_empty()).then_some(title),
            workspace: summary.workspace,
            controlled: summary.controlled,
            directory: summary.directory,
            current_directory: current,
            engine: session.engine.name().into(),
            cols,
            rows,
            cursor_row: place.map(|p| p.cursor.0),
            cursor_col: place.map(|p| p.cursor.1 + 1),
            first_row: place.map(|p| p.first),
            screen_row: place.map(|p| p.top),
            last_row: place.map(|p| p.last),
            scrolled: text.as_ref().map_or(0, |text| text.1),
            alternate: place.is_some_and(|p| p.alternate),
            shell: shell.map(|runs| if runs { "running" } else { "prompt" }.into()),
            last_exit_code: text.as_ref().and_then(|text| text.3),
            ended: session.exit.borrow().clone(),
        })
    }

    async fn terminals(&self) -> io::Result<TerminalList> {
        let sessions = self.summaries(None).await?;
        let terminals = sessions
            .into_iter()
            .map(|summary| {
                // It can have closed meanwhile.
                let session = self.session(summary.id).ok();
                Ok(TerminalInfo {
                    session: summary.id,
                    program: summary.program,
                    agent: summary.agent,
                    state: state(summary.state)?,
                    controlled: summary.controlled,
                    directory: summary.directory,
                    name: session.as_ref().and_then(|s| s.name.borrow().clone()),
                    title: session.map(|s| s.title()).filter(|title| !title.is_empty()),
                })
            })
            .collect::<io::Result<_>>()?;
        Ok(TerminalList {
            instance: self.instance.clone(),
            terminals,
        })
    }
}

fn state(state: crate::overview::State) -> io::Result<String> {
    Ok(serde_json::from_value(serde_json::to_value(state)?)?)
}

fn check_name(name: &str) -> Result<(), Failure> {
    if name.is_empty() || valid_label(name) {
        Ok(())
    } else {
        Err(Failure::usage(
            "Use a name of 1–128 bytes without control characters.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The terminal changes between the permission and the last checks.
    #[cfg(unix)]
    #[tokio::test]
    async fn nothing_is_typed_once_a_program_asks() {
        let script =
            r"read -r _; printf '\033]7501;id=a:state=blocked:kind=permission\033\\asks'; exec cat";
        let argv = ["/bin/sh", "-c", script].map(str::to_owned).to_vec();
        let test = async {
            let launch = (std::path::Path::new("/nonexistent"), "test");
            let engine = crate::Engine::default();
            let command = crate::startup::command(&argv).unwrap();
            let program = (&argv[..], command);
            let s = Session::start(Size(80, 24), program, None, None, engine, None, launch);
            let s = s.unwrap();
            s.unasked().await.unwrap();
            s.input(b"\n".to_vec(), None, None).unwrap();
            while !s.look().is_some_and(|look| look.text.contains("asks")) {
                s.next_change(s.revision()).await.unwrap();
            }
            let refused = s.unasked().await.unwrap_err();
            assert_eq!((refused.code, &*refused.message), (Code::Denied, WAITS));
            // A signal types nothing, so it can still end the program.
            s.admit(Guard::default()).unwrap();
            s.close();
        };
        let limit = Duration::from_secs(20);
        let test = tokio::time::timeout(limit, test);
        tokio::task::LocalSet::new().run_until(test).await.unwrap();
    }

    /// Somebody writes the log of an agent when input for it arrives.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_busy_log_holds_up_only_its_own_input() {
        use std::io::Write;
        let argv = ["/bin/sh", "-c", "exec cat"].map(str::to_owned).to_vec();
        let test = async {
            let launch = (std::path::Path::new("/nonexistent"), "test");
            let folder = tempfile::tempdir().unwrap();
            let feed = Some((folder.path(), "claude".to_owned()));
            let engine = crate::Engine::default();
            let command = crate::startup::command(&argv).unwrap();
            let program = (&argv[..], command);
            let s = Session::start(Size(80, 24), program, None, None, engine, feed, launch);
            let s = s.unwrap();
            let path = s
                .events
                .borrow()
                .as_ref()
                .unwrap()
                .dir
                .path()
                .join("events.jsonl");
            let mut log = File::options().append(true).open(path).unwrap();
            writeln!(log, r#"{{"event":"ready"}}"#).unwrap();
            // Whoever has the file also keeps the next record out.
            let (_, held) = s.unasked().await.unwrap();
            assert!(log.try_lock().is_err());
            drop(held);

            log.lock().unwrap();
            let mut waiting = std::pin::pin!(s.unasked());
            // Other work on this thread goes on, and the old state is no answer.
            let pause = Duration::from_millis(100);
            assert!(tokio::time::timeout(pause, &mut waiting).await.is_err());
            writeln!(log, r#"{{"event":"permission","data":1}}"#).unwrap();
            log.unlock().unwrap();
            let refused = waiting.await.unwrap_err();
            assert_eq!((refused.code, &*refused.message), (Code::Denied, WAITS));

            // After the answer nothing stands in the way.
            writeln!(log, r#"{{"event":"resolved","data":1}}"#).unwrap();
            assert!(s.unasked().await.is_ok());
            // A log that stays busy says nothing about the agent.
            log.lock().unwrap();
            let refused = s.unasked().await.unwrap_err();
            assert!(refused.message.contains("busy"), "{}", refused.message);
            s.close();
        };
        let limit = Duration::from_secs(20);
        let test = tokio::time::timeout(limit, test);
        tokio::task::LocalSet::new().run_until(test).await.unwrap();
    }

    /// The program can end while the command is on its way.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_approval_never_reaches_another_program() {
        use crate::commands::Asked;
        use gladterm_control::{
            commands,
            permission::{Caller, Question},
        };
        let argv = ["/bin/sleep", "60"].map(str::to_owned);
        let test = async {
            let server = Server::default();
            let command = crate::startup::command(&argv).unwrap();
            let launch = (std::path::Path::new("/nonexistent"), "test");
            let engine = crate::Engine::default();
            let program = (&argv[..], command);
            let s = Session::start(Size(80, 24), program, None, None, engine, None, launch);
            let s = s.unwrap();
            server.sessions.borrow_mut().insert(1, s.clone());
            let mut now = s.receiver();
            while now.foreground().is_none_or(|f| f.program != "sleep") {
                tokio::time::sleep(Duration::from_millis(20)).await;
                now = s.receiver();
            }
            let call = commands::Call::new(commands::find("terminal signal").unwrap());
            let asked = |receiver: &crate::session::Receiver| Asked {
                question: Question {
                    caller: Caller::default(),
                    call: call.clone(),
                    level: Level::Manage,
                    session: Some(1),
                },
                receiver: Some(receiver.clone()),
            };
            let other = crate::session::Receiver::default();
            let signal = async |receiver| {
                let order = Order {
                    pid: std::process::id(),
                    call: call.clone(),
                    caller: Caller::default(),
                    approved: vec![asked(receiver)],
                    target: Some(1),
                };
                let request = InService::Signal {
                    signal: Signal::Kill,
                    program: None,
                    shared: false,
                };
                server.terminal(request, &order).await
            };
            assert_eq!(signal(&other).await.unwrap_err().message, CHANGED);
            assert!(s.exit.borrow().is_none());

            // An older window does not say which of two questions it means.
            let questions = &server.questions;
            let agreed = || questions.agreed(&asked(&now).question, Some(&now));
            questions.open(asked(&other));
            questions.open(asked(&now));
            assert_eq!((agreed(), agreed()), (Some(false), None));
            questions.open(asked(&now));
            assert_eq!((agreed(), agreed()), (Some(true), None));
            // Two equal commands at the same time have an answer each.
            questions.open(asked(&now));
            questions.open(asked(&now));
            assert_eq!(
                (agreed(), agreed(), agreed()),
                (Some(true), Some(true), None)
            );

            signal(&now).await.unwrap();
            while s.exit.borrow().is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let test = tokio::time::timeout(Duration::from_secs(20), test);
        tokio::task::LocalSet::new().run_until(test).await.unwrap();
    }

    /// An agent has permission to start the same program through a window.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_terminal_of_the_user_never_counts_as_one_of_an_agent() {
        use gladterm_control::{commands, permission::Caller};
        let test = async {
            let server = Server::default();
            let argv = vec!["/bin/cat".to_owned()];
            let spec = commands::find("terminal new").unwrap();
            let mut call = commands::Call::new(spec);
            call.args.insert("argv".into(), argv.clone().into());
            let agent = Caller {
                session: Some(9),
                agent: Some("claude".into()),
            };
            server.questions.drives(&agent, None, &call);
            let start = async |caller| {
                let order = Order {
                    pid: std::process::id(),
                    call: call.clone(),
                    caller,
                    approved: vec![],
                    target: None,
                };
                let request = InService::New {
                    cwd: None,
                    workspace: None,
                    name: None,
                    cols: None,
                    rows: None,
                    wait: false,
                    timeout: None,
                    lines: None,
                    close: false,
                    argv: argv.clone(),
                };
                let reply = server.terminal(request, &order).await.unwrap();
                let id = reply["session"].as_u64().unwrap();
                let driver = server.questions.driver(id);
                server.end(id).unwrap();
                driver
            };
            assert_eq!(start(Caller::default()).await, None);
            assert_eq!(start(agent.clone()).await.as_deref(), Some("claude"));
            let starter = server.questions.starter(&argv);
            assert_eq!(starter.as_deref(), Some("claude"));
        };
        let test = tokio::time::timeout(Duration::from_secs(20), test);
        tokio::task::LocalSet::new().run_until(test).await.unwrap();
    }

    /// The list of processes is from before the program in the foreground.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_signal_reaches_a_new_program_and_never_its_shell() {
        let argv = ["cmd.exe", "/d", "/k", "rem"].map(str::to_owned);
        let test = async {
            let server = Server::default();
            let command = crate::startup::command(&argv).unwrap();
            let launch = (std::path::Path::new("/nonexistent"), "test");
            let engine = crate::Engine::default();
            let program = (&argv[..], command);
            let s = Session::start(Size(80, 24), program, None, None, engine, None, launch);
            let s = s.unwrap();
            server.sessions.borrow_mut().insert(1, s.clone());
            let spec = gladterm_control::commands::find("terminal signal").unwrap();
            let order = Order {
                pid: std::process::id(),
                call: gladterm_control::commands::Call::new(spec),
                caller: Default::default(),
                approved: vec![],
                target: Some(1),
            };
            let end = |program: &str| {
                let request = InService::Signal {
                    signal: Signal::Terminate,
                    program: Some(program.into()),
                    shared: false,
                };
                server.terminal(request, &order)
            };
            process::keep_list();
            s.input(b"ping -n 60 127.0.0.1\r".to_vec(), None, None)
                .unwrap();
            let ping = loop {
                if let Some([ping]) = process::started_by(s.pid).as_deref() {
                    break *ping;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            };
            // The old list knows only the shell, which stays.
            assert!(end("cmd").await.is_err());
            process::keep_list();
            end("ping").await.unwrap();
            while process::executable(ping).is_some() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(end("cmd").await.is_err());
            assert!(process::executable(s.pid).is_some());
            s.close();
        };
        let test = tokio::time::timeout(Duration::from_secs(30), test);
        tokio::task::LocalSet::new().run_until(test).await.unwrap();
    }

    fn bytes(names: &[&str], modes: Modes) -> String {
        let names: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
        let data = Typed::Keys(&names, 1).encode(modes, false).unwrap();
        String::from_utf8(data).unwrap()
    }

    #[test]
    fn keys_reach_the_program_as_from_the_desktop() {
        let plain = Modes::default();
        for (name, expected) in [
            ("enter", "\r"),
            ("Escape", "\x1b"),
            ("ctrl-c", "\x03"),
            ("alt-x", "\x1bx"),
            ("alt-shift-x", "\x1bX"),
            ("shift-tab", "\x1b[Z"),
            ("up", "\x1b[A"),
            ("ctrl-left", "\x1b[1;5D"),
            ("f5", "\x1b[15~"),
            ("space", " "),
            ("a", "a"),
            ("A", "A"),
            ("-", "-"),
            ("alt--", "\x1b-"),
        ] {
            assert_eq!(bytes(&[name], plain), expected, "{name}");
        }
        let app = Modes {
            app_cursor: true,
            ..plain
        };
        assert_eq!(bytes(&["up", "home"], app), "\x1bOA\x1bOH");
        let kitty = |keyboard| Modes { keyboard, ..plain };
        assert_eq!(bytes(&["ctrl-c", "a"], kitty(1)), "\x1b[99;5ua");
        assert_eq!(bytes(&["shift-enter"], kitty(1)), "\x1b[13;2u");
        // A program that asks for key releases gets them.
        assert_eq!(bytes(&["escape"], kitty(3)), "\x1b[27u\x1b[27;1:3u");
        for wrong in ["", "ctrl-", "hyper-a", "enterr", "é", "ctrl-é"] {
            assert_eq!(key(wrong).unwrap_err().code, Code::Usage, "{wrong}");
        }
        let keys = ["super-a".to_owned()];
        assert!(Typed::Keys(&keys, 1).encode(plain, false).is_err());
    }

    #[test]
    fn text_is_a_paste_and_enter_is_separate() {
        let encode = |text, enter, bracketed| {
            Typed::Text(text, enter)
                .encode(Modes::default(), bracketed)
                .map(|data| String::from_utf8(data).unwrap())
        };
        assert_eq!(encode("ls", false, false).unwrap(), "ls");
        assert_eq!(encode("ls", true, false).unwrap(), "ls\r");
        assert_eq!(
            encode("a\r\nb", true, true).unwrap(),
            "\x1b[200~a\nb\x1b[201~\r"
        );
        assert_eq!(encode("", true, true).unwrap(), "\r");
        // Without bracketed paste a line break would already run the line.
        assert!(encode("a\nb", false, false).is_err());
        assert!(encode("a\x1b[201~b", false, true).is_err());
        assert!(encode("", false, true).is_err());
    }

    #[test]
    fn patterns_are_literal_unless_asked() {
        let found =
            |text, regex, ignore, line: &str| pattern(text, regex, ignore).unwrap().is_match(line);
        assert!(found("a.b (c)", false, false, "x a.b (c)"));
        assert!(!found("a.b", false, false, "axb"));
        assert!(found("a.b", true, false, "axb"));
        assert!(found("DONE", false, true, "done 100%"));
        assert_eq!(pattern("(", true, false).unwrap_err().code, Code::Usage);
        assert!(pattern("", false, false).is_err());
    }

    #[test]
    fn only_a_reported_status_is_an_exit_code() {
        assert_eq!(exit_code("exit status: 3"), Some(3));
        assert_eq!(exit_code("signal: 9 (SIGKILL)"), None);
        assert_eq!(
            exit_code("session leader exited; output drain timed out"),
            None
        );
    }

    /// A service with this program as session 1.
    #[cfg(unix)]
    fn serve(argv: &[&str]) -> (Server, Rc<Session>) {
        let argv: Vec<_> = argv.iter().map(|arg| (*arg).to_owned()).collect();
        let command = crate::startup::command(&argv).unwrap();
        let program = (&argv[..], command);
        let server = Server::default();
        let launch = (std::path::Path::new("/nonexistent"), "test");
        let engine = crate::Engine::default();
        let s = Session::start(Size(80, 24), program, None, None, engine, None, launch);
        let s = s.unwrap();
        server.sessions.borrow_mut().insert(1, s.clone());
        (server, s)
    }

    #[cfg(unix)]
    async fn type_x(server: &Server, prompt: bool) -> Result<Before, Failure> {
        let spec = gladterm_control::commands::find("terminal send").unwrap();
        let order = Order {
            pid: std::process::id(),
            call: gladterm_control::commands::Call::new(spec),
            caller: Default::default(),
            approved: vec![],
            target: Some(1),
        };
        let guard = Guard {
            prompt,
            ..Guard::default()
        };
        server.write(&order, 1, Typed::Text("x", true), guard).await
    }

    #[cfg(unix)]
    async fn within_time(test: impl Future<Output = ()>) {
        let test = tokio::time::timeout(Duration::from_secs(20), test);
        tokio::task::LocalSet::new().run_until(test).await.unwrap();
    }

    /// A program can hold back its question in a synchronized update.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_question_in_an_open_update_gets_no_input() {
        let script = r"stty -echo; read -r _; printf '\033[?2026h\033]7501;id=a:state=blocked:kind=permission\033\\question'; read -r x; echo got-$x; exec cat";
        within_time(async {
            let (server, s) = serve(&["/bin/sh", "-c", script]);
            s.input(b"\n".to_vec(), None, None).unwrap();
            while s.whole_for_input(0).await.is_ok() {
                s.next_change(s.revision()).await.unwrap();
            }
            let refused = type_x(&server, false).await.err().unwrap();
            assert_eq!((refused.code, &*refused.message), (Code::Denied, WAITS));
            assert!(s.look().unwrap().text.contains("question"));
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(!s.look().unwrap().text.contains("got"));
            s.close();
        })
        .await;
    }

    /// The user can allow to close a terminal whose program has ended.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_ended_session_stays_the_same_receiver() {
        within_time(async {
            let (_, s) = serve(&["/bin/cat"]);
            let runs = s.receiver();
            s.input(b"\x04".to_vec(), None, None).unwrap();
            while s.exit.borrow().is_none() {
                s.next_change(s.revision()).await.unwrap();
            }
            assert!(s.receiver().is(&s.receiver()));
            assert!(!runs.is(&s.receiver()));
            s.close();
        })
        .await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_match_in_several_rows_does_not_count_again() {
        let script = "stty -echo; printf '%0200d' 7; exec cat";
        within_time(async {
            let (server, s) = serve(&["/bin/sh", "-c", script]);
            let pattern = Regex::new("07").unwrap();
            let mut until = Until {
                pattern: Some(&pattern),
                ..Default::default()
            };
            let met = server.wait_until(1, &until).await.unwrap();
            until.after = Some(met.position);
            let again = server.wait_until(1, &until);
            let again = tokio::time::timeout(Duration::from_millis(500), again).await;
            assert!(again.is_err());
            // The one before still includes the line.
            until.after = Some(met.position - 1);
            assert!(server.wait_until(1, &until).await.is_ok());
            s.close();
        })
        .await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn drawing_the_prompt_does_not_start_a_command() {
        let script = r"stty -echo; printf '\033]133;A\007$ '; read -r _; printf '\033]133;B\007now'; exec sleep 60";
        within_time(async {
            let (server, s) = serve(&["/bin/sh", "-c", script]);
            while s.text(|vt| vt.place().cursor.1).unwrap_or(0) == 0 {
                s.next_change(s.revision()).await.unwrap();
            }
            type_x(&server, true).await.unwrap();
            while !s.look().unwrap().text.contains("now") {
                s.next_change(s.revision()).await.unwrap();
            }
            let refused = type_x(&server, true).await.err().unwrap();
            assert!(
                refused.message.contains("another terminal run"),
                "{refused}"
            );
            s.close();
        })
        .await;
    }

    /// Without job control the shell and its program share a process group.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_shell_and_its_program_are_different_receivers() {
        within_time(async {
            let (_, s) = serve(&["/bin/sh", "-i"]);
            let running = async |count| {
                loop {
                    let now = s.receiver();
                    if now.started_count() == Some(count) {
                        return now;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            let prompt = running(0).await;
            assert!(prompt.is(&s.receiver()));
            s.input(b"set +m; cat\n".to_vec(), None, None).unwrap();
            let cat = running(1).await;
            assert!(cat.is(&s.receiver()) && !prompt.is(&cat));
            s.input(b"\x04".to_vec(), None, None).unwrap();
            assert!(!cat.is(&running(0).await));
            s.input(b"cat\n".to_vec(), None, None).unwrap();
            assert!(!cat.is(&running(1).await), "another cat");
            s.input(b"\x04".to_vec(), None, None).unwrap();
            running(0).await;
            let line = b"printf '\\033]133;C\\007'; cat; cat\n".to_vec();
            s.input(line, None, None).unwrap();
            while s.text(|vt| vt.runs_command()).unwrap() != Some(true) {
                s.next_change(s.revision()).await.unwrap();
            }
            let cat = running(1).await;
            assert!(cat.is(&s.receiver()));
            s.input(b"\x04".to_vec(), None, None).unwrap();
            while cat.is(&s.receiver()) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(!cat.is(&running(1).await), "the next one with marks");
            let unknown = crate::session::Receiver::default();
            assert!(!unknown.is(&unknown));
            s.close();
        })
        .await;
    }
}
