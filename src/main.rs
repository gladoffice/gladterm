mod activity;
mod agents;
#[path = "../shared/chat_commands.rs"]
mod chat_commands;
#[cfg(all(test, feature = "ghostty"))]
#[path = "../research/replay/chunks.rs"]
mod chunks;
mod commands;
#[path = "../shared/event_log.rs"]
mod event_log;
#[cfg(unix)]
mod exit_watch;
#[cfg(feature = "ghostty")]
mod ghostty;
#[path = "../shared/input.rs"]
mod input;
#[cfg(windows)]
mod job;
#[path = "../shared/local_socket.rs"]
mod local_socket;
#[path = "../shared/overview.rs"]
mod overview;
mod process;
mod projects;
mod pty;
mod resume;
mod rules;
mod screen;
mod session;
#[path = "../shared/sixel.rs"]
mod sixel;
mod startup;
#[path = "../shared/terminal.rs"]
mod terminal;

use gladterm_control::{SocketFile, commands::Failure};
use local_socket::{UnixListener, UnixStream, peer_pid};
use screen::{Colors, Engine, Frame, Size};
use serde::Deserialize;
use serde_json::json;
use session::{Session, aside, soon, touch};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    task::{JoinSet, LocalSet},
    time::timeout,
};

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Inline {
        token: String,
        reader: String,
        cwd: String,
    },
    Spawn {
        instance: Option<String>,
        argv: Vec<String>,
        cwd: Option<PathBuf>,
        cwd_from: Option<u64>,
        workspace: Option<String>,
        cols: u16,
        rows: u16,
        events: Option<String>,
        #[serde(default)]
        colors: Option<Colors>,
        /// The choice in the settings of the window. The service ignores names
        /// that it does not know.
        engine: Option<String>,
    },
    List {
        #[serde(default)]
        agents: bool,
        /// Add the current folder of each program and its repository.
        #[serde(default)]
        folders: bool,
    },
    Rename {
        instance: String,
        id: u64,
        name: String,
    },
    Overview {
        /// Only this session. Every session by default.
        #[serde(default)]
        id: Option<u64>,
    },
    Explain {
        id: u64,
        #[serde(default)]
        screen: bool,
        /// Also say where the desktop finds the event log and the process.
        #[serde(default)]
        log: bool,
    },
    Programs,
    StopIdle,
    Watch {
        id: Option<u64>,
    },
    ChatCommands {
        instance: String,
        id: u64,
    },
    ChatEvents {
        instance: String,
        id: u64,
        after: u64,
    },
    ChatInput {
        instance: String,
        id: u64,
        expected: u64,
        target: session::Foreground,
        revision: event_log::Revision,
        data: Vec<u8>,
    },
    Claim {
        instance: Option<String>,
        id: u64,
        #[serde(default)]
        colors: Option<Colors>,
        /// Lets a view replace its own lost connection. Others send none.
        #[serde(default)]
        secret: Option<session::Secret>,
    },
    /// The window in control has new colors.
    Colors {
        id: u64,
        colors: Colors,
    },
    Foreground {
        id: u64,
        #[serde(default)]
        check_idle: bool,
    },
    Focus {
        id: u64,
        active: bool,
    },
    /// The user opened or removed a notification of a program.
    Notified {
        id: u64,
        number: u64,
        opened: bool,
    },
    Input {
        id: u64,
        target: Option<session::Foreground>,
        data: Vec<u8>,
        expected: Option<u64>,
        /// Press Ctrl+C for the program that reads now. Only an older service
        /// needs DATA for that.
        #[serde(default)]
        interrupt: bool,
    },
    Resize {
        id: u64,
        cols: u16,
        rows: u16,
    },
    Capture {
        instance: String,
        id: u64,
        seq: u64,
        start: usize,
    },
    Transcript {
        instance: String,
        id: u64,
    },
    ClearScrollback {
        id: u64,
    },
    TakeCopy {
        id: u64,
    },
    Scroll {
        id: u64,
        delta: i32,
        expected: Option<u64>,
    },
    Poll {
        instance: Option<String>,
        id: u64,
        after: u64,
        wait: u64,
        #[serde(default)]
        delta: bool,
        #[serde(default)]
        row_refs: bool,
        #[serde(default)]
        palette: bool,
        #[serde(default)]
        graphics: bool,
    },
    Close {
        id: u64,
        #[serde(default)]
        require_control: bool,
    },
    CloseRunning {
        id: u64,
        /// Only if nothing but a waiting shell would end.
        #[serde(default)]
        idle: bool,
        /// With `idle`, this program may run too: it asks for the end itself.
        #[serde(default)]
        caller: Option<u32>,
    },
    /// Every change of the sessions as JSON lines until the client leaves.
    Changes {
        /// Also look at every session once a second for the status of its agent.
        #[serde(default = "yes")]
        statuses: bool,
    },
    /// Hands the connection to a helper that lists and reads files, see
    /// `gladterm_control::files`. A Windows host only says that it cannot.
    Files,
    /// OSC 99 notifications as JSON lines until the window leaves.
    Notices,
    /// Whether the process behind a window command has the permission.
    Authorize(gladterm_control::permission::Query),
    /// What the user has to decide. Only for windows.
    Question {
        question: u64,
    },
    /// The user allowed it in a window.
    Answer {
        question: u64,
        reply: gladterm_control::permission::Reply,
    },
    /// A command from the catalog. `serve` answers it.
    Command(gladterm_control::commands::Call),
}

/// Helpers for files that run at once.
#[cfg(unix)]
const HELPERS: usize = 16;

fn valid_label(text: &str) -> bool {
    let hides = |c: char| c.is_control() || gladterm_control::readable::reorders(c);
    !text.trim().is_empty() && text.len() <= 128 && !text.contains(hides)
}

#[derive(Default)]
struct Server {
    instance: String,
    socket: PathBuf,
    /// For sessions of clients that name none.
    engine: Engine,
    /// What the latest window in control told. New sessions start with it.
    colors: Cell<Option<Colors>>,
    next: Cell<u64>,
    sessions: RefCell<BTreeMap<u64, Rc<Session>>>,
    stopping: Cell<bool>,
    questions: commands::Questions,
    projects: projects::Projects,
    stop: tokio::sync::Notify,
    changes: Rc<commands::events::Changes>,
    notices: Rc<commands::events::Windows>,
    /// Every helper for files holds a copy.
    #[cfg(unix)]
    helpers: std::sync::Arc<()>,
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    idle_trim: Cell<Option<tokio::task::JoinHandle<()>>>,
}
impl Server {
    async fn compact_grids(self: Rc<Self>) {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let sessions: Vec<_> = self.sessions.borrow().values().map(Rc::downgrade).collect();
            let mut freed = false;
            for session in sessions {
                if session.upgrade().is_some_and(|s| s.compact_if_idle()) {
                    freed = true;
                    // Let the reactor service PTYs between large grids.
                    tokio::task::yield_now().await;
                }
            }
            if freed {
                #[cfg(all(target_os = "linux", target_env = "gnu"))]
                tokio::task::spawn_blocking(trim_heap).await.unwrap();
            }
        }
    }

    // Batch clears and closes. Let pending frames and child processes go
    // first, then return free pages without blocking the PTY reactor.
    fn schedule_trim(&self) {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        {
            self.cancel_idle_trim();
            self.idle_trim.set(Some(tokio::task::spawn_local(async {
                tokio::time::sleep(Duration::from_secs(3)).await;
                tokio::task::spawn_blocking(trim_heap).await.unwrap();
            })));
        }
    }

    fn cancel_idle_trim(&self) {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        if let Some(trim) = self.idle_trim.take() {
            trim.abort();
        }
    }

    /// Where the running programs are now, with the repository of each folder.
    /// Reading a name touches no disk, but Windows walks its process table.
    async fn places(&self) -> HashMap<u64, (PathBuf, Option<PathBuf>)> {
        let running: Vec<_> = {
            let sessions = self.sessions.borrow();
            let running = sessions.iter().filter(|(_, s)| s.exit.borrow().is_none());
            running.map(|(id, s)| (*id, s.pid)).collect()
        };
        let read = tokio::task::spawn_blocking(move || {
            let place = |(id, pid)| Some((id, session::directory(pid)?));
            running.into_iter().filter_map(place).collect::<Vec<_>>()
        });
        let now = read.await.unwrap_or_default();
        let folders = now.iter().map(|(_, folder)| folder.clone()).collect();
        let roots = self.projects.find(folders).await;
        now.into_iter()
            .map(|(id, folder)| {
                let root = roots.get(&folder).cloned();
                (id, (folder, root))
            })
            .collect()
    }

    fn check_instance(&self, expected: Option<String>) -> io::Result<()> {
        if expected.is_some_and(|id| id != self.instance) {
            return Err(io::Error::other(
                "Session service changed. Open a new session list.",
            ));
        }
        Ok(())
    }

    /// Read INSTANCE:SESSION, as in GLADTERM_SESSION.
    fn own_session(&self, token: &str) -> Option<u64> {
        let (instance, id) = token.split_once(':')?;
        (instance == self.instance).then(|| id.parse().ok())?
    }

    fn session(&self, id: u64) -> io::Result<Rc<Session>> {
        self.sessions
            .borrow()
            .get(&id)
            .cloned()
            .ok_or_else(|| io::Error::other(gladterm_control::commands::UNKNOWN_SESSION))
    }

    /// The engine with this name, or the default of this service.
    fn engine(&self, name: Option<&str>) -> Engine {
        name.and_then(Engine::named).unwrap_or(self.engine)
    }

    /// Start a session. Returns its number and process. Ask for the agent that
    /// starts this program before anything waits, or another start of the same
    /// program takes the note.
    async fn spawn(
        &self,
        (argv, agent): (Vec<String>, Option<String>),
        cwd: Option<PathBuf>,
        workspace: Option<String>,
        (size, engine): (Size, Option<Engine>),
        events: Option<String>,
        deadline: Instant,
    ) -> io::Result<(u64, u32)> {
        if workspace.as_ref().is_some_and(|s| !valid_label(s)) {
            return Err(io::Error::other(
                "Use a workspace name of 1–128 bytes without control characters.",
            ));
        }
        let folder = cwd.clone();
        let (argv, command, chosen) = aside(deadline, move || {
            let argv = match argv.is_empty() {
                true => startup::default_shell(),
                false => argv,
            };
            let command = startup::command(&argv)?;
            touch(command.as_std().get_program(), folder.as_deref())?;
            let chosen = || gladterm_control::terminal_engine(&startup::config_dir()?);
            let chosen = engine.is_none().then(chosen).flatten();
            io::Result::Ok((argv, command, chosen))
        })
        .await??;
        let engine = engine.unwrap_or_else(|| self.engine(chosen.as_deref()));
        // Nothing may wait from here on. The program can ask about its session
        // at once, and a service that stops takes no new one.
        if self.stopping.get() {
            return Err(io::Error::other("GladTerm is stopping. Try opening again."));
        }
        let id = self.next.get() + 1;
        let s = Session::start(
            size,
            (&argv, command),
            cwd,
            workspace,
            engine,
            events.map(|reader| (self.socket.parent().unwrap(), reader)),
            (&self.socket, &format!("{}:{id}", self.instance)),
        )?;
        self.next.set(id);
        let pid = s.pid;
        // Its first output is read later, so even a question at once gets these.
        if let Some(colors) = self.colors.get() {
            s.set_colors(colors);
        }
        let _ = s.changes.set((id, self.changes.clone()));
        let _ = s.notices.set(self.notices.clone());
        s.report("session.opened", || json!({"directory":s.cwd}));
        self.sessions.borrow_mut().insert(id, s);
        self.questions.started(id, agent);
        Ok((id, pid))
    }

    /// End a session and forget it.
    fn end(&self, id: u64) -> io::Result<()> {
        let session = self.session(id)?;
        session.close();
        self.sessions.borrow_mut().remove(&id);
        self.questions.forget(id);
        session.report("session.closed", || json!({}));
        self.schedule_trim();
        Ok(())
    }

    async fn handle(
        &self,
        req: Request,
        peer: &UnixStream,
        client: &mut Option<Rc<session::Client>>,
        base: &mut Option<(u64, bool, Rc<Frame>)>,
    ) -> io::Result<Vec<u8>> {
        // Watch is connection-wide. Dropping the owner releases all claims on
        // this stream. No implicit claim is allowed again until Claim succeeds.
        let writer = || {
            client
                .as_ref()
                .ok_or_else(|| io::Error::other("Read only. Take control before sending commands."))
        };
        match req {
            Request::Inline { token, reader, cwd } => {
                writer()?;
                let id = self
                    .own_session(&token)
                    .ok_or_else(|| io::Error::other("Open a shell on this GladTerm service."))?;
                if !std::path::Path::new(&cwd).is_absolute()
                    || !valid_label(&reader)
                    || !(matches!(reader.as_str(), "claude" | "codex" | "opencode")
                        || reader.strip_prefix("acp:").is_some_and(|name| {
                            name.starts_with(|c: char| c.is_ascii_alphanumeric())
                                && !name.ends_with(".lua")
                                && name
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                        }))
                {
                    return Err(io::Error::other(
                        "Choose a supported Chat program and an absolute project path.",
                    ));
                }
                let (dir, tty) = self
                    .session(id)?
                    .inline(peer, self.socket.parent().unwrap(), reader, cwd)
                    .await?;
                return Ok(serde_json::to_vec(
                    &json!({"ok":true, "dir":dir, "tty":tty}),
                )?);
            }
            Request::StopIdle => {
                writer()?;
                if !self.sessions.borrow().is_empty() {
                    return Err(io::Error::other(
                        "Sessions remain. Check gladterm list and use gladterm close ID only for sessions you no longer need.",
                    ));
                }
                // A spawn is synchronous up to insertion into sessions. Close
                // admission before yielding to send the shutdown reply.
                self.stopping.set(true);
            }
            Request::Watch { id } => {
                *client = None;
                let mut reply = json!({"ok":true,"instance":self.instance});
                if let Some(id) = id
                    && let Some(chat) = self.session(id)?.chat_events()
                    && chat.inline_cwd.is_none()
                {
                    reply["chat"] = json!(chat.reader);
                }
                return Ok(serde_json::to_vec(&reply)?);
            }
            Request::Claim {
                id,
                instance,
                colors,
                secret,
            } => {
                self.check_instance(instance)?;
                let owner = client.clone().unwrap_or_else(|| session::Client::new(peer));
                let session = self.session(id)?;
                session.claim(&owner, secret)?;
                *client = Some(owner);
                if let Some(colors) = colors {
                    self.colors.set(Some(colors));
                    session.set_colors(colors);
                }
                let mut reply = json!({"ok":true,"instance":self.instance});
                if let Some(chat) = session.chat_events().filter(|e| e.inline_cwd.is_none()) {
                    reply["chat"] = json!(chat.reader);
                }
                if let Some(events) = session
                    .events
                    .borrow()
                    .as_ref()
                    .filter(|e| e.inline_cwd.is_none())
                {
                    reply["events"] =
                        json!(events.dir.path().file_name().unwrap().to_str().unwrap());
                    reply["reader"] = json!(events.reader);
                    if events.reader.starts_with("acp:") || events.reader == "opencode" {
                        reply["directory"] = json!(session.cwd);
                    }
                }
                return Ok(serde_json::to_vec(&reply)?);
            }
            Request::Spawn {
                instance,
                argv,
                cwd,
                cwd_from,
                workspace,
                cols,
                rows,
                events,
                colors,
                engine,
            } => {
                writer()?;
                self.check_instance(instance)?;
                if colors.is_some() {
                    self.colors.set(colors);
                }
                let agent = self.questions.starter(&argv);
                let deadline = soon();
                // Only the owning host resolves the parent terminal's directory.
                let (cwd, workspace) = match (cwd, cwd_from) {
                    (None, Some(id)) => {
                        let parent = self.session(id)?;
                        (
                            parent.inherited_directory(deadline).await?,
                            workspace.or_else(|| parent.workspace.clone()),
                        )
                    }
                    (dir, None) => (dir, workspace),
                    _ => return Err(io::Error::other("Choose either cwd or cwd_from.")),
                };
                let engine = self.engine(engine.as_deref());
                let (id, pid) = self
                    .spawn(
                        (argv, agent),
                        cwd,
                        workspace,
                        (Size(cols, rows), Some(engine)),
                        events,
                        deadline,
                    )
                    .await?;
                return Ok(json!({"id":id,"pid":pid,"instance":self.instance})
                    .to_string()
                    .into_bytes());
            }
            Request::Overview { id: only } => {
                let sessions = self.summaries(only).await?;
                return Ok(serde_json::to_vec(&overview::Overview {
                    instance: self.instance.clone(),
                    sessions,
                })?);
            }
            Request::Explain { id, screen, log } => {
                self.recognize(Some(id)).await;
                let (job, place) = {
                    let session = self.session(id)?;
                    let place = log.then(|| session.log_place());
                    (activity::job(id, &session, Some(true)), place)
                };
                let mut reply = tokio::task::spawn_blocking(move || job.explain(screen)).await?;
                if let Some(place) = place {
                    reply["place"] = place;
                }
                return Ok(serde_json::to_vec(&reply)?);
            }
            Request::Authorize(mut query) => {
                // A window asks about the process that called it. Others can only
                // ask about themselves, also from a sandbox with its own numbers.
                commands::check_plugin(&query.call, peer)?;
                if !commands::from_window(peer) {
                    if query.approved {
                        return Err(io::Error::other("Only a GladTerm window can approve."));
                    }
                    query.pid = peer_pid(peer)?;
                    // The user sees both in the question.
                    let least = query.call.least_level().map_err(io::Error::other)?;
                    query.level = query.level.max(least);
                }
                // For a launcher that comes again after an answer.
                let approved = self.questions.approved(&query.call);
                let verdict = self.authorize(&query, &approved).await?;
                // Leave the answers to others that run the same command.
                let mut others = approved;
                others.retain(|asked| {
                    asked.question.caller != verdict.caller || asked.question.level != query.level
                });
                self.questions.keep(others);
                self.drives(&query, &verdict);
                return Ok(serde_json::to_vec(&verdict)?);
            }
            Request::Question { question } => {
                if !commands::from_window(peer) {
                    return Err(io::Error::other(
                        "Only a GladTerm window can show a question.",
                    ));
                }
                let asked = self.questions.get(question)?;
                return Ok(serde_json::to_vec(&asked.question)?);
            }
            Request::Answer { question, reply } => {
                if !commands::from_window(peer) {
                    return Err(io::Error::other("Only a GladTerm window can answer."));
                }
                self.questions.answer(question, reply)?;
            }
            Request::Command(_) | Request::Changes { .. } | Request::Notices => {
                unreachable!("see serve")
            }
            #[cfg(unix)]
            Request::Files => unreachable!("see serve"),
            #[cfg(windows)]
            Request::Files => {
                return Err(io::Error::other(
                    "Files on a Windows host are not supported yet.",
                ));
            }
            Request::Programs => {
                let sessions = self.sessions.borrow();
                let programs: std::collections::BTreeMap<_, _> = sessions
                    .iter()
                    .filter_map(|(id, session)| Some((id, session.program()?)))
                    .collect();
                return Ok(serde_json::to_vec(
                    &json!({"instance":self.instance,"programs":programs}),
                )?);
            }
            Request::List { agents, folders } => {
                let mut places = if folders {
                    self.places().await
                } else {
                    HashMap::new()
                };
                let items: Vec<_> = self
                    .sessions
                    .borrow()
                    .iter()
                    .map(|(id, s)| {
                        let mut row = json!({
                            "id": id, "pid": s.pid, "exit": s.exit.borrow().as_ref(),
                            "controlled": s.controlled(),
                        });
                        if let Some(name) = s.name.borrow().as_ref() {
                            row["name"] = name.as_str().into();
                        }
                        // The session picker needs project and process details
                        // but, unlike the dashboard, never reads event logs.
                        if agents {
                            let summary = activity::summary(*id, s);
                            row["agent"] = summary.agent.into();
                            row["program"] = summary.program.into();
                            row["directory"] = summary.directory.into();
                            row["workspace"] = summary.workspace.into();
                        }
                        // Older windows ignore both, and newer ones do without.
                        if let Some((folder, root)) = places.remove(id) {
                            row["current_directory"] = folder.to_str().into();
                            row["project"] = root.as_deref().and_then(Path::to_str).into();
                        }
                        row
                    })
                    .collect();
                #[cfg_attr(not(target_os = "macos"), expect(unused_mut))]
                let mut reply = json!({"instance":self.instance,"sessions":items});
                #[cfg(target_os = "macos")]
                {
                    reply["desktop"] = gladterm_control::in_desktop_session().into();
                }
                return Ok(reply.to_string().into_bytes());
            }
            Request::Rename { instance, id, name } => {
                self.check_instance(Some(instance))?;
                let client = writer()?;
                if !name.is_empty() && !valid_label(&name) {
                    return Err(io::Error::other(
                        "Use a session name of 1–128 bytes without control characters, or clear the name.",
                    ));
                }
                self.session(id)?.rename(client, name)?;
            }

            Request::Poll {
                instance,
                id,
                after,
                wait,
                delta,
                row_refs,
                palette,
                graphics,
            } => {
                self.check_instance(instance)?;
                if !delta
                    || base.as_ref().is_some_and(|(sid, tagged, f)| {
                        *sid != id || *tagged != palette || f.seq != after
                    })
                {
                    *base = None;
                }
                let session = self.session(id)?;
                let Some(frame) = session.poll(after, wait).await? else {
                    return Ok(serde_json::to_vec(&json!({"seq":after}))?);
                };
                let events = session.events.borrow();
                let inline = events.as_ref().and_then(|e| {
                    Some(screen::Inline {
                        directory: e.inline_cwd.as_deref()?,
                        reader: &e.reader,
                        events: e.dir.path().file_name().unwrap().to_str().unwrap(),
                    })
                });
                let bytes = frame.encode(
                    base.as_ref().map(|(_, _, f)| f.as_ref()),
                    row_refs,
                    palette,
                    graphics,
                    inline,
                )?;
                *base = (delta && frame.cacheable()).then_some((id, palette, frame));
                return Ok(bytes);
            }
            Request::ChatCommands { instance, id } => {
                self.check_instance(Some(instance))?;
                let session = self.session(id)?;
                let (program, folder) = {
                    let events = session
                        .chat_events()
                        .ok_or_else(|| io::Error::other("No managed Chat events. Use Terminal."))?;
                    (
                        events.reader.clone(),
                        events.inline_cwd.as_ref().map(PathBuf::from),
                    )
                };
                let pid = session.pid;
                let start = session.cwd.clone();
                return aside(soon(), move || {
                    let cwd = folder.or_else(|| session::directory(pid)).or(start);
                    Ok(serde_json::to_vec(&chat_commands::discover(
                        &program,
                        cwd.as_deref(),
                    ))?)
                })
                .await?;
            }
            Request::ChatEvents {
                instance,
                id,
                after,
            } => {
                self.check_instance(Some(instance))?;
                let session = self.session(id)?;
                let activity = session
                    .chat_events()
                    .ok_or_else(|| io::Error::other("No managed Chat events. Use Terminal."))?
                    .activity
                    .clone();
                return tokio::task::spawn_blocking(move || {
                    let batch = activity.chat_events(after)?;
                    Ok(serde_json::to_vec(&batch)?)
                })
                .await?;
            }
            Request::ChatInput {
                instance,
                id,
                expected,
                target,
                revision,
                data,
            } => {
                self.check_instance(Some(instance))?;
                let client = writer()?;
                let session = self.session(id)?;
                if !session.controlled() {
                    return Err(io::Error::other(
                        "Take control before sending a Chat message.",
                    ));
                }
                session.control(client, |s| {
                    // Every agent whose terminal takes a message, not only those
                    // that a window can follow over SSH.
                    let Some(_guard) = s
                        .events
                        .borrow()
                        .as_ref()
                        .filter(|events| events.reader == target.program)
                        .and_then(|events| events.lock_current(revision))
                    else {
                        return Err(io::Error::other(
                            "Conversation changed. Check the latest message before sending.",
                        ));
                    };
                    s.input(data, Some(expected), Some(target))
                })?;
            }
            Request::Foreground { id, check_idle } => {
                let session = self.session(id)?;
                let target = session.foreground();
                let mut reply = json!({"ok":true, "target":target});
                if check_idle {
                    reply["exit"] = json!(session.exit.borrow().as_ref());
                    reply["idle_shell"] = session.idle_shell(target.as_ref()).into();
                }
                return Ok(serde_json::to_vec(&reply)?);
            }
            Request::Focus { id, active } => {
                self.session(id)?.control(writer()?, |s| s.focus(active))?
            }
            Request::Colors { id, colors } => {
                let session = self.session(id)?;
                if session.owns_control(writer()?)? {
                    self.colors.set(Some(colors));
                    session.set_colors(colors);
                }
            }
            Request::Notified { id, number, opened } => {
                // The terminal can have ended or changed hands. Then nobody waits.
                if let Ok(session) = self.session(id)
                    && session.owns_control(writer()?).unwrap_or(false)
                {
                    let _ = session.answer_notice(number, opened);
                }
            }
            Request::Input {
                id,
                data,
                expected,
                target,
                interrupt,
            } => self.session(id)?.control(writer()?, |s| match interrupt {
                true => s.interrupt(),
                false => s.input(data, expected, target),
            })?,
            Request::Resize { id, cols, rows } => self
                .session(id)?
                .control(writer()?, |s| s.resize(Size(cols, rows)))?,
            Request::Capture {
                instance,
                id,
                seq,
                start,
            } => {
                self.check_instance(Some(instance))?;
                return self.session(id)?.capture(seq, start);
            }
            Request::Transcript { instance, id } => {
                self.check_instance(Some(instance))?;
                return self.session(id)?.transcript();
            }
            Request::TakeCopy { id } => {
                let session = self.session(id)?;
                if !session.owns_control(writer()?)? {
                    return Err(io::Error::other("Take control before reading copied text."));
                }
                return Ok(serde_json::to_vec(
                    &json!({"ok":true, "copy":session.take_copy()}),
                )?);
            }
            Request::ClearScrollback { id } => {
                let client = writer()?;
                let session = self.session(id)?;
                if !session.controlled() {
                    return Err(io::Error::other("Take control before clearing scrollback."));
                }
                session.control(client, Session::clear_scrollback)?;
                self.schedule_trim();
            }
            Request::Scroll {
                id,
                delta,
                expected,
            } => self
                .session(id)?
                .control(writer()?, |s| s.scroll(delta, expected))?,
            Request::Close { id, .. } | Request::CloseRunning { id, .. } => {
                let client = writer()?;
                let session = self.session(id)?;
                let require_control = !matches!(
                    req,
                    Request::Close {
                        require_control: false,
                        ..
                    }
                );
                if require_control && !session.owns_control(client)? {
                    return Err(io::Error::other("Take control before ending the session."));
                }
                // A program can exit while the desktop is showing the close prompt.
                if matches!(req, Request::CloseRunning { .. }) && session.exit.borrow().is_some() {
                    return Ok(b"{\"ok\":true}".to_vec());
                }
                // Nobody was asked, and the check of the desktop can be old.
                if let Request::CloseRunning {
                    idle: true, caller, ..
                } = req
                    && !session.ends_unasked(caller)
                {
                    return Err(io::Error::other(
                        "A program started in this terminal. Close it again to review.",
                    ));
                }
                if base.as_ref().is_some_and(|(sid, _, _)| *sid == id) {
                    *base = None;
                }
                self.end(id)?;
            }
        }
        Ok(b"{\"ok\":true}".to_vec())
    }
    /// The helper has the connection to itself, and its disk cannot stop a
    /// terminal. It ends with the connection or with this service.
    #[cfg(unix)]
    async fn lend(&self, mut stream: UnixStream, early: bool) -> io::Result<()> {
        use std::{os::fd::AsFd, process::Stdio, sync::Arc};
        let helper = self.helpers.clone();
        let started = if early {
            Err("Wait for the answer to files first.".into())
        } else if Arc::strong_count(&helper) > HELPERS + 1 {
            Err("Too many folders are open on this host. Close one and try again.".into())
        } else {
            let socket = stream.as_fd().try_clone_to_owned()?;
            // The disk with the program can hang too.
            tokio::task::spawn_blocking(move || {
                let _helper = helper;
                let program = session::program();
                let program = program.ok_or("The gladterm command is missing on this host.")?;
                std::process::Command::new(program)
                    .arg("--internal-files")
                    // It ends with this process.
                    .arg(std::process::id().to_string())
                    .stdin(Stdio::null())
                    .stdout(socket)
                    .stderr(Stdio::null())
                    .spawn()
                    .and_then(|mut child| child.wait())
                    .map_err(|e| e.to_string())
            })
            .await?
        };
        match started {
            Ok(_) => Ok(()),
            Err(e) => {
                let reply = format!("{}\n", json!({"error":e}));
                send(&mut stream, reply.as_bytes()).await
            }
        }
    }
    async fn serve(&self, stream: UnixStream) -> io::Result<()> {
        let mut client = Some(session::Client::new(&stream));
        let (r, mut w) = stream.into_split();
        let mut r = BufReader::new(r);
        let mut base = None;
        loop {
            let mut line = vec![];
            {
                let mut packet = (&mut r).take(1024 * 1024);
                let read = packet.read_until(b'\n', &mut line);
                tokio::pin!(read);
                // A background tab stops requesting frames. Drop only the
                // delta base, never a partial request or the PTY itself.
                if base.is_some() {
                    match timeout(Duration::from_secs(2), &mut read).await {
                        Ok(result) => result?,
                        Err(_) => {
                            base = None;
                            read.await?
                        }
                    }
                } else {
                    read.await?
                };
            }
            if !line.ends_with(b"\n") {
                return Ok(());
            }
            let request = match serde_json::from_slice(&line) {
                Ok(Request::Changes { statuses }) => {
                    return self.follow_changes(r, w, statuses).await;
                }
                #[cfg(unix)]
                Ok(Request::Files) => {
                    let early = !r.buffer().is_empty();
                    let stream = r.into_inner().reunite(w).map_err(io::Error::other)?;
                    return self.lend(stream, early).await;
                }
                Ok(Request::Notices) => {
                    let pid = peer_pid(r.get_ref().as_ref()).ok();
                    return self.follow_notices(r, w, pid).await;
                }
                Ok(Request::Command(call)) => {
                    send(&mut w, b"{\"accepted\":null}\n").await?;
                    let pid = peer_pid(r.get_ref().as_ref()).ok();
                    let checked = commands::check_plugin(&call, r.get_ref().as_ref());
                    let result = match checked {
                        Err(failure) => Err(failure),
                        Ok(()) => tokio::select! {
                            result = self.command(call, pid) => result,
                            // The caller has gone, so nobody waits for the result.
                            _ = r.fill_buf() => return Ok(()),
                        },
                    };
                    let mut reply = match result {
                        Ok(value) => serde_json::to_vec(&json!({"ok":value}))?,
                        Err(failure) => serde_json::to_vec(&failure)?,
                    };
                    reply.push(b'\n');
                    send(&mut w, &reply).await?;
                    continue;
                }
                request => request,
            };
            let stop = matches!(request, Ok(Request::StopIdle));
            let spawn = matches!(request, Ok(Request::Spawn { .. }));
            let result = match request {
                Ok(req) => {
                    self.handle(req, r.get_ref().as_ref(), &mut client, &mut base)
                        .await
                }
                Err(e) => Err(e.into()),
            };
            let stopping = stop && result.is_ok();
            let mut reply = result.unwrap_or_else(|e| {
                // A client can use the code. Older ones read only the text.
                let failure = e.get_ref().and_then(|e| e.downcast_ref::<Failure>());
                failure
                    .map_or_else(|| json!({"error":e.to_string()}), |failure| json!(failure))
                    .to_string()
                    .into_bytes()
            });
            reply.push(b'\n');
            let sent = send(&mut w, &reply).await;
            // The client gave up while this one started. Nobody knows of it.
            if spawn
                && sent.is_err()
                && let Ok(reply) = serde_json::from_slice::<serde_json::Value>(&reply)
                && let Some(id) = reply["id"].as_u64()
            {
                let _ = self.end(id);
            }
            if stopping {
                self.stop.notify_one();
                return sent;
            }
            match sent {
                // Closing a tab cancels its long poll without reading the reply.
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
                result => result?,
            }
        }
    }
}

// A large picture can need longer over a slow link. Only drop a client that
// stops reading.
async fn send(w: &mut (impl AsyncWrite + Unpin), mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        let n = timeout(Duration::from_secs(5), w.write(data)).await??;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        data = &data[n..];
    }
    Ok(())
}

fn main() -> io::Result<()> {
    #[cfg(windows)]
    gladterm_control::refuse_elevated()?;
    #[cfg(windows)]
    gladterm_control::crash_log::start("gladtermd", env!("GLADTERM_VERSION"));
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (engine, path) = match args.as_slice() {
        [opt, path, argv @ ..] if opt == "--startup" => startup::run(path.as_ref(), argv),
        [path] => (Engine::default(), path),
        [opt, name, path]
            if opt == "--engine"
                && let Some(engine) = name.to_str().and_then(Engine::named) =>
        {
            (engine, path)
        }
        _ => {
            return Err(io::Error::other(
                "gladtermd [--engine libghostty|alacritty] SOCKET",
            ));
        }
    };
    #[cfg(windows)]
    pty::start_service();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(serve(engine, PathBuf::from(path)));
    // A thread can still wait for a dead network folder.
    runtime.shutdown_background();
    result
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn trim_heap() {
    // SAFETY: glibc owns the heap and accepts any padding.
    unsafe { libc::malloc_trim(0) };
}

/// A request of the system to end this service.
#[cfg(unix)]
fn terminate() -> io::Result<tokio::signal::unix::Signal> {
    use tokio::signal::unix::{SignalKind, signal};
    signal(SignalKind::terminate())
}

/// Closing the console of `gladterm serve`. Ending the login needs no answer.
#[cfg(windows)]
fn terminate() -> io::Result<tokio::signal::windows::CtrlClose> {
    // Whoever started this service can have turned off Ctrl+C for itself.
    // Every program in a terminal would inherit that.
    // SAFETY: without a function the call only changes this setting.
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
    tokio::signal::windows::ctrl_close()
}

async fn serve(engine: Engine, path: PathBuf) -> io::Result<()> {
    if !gladterm_control::is_private(path.parent().unwrap())? {
        return Err(io::Error::other("use a private directory (mode 0700)"));
    }
    // A session number is only meaningful for one lifetime of the service.
    let nonce = gladterm_control::random()?;
    let listener = UnixListener::bind(&path)?;
    let _listening = gladterm_control::Listening::mark(&path)?;
    let node = SocketFile::open(&path)?;
    // Windows ends the service at a sign-out without a chance to clean up, and
    // nothing else empties this folder. Another folder can have a second service.
    if cfg!(windows) && path == gladterm_control::runtime_dir()?.join("control") {
        session::remove_old_events(path.parent().unwrap());
    }
    let server = Rc::new(Server {
        instance: format!("{:032x}", u128::from_ne_bytes(nonce)),
        socket: std::path::absolute(&path)?,
        engine,
        ..Default::default()
    });
    let mut terminate = terminate()?;
    let tasks = LocalSet::new();
    tasks
        .run_until(async {
            let mut clients = JoinSet::new();
            clients.spawn_local(server.clone().compact_grids());
            loop {
                tokio::select! {
                    _ = server.stop.notified() => break,
                    _ = terminate.recv() => break,
                    _ = tokio::signal::ctrl_c() => break,
                    Some(result) = clients.join_next() => {
                        if let Err(e) = result { eprintln!("client task failed: {e}"); }
                    }
                    accepted = listener.accept() => {
                        let stream = match accepted {
                            Ok((stream, _)) => stream,
                            // A full descriptor table leaves the listener readable.
                            // Back off without stopping PTYs or established clients.
                            Err(e) if local_socket::exhausted(&e) => {
                                tokio::time::sleep(Duration::from_millis(100)).await;
                                continue;
                            }
                            // The client has already gone. Windows documents a reset for it.
                            Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset | io::ErrorKind::Interrupted) => continue,
                            Err(e) => return Err(e),
                        };
                        let srv = server.clone();
                        clients.spawn_local(async move {
                            if let Err(e) = srv.serve(stream).await {
                                eprintln!("client disconnected: {e}");
                            }
                        });
                    }
                }
            }
            clients.shutdown().await;
            server.cancel_idle_trim();
            for s in server.sessions.borrow().values() {
                s.close();
            }
            // An unlinked socket may already have been replaced by another service.
            if node.is_at(&path) {
                std::fs::remove_file(path)?;
            }
            io::Result::Ok(())
        })
        .await?;
    // Only session tasks remain. Wait for the children to be reaped.
    tasks.await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Request;

    /// Desktops and hosts can be of different versions, see docs/compatibility.md.
    #[test]
    fn requests_of_other_versions_stay_readable() {
        let newer = r#"{"op":"list","field_of_a_newer_client":1}"#;
        assert!(matches!(
            serde_json::from_str(newer),
            Ok(Request::List { .. })
        ));
        let error = serde_json::from_str::<Request>(r#"{"op":"newer"}"#).err();
        // Clients recognize an older service by this text.
        assert!(
            error
                .unwrap()
                .to_string()
                .starts_with("unknown variant `newer`")
        );
        // A receiver must not run a command without a part that it ignores.
        let call = r#""command":"window list""#;
        let query = format!(
            r#"{{"op":"authorize","pid":1,"level":"layout","object":null,"call":{{{call}}}"#
        );
        for request in [format!(r#"{{"op":"command",{call}"#), query] {
            let read = |end| serde_json::from_str::<Request>(&format!("{request}{end}")).is_ok();
            assert!(read("}"), "{request}");
            assert!(!read(r#","newer":1}"#), "{request}");
        }
        let window = |request| serde_json::from_str::<gladterm_control::Request>(request).is_ok();
        assert!(window(r#"{"op":"list","newer":1}"#));
        assert!(window(r#"{"op":"activate_pane","pane":1}"#));
        assert!(!window(r#"{"op":"activate_pane","pane":1,"newer":1}"#));
    }
}
