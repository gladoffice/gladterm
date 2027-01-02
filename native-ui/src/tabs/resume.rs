//! Continue agent conversations whose processes ended with the service or the
//! computer. A saved pane starts its program only when it first becomes visible.
use super::{
    Client, Mode, Panel, Placement, Settings, Tabs, again::existing, control, docks::Item, grid,
    launcher, picker, wire,
};
use crate::{
    agents::{Agent, Kind, Launch},
    feed::Location,
    i18n::{msg, tr},
    platform::{
        conversation::{self, Running},
        process,
        transcript::{Agy, Claude},
    },
    theme::{Preferences, Theme, ui_text},
};
use gladterm_control::{
    AgentPath, Conversation, Note,
    commands::{Code, Failure},
    readable::escaped,
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, ScrollHandle, Subscription,
    Task, WeakEntity, Window, WindowId, div, prelude::*, px, rgb,
};
use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// A crash or a shutdown never closes the window, so agents are saved while
/// they run. The file is written only when something changed.
const SAVE: Duration = Duration::from_secs(15);
/// An agent that fails sooner than this could not continue.
const SETTLED: Duration = Duration::from_secs(20);
/// Closing does not wait longer for the service or a home folder that hangs.
/// What was known about the agents then stays.
const CLOSING: Duration = Duration::from_secs(2);

/// A saved agent pane without a process.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Sleeping {
    pub conversation: Conversation,
    pub chat: bool,
    pub font: u8,
    pub title: String,
}

impl Sleeping {
    pub fn new(conversation: Conversation, chat: bool, font: u8) -> Self {
        let title = if !conversation.argv.is_empty() {
            program_name(&conversation)
        } else if let Some(name) = Kind::Tui.name(&conversation.entry) {
            name
        } else if let Some(name) = conversation.acp() {
            Kind::Acp.name(name).unwrap_or_else(|| name.to_owned())
        } else {
            terminal_name(&conversation.agent)
        };
        Self {
            conversation,
            chat,
            font,
            title,
        }
    }

    pub fn caption(&self) -> String {
        let mut caption = msg("Resume {}", &[&self.title]);
        if let Some(folder) = self.conversation.directory.file_name() {
            caption.push_str(" · ");
            caption.push_str(&folder.to_string_lossy());
        }
        caption
    }

    pub fn mark(&self, size: f32) -> Div {
        let name = match self.conversation.argv.is_empty() {
            true => &launcher::terminal::anew(&self.conversation),
            false => &program_name(&self.conversation),
        };
        crate::icons::agent_mark(name, size).unwrap_or_else(|| crate::icon!("bot", size))
    }
}

/// The title of an agent that continues in its own interface.
fn terminal_name(agent: &str) -> String {
    launcher::terminal::title(agent).unwrap_or(agent).to_owned()
}

/// The name with which the agent is known here.
fn program_name(conversation: &Conversation) -> String {
    match conversation.argv.first() {
        Some(program) => conversation::program_name(program),
        None => {
            let agent = conversation.acp().unwrap_or(&conversation.agent);
            agent.to_owned()
        }
    }
}

/// What a terminal pane knows about the conversation of its agent.
#[derive(Default)]
pub(crate) struct Memory {
    known: Option<Conversation>,
    // Of a session that the user ended. Only its closed tab can continue it.
    last: Option<Conversation>,
    // The service removes the note of an agent that exited. During a shutdown
    // this can happen just before the connection drops, so look twice.
    missed: bool,
    ended: bool,
    resumed: Option<Resumed>,
}

/// A program that just continued a conversation. If it stops at once, its window
/// offers the conversation again.
struct Resumed {
    at: Instant,
    saved: Arc<Sleeping>,
    _watch: Option<Subscription>,
}

impl Memory {
    pub fn conversation(&self) -> Option<&Conversation> {
        self.known.as_ref()
    }

    pub fn restore(&mut self, saved: Option<Conversation>) {
        self.known = saved.filter(Conversation::valid);
    }

    /// The user ended this session.
    pub fn forget(&mut self) {
        self.last = self.known.take();
        self.ended = true;
    }

    /// The conversation for a tab that opens again.
    pub fn last(&self) -> Option<&Conversation> {
        self.known.as_ref().or(self.last.as_ref())
    }

    fn learn(&mut self, found: Option<Conversation>, closing: bool) {
        // An agent that is still starting has not reported its conversation yet.
        let resumed = self.resumed.as_ref();
        let starting = resumed.is_some_and(|new| new.at.elapsed() < SETTLED);
        if self.ended || starting && found.is_none() {
            return;
        }
        if found.is_none() && self.known.is_some() && !self.missed && !closing {
            self.missed = true;
            return;
        }
        self.missed = false;
        self.known = found;
    }
}

pub(super) enum Check {
    /// Out of reach. Believe what was known.
    Keep,
    Gone,
    Note(PathBuf, String),
    Process(u32, String),
}

impl Check {
    /// The conversation that GladTerm may continue by itself. None keeps the
    /// known one.
    fn read(self) -> Option<Option<Conversation>> {
        let found = self
            .find()?
            .filter(|(_, home)| home.as_ref().is_none_or(|home| Claude::resumes_in(home)));
        Some(found.map(|(conversation, _)| conversation))
    }

    /// The conversation on screen, also one that only the user can continue.
    pub fn shown(self) -> Option<Conversation> {
        Some(self.find()??.0)
    }

    /// With the configuration folder of Claude Code, if that is known.
    fn find(self) -> Option<Option<(Conversation, Option<PathBuf>)>> {
        let found = match self {
            Self::Keep => return None,
            Self::Gone => None,
            Self::Note(events, agent) => Note::read(&events).and_then(|note| {
                let conversation = Conversation {
                    agent,
                    entry: String::new(),
                    unasked: false,
                    id: note.id?,
                    argv: vec![],
                    directory: note.directory,
                    launcher: true,
                };
                Some((conversation, note.home.map(PathBuf::from)))
            }),
            Self::Process(pid, agent) => {
                let mut home = None;
                let found = if agent == "claude" {
                    Claude::conversation(pid).ok()?.map(|(id, directory, own)| {
                        home = own;
                        (id, directory.into())
                    })
                } else if agent == "codex" {
                    conversation::codex_thread(pid)?.zip(process::working_directory(pid).ok())
                } else if agent == "agy" {
                    // Only Linux tells its conversation. Windows and macOS save
                    // none, so nothing of it continues there.
                    Agy::conversation(pid).ok()?
                } else {
                    None
                };
                found.map(|(id, directory)| {
                    let conversation = Conversation {
                        agent,
                        entry: String::new(),
                        unasked: false,
                        id,
                        argv: vec![],
                        directory,
                        launcher: false,
                    };
                    (conversation, home)
                })
            }
        };
        Some(found.filter(|(conversation, _)| conversation.valid()))
    }
}

impl Client {
    /// Take over the saved conversation and which entry started it.
    pub(super) fn restore_agent(&mut self, saved: Option<Conversation>) {
        if let Some(launch) = saved.as_ref().and_then(Launch::of) {
            self.launched = Some(launch);
        }
        self.agent.restore(saved);
    }

    /// The note of a launcher does not say which entry it was. Nothing was
    /// launched here if somebody typed the program in a shell.
    fn learn_agent(&mut self, mut found: Option<Conversation>, closing: bool) {
        if let (Some(found), Some(launch)) = (&mut found, &self.launched) {
            launch.record(found);
        }
        self.agent.learn(found, closing);
    }

    fn check_agent(&self) -> Check {
        // The end of a session was the last time to look.
        if self.agent.ended || matches!(self.mode, Mode::Disconnected) {
            return Check::Keep;
        }
        if self.view.watching() || self.frame.exit.is_some() {
            return Check::Gone;
        }
        let Some(source) = &self.feed else {
            // An agent without our launcher is found once its tab is shown.
            let unseen = self.program_watch.is_none()
                && self.agent.known.as_ref().is_some_and(|c| !c.launcher);
            return if unseen { Check::Keep } else { Check::Gone };
        };
        let agent = source.plugin.clone();
        match &source.location {
            Location::Local(log) => log
                .parent()
                .map_or(Check::Gone, |events| Check::Note(events.to_owned(), agent)),
            Location::Direct(pid) => Check::Process(*pid, agent),
            Location::Remote { .. } => Check::Gone,
        }
    }
}

/// One pane to look at and where its service keeps the reports of programs. A
/// file that hangs must not keep a closed pane and its control of the session.
struct Pane {
    page: WeakEntity<Client>,
    check: Check,
    reported: Option<(String, u64)>,
}

impl Pane {
    fn new(page: &Entity<Client>, cx: &App) -> Self {
        let client = page.read(cx);
        let reports = client.frame.terminal.resumable
            && client.frame.exit.is_none()
            && !client.view.watching();
        Self {
            page: page.downgrade(),
            check: client.check_agent(),
            reported: reports.then(|| (client.view.instance.clone(), client.view.id)),
        }
    }

    fn read(
        self,
        programs: Option<&wire::Programs>,
    ) -> (WeakEntity<Client>, Option<Option<Conversation>>) {
        let mut found = self.check.read();
        if found == Some(None)
            && let Some((instance, id)) = self.reported
        {
            found = match programs {
                None => None,
                Some(list) if list.instance != instance => Some(None),
                Some(list) => Some(list.programs.get(&id).and_then(saved_from)),
            };
        }
        (self.page, found)
    }
}

/// Whether a report asks only to continue what its session started with. Any
/// program in the terminal can send one, so nothing that a program could prepare
/// counts: neither its own arguments nor where a link leads.
fn continues(started: &[String], argv: &[String]) -> bool {
    let Some((program, arguments)) = argv.split_first() else {
        return false;
    };
    // PATH finds a plain name.
    if program.contains(std::path::is_separator) && started.first() != Some(program) {
        return false;
    }
    let mut started = started.iter().skip(1);
    let mut arguments = arguments.iter().map(String::as_str).peekable();
    while let Some(argument) = arguments.next() {
        let (name, value) = match argument.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (argument, None),
        };
        // Only the file of a session can have a space. After another option, such
        // a word can be a prompt, which is looked at by itself.
        let prompt = |next: &str| name != "--session" && next.contains(char::is_whitespace);
        let word = |next: &&str| !next.starts_with('-') && !prompt(next);
        let mut value = || value.or_else(|| arguments.next_if(word));
        // These only choose the conversation, the model and how long it thinks.
        let harmless = match name {
            "--continue" => argument == name,
            "--session" | "--session-id" | "--model" | "--provider" | "--thinking" => {
                value().is_some()
            }
            "--resume" => value().is_none_or(|id| !prompt(id)),
            _ => false,
        };
        if !harmless && !started.any(|own| own == argument) {
            return false;
        }
    }
    true
}

/// Only agents come back, although any program can send this report.
fn conversation_of(program: &wire::Program) -> Option<Conversation> {
    let conversation = Conversation {
        agent: "program".into(),
        entry: String::new(),
        unasked: false,
        id: String::new(),
        argv: program.argv.clone(),
        directory: program.directory.clone()?,
        launcher: false,
    };
    let name = program_name(&conversation);
    let agent = launcher::terminal::known(&name) || Kind::Acp.known(&name);
    Some(conversation).filter(|c| agent && c.valid())
}

/// The same to save it, with whether it needs a click later.
fn saved_from(program: &wire::Program) -> Option<Conversation> {
    let mut conversation = conversation_of(program)?;
    conversation.unasked = !continues(&program.started, &program.argv);
    Some(conversation)
}

/// None if the service gave no answer.
async fn reports(path: &str, panes: &[Pane]) -> Option<wire::Programs> {
    if panes.iter().all(|pane| pane.reported.is_none()) {
        return None;
    }
    within(Duration::from_secs(1), wire::programs(path))
        .await?
        .ok()
}

/// Why only a click continues a conversation, or what the user confirmed.
#[derive(Clone, Copy, Default)]
struct Doubts {
    /// It could be open in another program.
    elsewhere: bool,
    /// Nobody noted the arguments of an agent that the user added, or a program
    /// reported more than its session started with.
    arguments: bool,
}

impl Doubts {
    /// Whether the user has seen and confirmed each of them.
    fn within(self, confirmed: Self) -> bool {
        self.elsewhere <= confirmed.elsewhere && self.arguments <= confirmed.arguments
    }
}

enum Refusal {
    Unsure(Doubts),
    Reason(String),
    /// The service did not start it, or its answer was lost.
    Service(io::Error),
}

impl From<String> for Refusal {
    fn from(reason: String) -> Self {
        Self::Reason(reason)
    }
}

impl From<Refusal> for State {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Unsure(doubt) => Self::Unsure(doubt, ScrollHandle::new()),
            Refusal::Reason(reason) => Self::Failed(reason, vec![]),
            Refusal::Service(e) => Self::Failed(e.to_string(), vec![]),
        }
    }
}

enum State {
    Starting,
    Failed(String, Vec<String>),
    Unsure(Doubts, ScrollHandle),
}

#[derive(Default)]
pub(super) struct Resume {
    states: HashMap<u64, State>,
    /// The file can name agents, so save on when the last one has ended.
    saves: bool,
    /// Whoever saves the layout for good holds a copy. Regular looks at the
    /// agents and saves wait.
    pub(super) pause: Rc<()>,
    timer: Option<Task<()>>,
    window: Option<WindowId>,
}

impl Resume {
    pub fn keep_saving(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        self.window = Some(w.window_handle().window_id());
        self.timer = Some(cx.spawn_in(w, async move |this, cx| {
            loop {
                async_io::Timer::after(SAVE).await;
                let Ok(checks) = this.update(cx, |tabs, cx| tabs.agents_to_save(cx)) else {
                    return;
                };
                let Some((path, checks)) = checks else {
                    continue;
                };
                let found = cx.background_spawn(look(path, checks)).await;
                let snapshot = this.update_in(cx, |tabs, w, cx| {
                    if Rc::strong_count(&tabs.resume.pause) > 1 {
                        return Ok(None);
                    }
                    learn(found, false, cx);
                    if !tabs.settled() {
                        return Ok(None);
                    }
                    tabs.resume.saves = true;
                    tabs.snapshot(w, cx)
                });
                let result = match snapshot {
                    Ok(Ok(Some(new))) => cx.background_spawn(async move { new.store(false) }).await,
                    Ok(Err(e)) => Err(e),
                    Ok(Ok(None)) | Err(_) => Ok(()),
                };
                if let Err(e) = result {
                    eprintln!("Cannot save the open conversations. {e}");
                }
            }
        }));
    }

    /// This window ends the program if its pane is gone by the time it runs.
    pub fn starting(&self) -> bool {
        let mut states = self.states.values();
        states.any(|state| matches!(state, State::Starting))
    }

    /// The doubts that this pane shows. An answer covers no others.
    fn asked(&self, id: u64) -> Option<Doubts> {
        match self.states.get(&id)? {
            State::Unsure(doubts, _) => Some(*doubts),
            _ => None,
        }
    }

    /// The new program of this pane belongs to the window that started it.
    pub fn starts(&self, item: &Item) -> bool {
        matches!(item, Item::Agent(id, _) if matches!(self.states.get(id), Some(State::Starting)))
    }

    /// The pane moves to another window and still shows there why it waits.
    pub fn hand_over(&mut self, item: &Item, dest: &mut Self) {
        if let Item::Agent(id, _) = item
            && let Some(state) = self.states.remove(id)
        {
            dest.states.insert(*id, state);
        }
    }

    /// The pane left the window. A program that still starts is ended later.
    pub fn forget(&mut self, item: Option<&Item>) {
        if let Some(item @ Item::Agent(id, _)) = item
            && !self.starts(item)
        {
            self.states.remove(id);
        }
    }
}

type Found = Vec<(WeakEntity<Client>, Option<Option<Conversation>>)>;

async fn look(path: String, checks: Vec<Pane>) -> Found {
    let programs = reports(&path, &checks).await;
    checks
        .into_iter()
        .map(|pane| pane.read(programs.as_ref()))
        .collect()
}

/// The same before something closes. A file that hangs holds back only its pane,
/// which keeps what was known.
async fn look_in_time(path: String, checks: Vec<Pane>) -> Found {
    let until = Instant::now() + CLOSING;
    let programs = reports(&path, &checks).await;
    let (files, others): (Vec<_>, Vec<_>) = checks.into_iter().partition(|pane| {
        pane.reported.is_some() || matches!(pane.check, Check::Note(..) | Check::Process(..))
    });
    let others = others.into_iter();
    let mut found: Found = others.map(|pane| pane.read(programs.as_ref())).collect();
    found.extend(each_in_time(until, files, move |pane| pane.read(programs.as_ref())).await);
    found
}

/// Do work that can block, each piece on a thread of its own. The result lacks
/// what is late or got no thread.
async fn each_in_time<T: Send + 'static, R: Send + 'static>(
    until: Instant,
    items: Vec<T>,
    work: impl Fn(T) -> R + Send + Sync + 'static,
) -> Vec<R> {
    let work = Arc::new(work);
    let (send, done) = async_channel::unbounded();
    for item in items {
        let (send, work) = (send.clone(), work.clone());
        let _ = thread::Builder::new().spawn(move || {
            let _ = send.try_send(work(item));
        });
    }
    drop(send);
    let mut results = Vec::new();
    let left = || until.saturating_duration_since(Instant::now());
    while let Some(Ok(result)) = within(left(), done.recv()).await {
        results.push(result);
    }
    results
}

/// None if it takes too long.
pub(super) async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    let late = async {
        async_io::Timer::after(limit).await;
        None
    };
    futures_lite::future::or(async { Some(work.await) }, late).await
}

fn learn(found: Found, closing: bool, cx: &mut App) {
    for (page, found) in found {
        if let Some(found) = found {
            let _ = page.update(cx, |page, _| page.learn_agent(found, closing));
        }
    }
}

/// Holds a conversation while its program starts, across all windows.
struct Claim(Conversation);

static STARTING: Mutex<Vec<Conversation>> = Mutex::new(Vec::new());

impl Claim {
    fn take(conversation: &Conversation) -> Option<Self> {
        let mut starting = STARTING.lock().unwrap();
        if starting.iter().any(|other| other.same(conversation)) {
            return None;
        }
        starting.push(conversation.clone());
        Some(Self(conversation.clone()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        STARTING
            .lock()
            .unwrap()
            .retain(|other| !other.same(&self.0));
    }
}

fn already_running() -> String {
    tr(crate::feed::ALREADY_RUNNING).to_owned()
}

/// The program and its arguments, and whether they need no question. Nothing
/// here passes through a shell.
fn command(
    conversation: &Conversation,
    launchers: &Path,
    paths: &AgentPath,
    resolve: impl Fn(Kind, &str) -> Option<Agent>,
) -> Result<(Vec<String>, bool), String> {
    let mut known = true;
    let (name, program, extra) = if let Some(program) = conversation.argv.first() {
        let name = program_name(conversation);
        (name, program.clone(), vec![])
    } else if let Some(agent) =
        launcher::terminal::resumed(conversation, |id| resolve(Kind::Tui, id))
    {
        (agent.name, agent.program, agent.args)
    } else if conversation.acp().is_none() {
        // Never ask which agents have Chat here. That differs between systems,
        // and the entry of an ACP agent can have the same name.
        let agent = &conversation.agent;
        (terminal_name(agent), agent.clone(), vec![])
    } else {
        let resolve = |id: &str| resolve(Kind::Acp, id);
        let (agent, noted) = launcher::terminal::resumed_acp(conversation, resolve);
        known = noted;
        (agent.name, agent.program, agent.args)
    };
    let program = paths
        .find(&program)
        .and_then(|path| path.into_os_string().into_string().ok())
        .ok_or_else(|| {
            msg(
                "Install {} and add its directory to PATH, then reopen GladTerm.",
                &[&name],
            )
        })?;
    if !conversation.argv.is_empty() {
        let rest = conversation.argv[1..].iter().cloned();
        let argv = std::iter::once(program).chain(rest).collect();
        return Ok((argv, !conversation.unasked));
    }
    let directory = conversation.directory.to_string_lossy().into_owned();
    let resume = conversation.arguments().map(str::to_owned);
    let mut argv = Vec::new();
    if conversation.launcher {
        let acp = conversation.acp().is_some();
        let opencode = conversation.agent == "opencode";
        let helper = if acp || opencode {
            "acp"
        } else {
            &conversation.agent
        };
        let helper = launchers.join(format!("gladterm-{helper}{}", std::env::consts::EXE_SUFFIX));
        if !helper.is_file() {
            return Err(msg(
                "Reinstall GladTerm to restore {}.",
                &[&helper.display()],
            ));
        }
        argv.push(helper.to_string_lossy().into_owned());
        if acp {
            argv.extend(resume);
            argv.extend([directory, program]);
            argv.extend(extra);
            return Ok((argv, known));
        }
        if opencode {
            argv.push("--opencode".into());
        }
        argv.push(directory);
    }
    argv.push(program);
    argv.extend(resume);
    argv.extend(extra);
    Ok((argv, known))
}

/// Start the program of a conversation unless another program has it open.
async fn open(
    conversation: &Conversation,
    confirmed: Doubts,
    launchers: &Path,
    socket: &str,
    instance: Option<&str>,
    dims: (usize, usize),
) -> Result<wire::Session, Refusal> {
    let directory = conversation.directory.to_string_lossy();
    if !conversation.directory.is_dir() {
        return Err(msg("The folder {} no longer exists.", &[&directory]).into());
    }
    let paths = AgentPath::detect();
    let (argv, known_arguments) =
        command(conversation, launchers, &paths, |kind, id| kind.resolve(id))?;
    // The arguments of a running program can differ from those that
    // resume it. The service knows what each one reported.
    let reported = if conversation.argv.is_empty() {
        None
    } else {
        Some(wire::programs(socket).await.map_err(Refusal::Service)?)
    };
    let reported: Vec<_> = reported
        .iter()
        .flat_map(|list| list.programs.values())
        .collect();
    let elsewhere = reported
        .iter()
        .filter_map(|program| conversation_of(program))
        .any(|other| other.same(conversation));
    let known: Vec<_> = reported.iter().filter_map(|program| program.pid).collect();
    let mut running = conversation::running(conversation, &known);
    // A launcher that just started writes its note in a moment.
    for _ in 0..10 {
        if elsewhere || confirmed.elsewhere || running != Running::Unknown {
            break;
        }
        async_io::Timer::after(Duration::from_millis(100)).await;
        running = conversation::running(conversation, &known);
    }
    match running {
        _ if elsewhere => return Err(already_running().into()),
        Running::Elsewhere => return Err(already_running().into()),
        Running::Unknown | Running::No => {}
    }
    // Another program can have started since the user confirmed. Name all
    // doubts then, so that one more answer is enough.
    let doubts = Doubts {
        elsewhere: running == Running::Unknown,
        arguments: !known_arguments,
    };
    if !doubts.within(confirmed) {
        return Err(Refusal::Unsure(doubts));
    }
    let argv: Vec<_> = argv.iter().map(String::as_str).collect();
    let events = conversation.launcher.then_some(conversation.agent.as_str());
    wire::Session::spawn(
        socket,
        dims,
        instance,
        None,
        &argv,
        events,
        Some(&directory),
    )
    .await
    .map_err(Refusal::Service)
}

/// None while it is too early to tell. A hidden pane learns only later that its
/// program ended, perhaps after hours of work.
fn could_not_continue(exit: Option<&str>, after: Duration) -> Option<bool> {
    if after >= SETTLED {
        return Some(false);
    }
    exit.map(|status| status.starts_with("exit status: ") && status != "exit status: 0")
}

/// The last lines on the screen, where a program explains why it stopped.
fn last_lines(frame: &wire::Frame) -> Vec<String> {
    let mut lines: Vec<_> = frame
        .lines
        .iter()
        .map(|row| {
            let text: String = row.iter().map(|run| run.1.as_str()).collect();
            text.trim().chars().take(200).collect::<String>()
        })
        .filter(|line| !line.is_empty())
        .collect();
    lines.split_off(lines.len().saturating_sub(5))
}

impl Tabs {
    /// Conversations belong to programs and files on this computer.
    pub(super) fn can_resume(&self, cx: &App) -> bool {
        let preferences = cx.global::<Preferences>();
        preferences.restore_layout
            && preferences.resume_agents
            && self.launchers.is_some()
            && self.primary.host().is_none()
    }

    fn settled(&self) -> bool {
        !matches!(self.panel, Some(Panel::Busy | Panel::Closing))
    }

    pub(super) fn other_windows<'a>(&self, cx: &'a App) -> impl Iterator<Item = &'a Self> {
        // A window cannot be read during its own update.
        let own = self.resume.window;
        cx.windows()
            .into_iter()
            .filter(move |handle| Some(handle.window_id()) != own)
            .filter_map(|handle| handle.downcast::<Self>()?.read(cx).ok())
    }

    /// The panes of this service in all windows.
    fn own_pages<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a Entity<Client>> {
        std::iter::once(self)
            .chain(self.other_windows(cx))
            .flat_map(|tabs| &tabs.pages)
            .map(|(_, page)| page)
            .filter(|page| page.read(cx).route == self.primary)
    }

    // None leaves the saved layout alone, as without any agent.
    fn agents_to_save(&self, cx: &App) -> Option<(String, Vec<Pane>)> {
        if self.temporary
            || self.primary_instance.is_none()
            || !self.can_resume(cx)
            || !self.settled()
            // A window that is still loading would be saved without its tabs.
            || self.other_windows(cx).any(|tabs| !tabs.settled())
        {
            return None;
        }
        let checks: Vec<_> = self.own_pages(cx).map(|page| Pane::new(page, cx)).collect();
        let agents = self.resume.saves
            || self.tools.values().any(|i| matches!(i, Item::Agent(..)))
            || checks.iter().any(|pane| {
                matches!(pane.check, Check::Note(..) | Check::Process(..))
                    || pane.reported.is_some()
                    || (pane.page.upgrade()).is_some_and(|page| page.read(cx).agent.known.is_some())
            });
        agents.then(|| (self.primary.path().to_owned(), checks))
    }

    /// Learn what the agents of all windows show now, or for the last time if
    /// something closes. The task returns their panes, which may have left the
    /// window by then.
    pub(super) fn read_all_agents(
        &self,
        closing: bool,
        cx: &mut Context<Self>,
    ) -> Task<Vec<Entity<Client>>> {
        self.learn_in_time(self.own_pages(cx).cloned().collect(), closing, cx)
    }

    /// The same for panes that close. Their sessions must not end before the
    /// task does.
    pub(super) fn read_closing_agents(
        &self,
        keys: &HashSet<u64>,
        cx: &mut Context<Self>,
    ) -> Task<Vec<Entity<Client>>> {
        let closing = self.pages.iter().filter(|(key, _)| keys.contains(key));
        let own = closing.filter(|(_, page)| page.read(cx).route == self.primary);
        self.learn_in_time(own.map(|(_, page)| page.clone()).collect(), true, cx)
    }

    fn learn_in_time(
        &self,
        pages: Vec<Entity<Client>>,
        closing: bool,
        cx: &mut Context<Self>,
    ) -> Task<Vec<Entity<Client>>> {
        if !self.can_resume(cx) {
            return Task::ready(vec![]);
        }
        let checks = pages.iter().map(|page| Pane::new(page, cx)).collect();
        let found = look_in_time(self.primary.path().to_owned(), checks);
        let found = cx.background_spawn(found);
        cx.spawn(async move |_, cx| {
            let found = found.await;
            cx.update(|cx| learn(found, closing, cx));
            pages
        })
    }

    /// The same before a logout, which gives no window time to go on. Only one
    /// window of this program saves, together with the others.
    #[cfg(any(target_os = "macos", windows))]
    pub(super) fn learn_at_logout(cx: &mut App) {
        let windows = cx.windows();
        let mut windows = windows
            .iter()
            .filter_map(|w| w.downcast::<Self>()?.read(cx).ok());
        let Some(tabs) = windows
            .find(|tabs| !tabs.temporary && tabs.primary_instance.is_some() && tabs.can_resume(cx))
        else {
            return;
        };
        let checks = tabs.own_pages(cx).map(|page| Pane::new(page, cx)).collect();
        let look = look_in_time(tabs.primary.path().to_owned(), checks);
        // It has its own time limit and threads. A busy pool would add its own wait.
        learn(async_io::block_on(look), true, cx);
    }

    fn conversation_open(&self, conversation: &Conversation, cx: &App) -> bool {
        self.any_conversation(cx, |_, other| other.same(conversation))
    }

    pub(crate) fn any_conversation(
        &self,
        cx: &App,
        matches: impl Fn(&Client, &Conversation) -> bool,
    ) -> bool {
        let shows = |tabs: &Self| {
            tabs.pages.iter().any(|(_, page)| {
                let page = page.read(cx);
                page.frame.exit.is_none()
                    && !matches!(page.mode, Mode::Disconnected)
                    && page
                        .agent
                        .conversation()
                        .is_some_and(|other| matches(page, other))
            })
        };
        shows(self) || self.other_windows(cx).any(shows)
    }

    /// Continue a saved conversation for a command. The caller decides where to
    /// show it. The same checks apply as for a saved pane.
    pub(super) fn continue_conversation(
        &self,
        conversation: Conversation,
        closed_elsewhere: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Task<Result<wire::Session, Failure>>> {
        let launchers = self.launchers.clone().ok_or_else(|| {
            Failure::denied("This window cannot start agents. Use an installed GladTerm.")
        })?;
        let claim = (!self.conversation_open(&conversation, cx))
            .then(|| Claim::take(&conversation))
            .flatten()
            .ok_or_else(|| Failure::denied(already_running()))?;
        let socket = self.command_service()?;
        let instance = self
            .primary_instance
            .clone()
            .filter(|_| self.primary.host().is_none());
        let dims = grid::Metrics::configured(cx, None).dimensions(w.viewport_size(), cx);
        Ok(cx.background_spawn(async move {
            let _claim = claim;
            let confirmed = Doubts { elsewhere: closed_elsewhere, arguments: false };
            open(&conversation, confirmed, &launchers, &socket, instance.as_deref(), dims)
                .await
                .map_err(|refusal| match refusal {
                    Refusal::Reason(reason) => Failure::denied(reason),
                    Refusal::Service(e) => control::failure(e.into()),
                    Refusal::Unsure(Doubts { arguments: true, .. }) => Failure::denied(
                        "GladTerm does not know the arguments with which this conversation started. Open its saved tab and continue it there.",
                    ),
                    Refusal::Unsure(_) => Failure::new(
                        Code::Unknown,
                        "GladTerm cannot check whether this conversation is open in another program. Make sure that it is closed everywhere else and add --closed-elsewhere.",
                    ),
                })
        }))
    }

    fn waiting_agents(&self) -> impl Iterator<Item = (u64, &Arc<Sleeping>)> {
        self.local_visible().filter_map(|item| match item {
            Item::Agent(id, saved) if !self.resume.states.contains_key(id) => Some((*id, saved)),
            _ => None,
        })
    }

    /// Start the programs of saved panes that just became visible.
    pub(super) fn schedule_resume(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.waiting_agents().next().is_none() {
            return;
        }
        // Moving a view updates two windows at once. Look for the conversation
        // in the others only afterwards.
        cx.defer_in(w, |tabs, w, cx| {
            let resume = tabs.can_resume(cx);
            let waiting: Vec<_> = tabs
                .waiting_agents()
                .map(|(id, saved)| (id, saved.clone()))
                .collect();
            for (id, saved) in waiting {
                if !resume {
                    // The user can still start it or open a shell.
                    let reason = format!("{}: {}", tr("Continue agent conversations"), tr("Off"));
                    tabs.resume.states.insert(id, State::Failed(reason, vec![]));
                    continue;
                }
                tabs.resume_agent(id, saved, Doubts::default(), w, cx);
            }
            cx.notify();
        });
    }

    fn resume_agent(
        &mut self,
        id: u64,
        saved: Arc<Sleeping>,
        confirmed: Doubts,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fail = |tabs: &mut Self, reason: String| {
            tabs.resume.states.insert(id, State::Failed(reason, vec![]));
        };
        let conversation = saved.conversation.clone();
        if !conversation.valid() {
            let reason = tr("The saved conversation ID is not valid, so GladTerm did not use it.");
            return fail(self, reason.to_owned());
        }
        let Some(launchers) = self.launchers.clone() else {
            return;
        };
        let claim = if self.conversation_open(&conversation, cx) {
            None
        } else {
            Claim::take(&conversation)
        };
        let Some(claim) = claim else {
            return fail(self, already_running());
        };
        self.resume.states.insert(id, State::Starting);
        let path = self.primary.path().to_owned();
        let instance = self.primary_instance.clone();
        let metrics = grid::Metrics::configured(cx, Some(saved.font.into()));
        let dims = metrics.dimensions(w.viewport_size(), cx);
        let socket = path.clone();
        let job = cx.background_spawn(async move {
            open(
                &conversation,
                confirmed,
                &launchers,
                &socket,
                instance.as_deref(),
                dims,
            )
            .await
        });
        cx.spawn_in(w, async move |this, cx| {
            let (mut session, refusal) = match job.await {
                Ok(session) => (Some(session), None),
                Err(refusal) => (None, Some(refusal)),
            };
            let _ = this.update_in(cx, |tabs, w, cx| {
                tabs.resume.states.remove(&id);
                let key = tabs.tools.iter().find_map(|(&key, item)| {
                    matches!(item, Item::Agent(other, _) if *other == id).then_some(key)
                });
                if let Some(key) = key {
                    if let Some(session) = session.take() {
                        tabs.wake(key, saved, session, w, cx);
                    } else if let Some(refusal) = refusal {
                        tabs.resume.states.insert(id, refusal.into());
                    }
                }
                // An empty window waited for this program.
                tabs.close_vacant(w, cx);
                cx.notify();
            });
            // Its pane or the whole window closed while the program started.
            if let Some(session) = session {
                let (instance, id) = (session.instance.clone(), session.id);
                drop(session);
                cx.background_spawn(async move {
                    let end = wire::End::Explicit;
                    let _ = wire::Session::end_detached(&path, &instance, id, end).await;
                })
                .await;
            }
            drop(claim);
        })
        .detach();
    }

    /// Put the terminal where the saved pane was, without taking the keyboard
    /// from another view.
    fn wake(
        &mut self,
        key: u64,
        saved: Arc<Sleeping>,
        session: wire::Session,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tools.remove(&key);
        let focus = w
            .focused(cx)
            .filter(|focus| self.panel.is_some() || *focus != self.panel_focus);
        let settings = Settings {
            rich: saved.chat,
            metrics: grid::Metrics::configured(cx, Some(saved.font.into())),
        };
        self.push(key, self.primary.clone(), session, settings, w, cx);
        if self
            .groups
            .get(self.group)
            .is_some_and(|g| g.selected == key)
        {
            self.select_view(key, w, cx);
            if let Some(focus) = focus {
                w.focus(&focus, cx);
            }
        } else {
            self.refresh_layout(w, cx);
        }
        self.watch_resumed(key, saved, w, cx);
    }

    /// The last page continues this conversation. Keep it, and offer it again if
    /// the program stops at once.
    pub(super) fn watch_resumed(
        &mut self,
        key: u64,
        saved: Arc<Sleeping>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = self.pages.last().unwrap().1.clone();
        page.update(cx, |page, _| {
            page.launched = Launch::of(&saved.conversation);
            page.agent = Memory {
                known: Some(saved.conversation.clone()),
                ..Default::default()
            };
            if !saved.chat
                && let Some(chat) = &mut page.chat
            {
                chat.open_when_ready = false;
            }
            page.agent.resumed = Some(Resumed {
                at: Instant::now(),
                saved,
                _watch: None,
            });
        });
        self.follow_resumed(key, &page, w, cx);
    }

    /// Look after a program that just continued, here instead of in the window
    /// from which its pane came.
    pub(super) fn follow_resumed(
        &self,
        key: u64,
        page: &Entity<Client>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if page.read(cx).agent.resumed.is_none() {
            return;
        }
        let watch = cx.observe_in(page, w, move |tabs, page, w, cx| {
            tabs.check_resumed(key, &page, w, cx);
        });
        page.update(cx, |page, _| {
            if let Some(resumed) = &mut page.agent.resumed {
                resumed._watch = Some(watch);
            }
        });
        // It can have stopped before anybody watched it.
        let page = page.clone();
        cx.defer_in(w, move |tabs, w, cx| tabs.check_resumed(key, &page, w, cx));
    }

    fn check_resumed(
        &mut self,
        key: u64,
        page: &Entity<Client>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = page.read(cx);
        let Some(resumed) = &client.agent.resumed else {
            return;
        };
        let saved = resumed.saved.clone();
        let exit = client.frame.exit.as_deref();
        let Some(failed) = could_not_continue(exit, resumed.at.elapsed()) else {
            return;
        };
        // Replacing the pane would drop a message the user has begun.
        let failed = failed && !client.conversation.has_draft(cx);
        let index = self.pages.iter().position(|(k, p)| *k == key && p == page);
        let Some(index) = index.filter(|_| failed) else {
            return page.update(cx, |page, _| page.agent.resumed = None);
        };
        let reason = msg(
            "{} could not continue this conversation. It may have been deleted.",
            &[&saved.title],
        );
        let output = last_lines(&client.frame);
        let focused = client.focus.contains_focused(w, cx);
        let ended = client.view.end(wire::End::Explicit);
        page.update(cx, |page, cx| {
            page.agent.forget();
            page.agent.resumed = None;
            page.hide(w, cx);
        });
        let (_, page) = self.pages.remove(index);
        // Dropping the page cancels a request that is still on its way.
        cx.spawn(async move |_, _| {
            let _ = ended.await;
            drop(page);
        })
        .detach();
        self.last_terminal = self.last_terminal.filter(|last| *last != key);
        let selected = self.groups.get(self.group).map(|g| g.selected);
        self.current = self.pages.iter().position(|p| Some(p.0) == selected);
        let item = Item::agent((*saved).clone());
        if let Item::Agent(id, _) = &item {
            self.resume
                .states
                .insert(*id, State::Failed(reason, output));
        }
        self.tools.insert(key, item);
        self.title(w, cx);
        self.refresh_layout(w, cx);
        if focused {
            w.focus(&self.panel_focus, cx);
        }
    }

    fn retry_agent(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        if self.panel.is_none() && matches!(self.resume.states.get(&id), Some(State::Failed(..))) {
            self.start_saved(id, Doubts::default(), w, cx);
        }
    }

    /// The user knows that no other program has the conversation open, or agrees
    /// to the arguments in Settings or to the reported command.
    fn continue_here(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(confirmed) = self.resume.asked(id) else {
            return;
        };
        if self.panel.is_none() {
            self.start_saved(id, confirmed, w, cx);
        }
    }

    fn start_saved(&mut self, id: u64, confirmed: Doubts, w: &mut Window, cx: &mut Context<Self>) {
        let saved = self.tools.values().find_map(|item| match item {
            Item::Agent(other, saved) if *other == id => Some(saved.clone()),
            _ => None,
        });
        if let Some(saved) = saved {
            self.resume_agent(id, saved, confirmed, w, cx);
            cx.notify();
        }
    }

    /// Enter tries again in a pane that could not continue.
    pub(super) fn retry_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.key != "enter"
            || event.keystroke.modifiers != Modifiers::default()
            || event.is_held
            || !self.panel_focus.is_focused(w)
        {
            return false;
        }
        let selected = self.groups.get(self.group).map(|g| g.selected);
        let Some(Item::Agent(id, _)) = selected.and_then(|key| self.tools.get(&key)) else {
            return false;
        };
        self.retry_agent(*id, w, cx);
        true
    }

    /// The saved pane stays, so its conversation can still be continued later.
    fn shell_instead(&mut self, directory: &Path, w: &mut Window, cx: &mut Context<Self>) {
        if self.panel.is_some() {
            return;
        }
        let directory = directory.to_str().map(str::to_owned);
        cx.spawn_in(w, async move |tabs, cx| {
            let cwd = existing(directory, cx).await;
            let _ = tabs.update_in(cx, |tabs, w, cx| {
                if tabs.panel.is_none() {
                    let launch = control::Launch {
                        cwd,
                        ..Default::default()
                    };
                    tabs.connect_with(None, Placement::Tab, Some(launch), w, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn render_sleeping(
        &self,
        id: u64,
        saved: &Arc<Sleeping>,
        cx: &Context<Self>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let muted = |text: String| {
            div()
                .max_w(px(560.))
                .text_center()
                .text_color(rgb(ui.muted))
                .child(crate::speech::text(text))
        };
        // Everything but the buttons scrolls, so they stay in a small pane.
        let body = |about: Div, scroll: Option<&ScrollHandle>| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_4()
                .text_size(ui_text(cx))
                .text_color(rgb(ui.text))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id("about-conversation")
                                .min_h_0()
                                .overflow_y_scroll()
                                .when_some(scroll, |area, scroll| area.track_scroll(scroll))
                                .child(about),
                        )
                        .children(scroll.map(|scroll| crate::scrollbar::always(scroll, cx))),
                )
        };
        let about = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(saved.mark(36.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(crate::speech::text(escaped(&saved.title))),
            )
            .child(muted(escaped(
                &saved.conversation.directory.to_string_lossy(),
            )));
        let both;
        let argv = saved.conversation.argv.iter().map(String::as_str);
        let command = [escaped(&shlex::try_join(argv).unwrap_or_default())];
        let (reason, output, unsure) = match self.resume.states.get(&id) {
            Some(State::Failed(reason, output)) => (reason.as_str(), output.as_slice(), None),
            Some(State::Unsure(doubts, scroll)) => {
                let elsewhere = tr(
                    "GladTerm cannot check whether this conversation is open in another program. Continue only if it is closed everywhere else.",
                );
                let reported = doubts.arguments && !saved.conversation.argv.is_empty();
                let arguments = tr(if reported {
                    "An agent asks for permission"
                } else {
                    "GladTerm does not know the arguments with which this conversation started. It continues with those in Settings."
                });
                both = format!("{elsewhere}\n\n{arguments}");
                let reason = match doubts {
                    Doubts {
                        arguments: false, ..
                    } => elsewhere,
                    Doubts {
                        elsewhere: false, ..
                    } => arguments,
                    _ => both.as_str(),
                };
                let command = if reported { &command[..] } else { &[] };
                (reason, command, Some(scroll))
            }
            Some(State::Starting) | None => {
                let about = about.child(muted(tr("Continuing the conversation…").to_owned()));
                return body(about, None);
            }
        };
        let directory = saved.conversation.directory.clone();
        let about = about
            .child(
                div()
                    .max_w(px(560.))
                    .text_center()
                    .child(crate::speech::news(reason.to_owned())),
            )
            .when(!output.is_empty(), |about| {
                about.child(
                    div()
                        .max_w(px(640.))
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(ui.panel))
                        .text_color(rgb(ui.muted))
                        .font(crate::fonts::Face::Terminal.current(cx))
                        .children(output.iter().map(|line| div().child(line.clone()))),
                )
            });
        body(about, unsure).child(
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap_3()
                .child(if unsure.is_some() {
                    picker::button(ui, "Continue here")
                        .on_click(cx.listener(move |t, _, w, cx| t.continue_here(id, w, cx)))
                } else {
                    picker::button(ui, "Try again")
                        .on_click(cx.listener(move |t, _, w, cx| t.retry_agent(id, w, cx)))
                })
                .child(
                    picker::button(ui, "Open a shell").on_click(
                        cx.listener(move |t, _, w, cx| t.shell_instead(&directory, w, cx)),
                    ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(id: &str) -> Conversation {
        Conversation {
            agent: "claude".into(),
            entry: String::new(),
            unasked: false,
            id: id.into(),
            argv: vec![],
            directory: "/tmp".into(),
            launcher: true,
        }
    }

    fn installed(bin: &Path, name: &str) -> String {
        let file = bin.join(gladterm_control::program_name(name));
        file.into_os_string().into_string().unwrap()
    }

    fn install(bin: &Path, names: &[&str]) {
        for name in names {
            let file = installed(bin, name);
            std::fs::write(&file, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::Permissions::from_mode(0o700);
                std::fs::set_permissions(&file, mode).unwrap();
            }
        }
    }

    #[test]
    fn a_resumed_conversation_gets_the_options_of_its_entry() {
        let bin = tempfile::tempdir().unwrap();
        let helpers = ["gladterm-claude", "gladterm-codex", "gladterm-acp"];
        install(bin.path(), &helpers);
        install(bin.path(), &["claude", "codex", "opencode", "agy"]);
        let path = |name: &str| installed(bin.path(), name);
        let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
        let argv = |agent: &str, entry: &str, args: &str| {
            let saved = Conversation {
                agent: agent.into(),
                entry: entry.into(),
                // These have only an option that skips questions.
                unasked: matches!(agent, "opencode" | "agy"),
                launcher: agent != "agy",
                ..conversation(id)
            };
            let own = Agent {
                id: "own".into(),
                program: agent.into(),
                args: shlex::split(args).unwrap(),
                ..Default::default()
            };
            let resolve = |_, id: &str| Some(own.clone()).filter(|own| own.id == id);
            let paths = AgentPath::only(bin.path());
            let (argv, known) = command(&saved, bin.path(), &paths, resolve).unwrap();
            assert!(known);
            argv
        };
        for (agent, helper, options, prompt) in [
            (
                "claude",
                vec![path("gladterm-claude"), "/tmp".into(), path("claude")],
                "--model opus --add-dir a b",
                "--model opus /review",
            ),
            (
                "codex",
                vec![path("gladterm-codex"), "/tmp".into(), path("codex")],
                "-m gpt --sandbox=read-only",
                "resume --last",
            ),
            (
                "opencode",
                vec![
                    path("gladterm-acp"),
                    "--opencode".into(),
                    "/tmp".into(),
                    path("opencode"),
                ],
                "--auto",
                "--auto --prompt x",
            ),
            (
                "agy",
                vec![path("agy")],
                "--dangerously-skip-permissions",
                "--dangerously-skip-permissions --conversation x",
            ),
        ] {
            let resume = match agent {
                "claude" => "--resume",
                "codex" => "resume",
                "agy" => "--conversation",
                _ => "--session",
            };
            let mut plain = helper;
            plain.extend([resume.to_owned(), id.to_owned()]);
            let mut full = plain.clone();
            full.extend(options.split(' ').map(str::to_owned));
            assert_eq!(argv(agent, "own", options), full);
            assert_eq!(argv(agent, "own", prompt), plain);
            // Typed in a shell, saved by an earlier version, or removed.
            for entry in ["", "gone"] {
                assert_eq!(argv(agent, entry, options), plain);
            }
        }
    }

    #[test]
    fn a_terminal_conversation_never_gets_acp_arguments() {
        let bin = tempfile::tempdir().unwrap();
        let paths = AgentPath::only(bin.path());
        // The others have no Chat for their terminal on any system, like
        // Antigravity outside Linux.
        for agent in ["agy", "cline", "cursor-agent"] {
            install(bin.path(), &[agent]);
            let saved = Conversation {
                agent: agent.into(),
                launcher: false,
                ..conversation("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01")
            };
            let entry = Kind::Acp.preset(agent).unwrap();
            assert!(!entry.args.is_empty());
            let resolve = |kind, _: &str| (kind == Kind::Acp).then(|| entry.clone());
            let (argv, known) = command(&saved, bin.path(), &paths, resolve).unwrap();
            let [option, id] = saved.arguments();
            assert_eq!(argv, [&*installed(bin.path(), agent), option, id]);
            assert!(known);
        }
    }

    #[test]
    fn a_resumed_acp_conversation_gets_only_known_arguments() {
        let bin = tempfile::tempdir().unwrap();
        install(bin.path(), &["gladterm-acp", "agy", "mine"]);
        let resume = |id: &str, args: &str, entry: &str, unasked| {
            let saved = Conversation {
                agent: format!("acp:{id}"),
                entry: entry.into(),
                unasked,
                ..conversation("session-1")
            };
            let agent = Agent {
                program: id.into(),
                args: shlex::split(args).unwrap(),
                ..Default::default()
            };
            let paths = AgentPath::only(bin.path());
            let resolve = |kind, _: &str| (kind == Kind::Acp).then(|| agent.clone());
            let (argv, known) = command(&saved, bin.path(), &paths, resolve).unwrap();
            let start = [
                installed(bin.path(), "gladterm-acp"),
                "--resume".into(),
                "session-1".into(),
                "/tmp".into(),
                installed(bin.path(), id),
            ];
            assert_eq!(argv[..5], start);
            (argv[5..].join(" "), known)
        };
        let usual = || ("acp --process-per-session".to_owned(), true);
        let own = |known| ("--acp --dangerously-skip-permissions".to_owned(), known);
        assert_eq!(
            resume("agy", "acp -x", "acp:agy", false),
            ("acp -x".into(), true)
        );
        // `gladterm run agy --acp`, or a file of an earlier version.
        assert_eq!(resume("agy", "acp -x", "", false), usual());
        // Settings skip questions only since the conversation started.
        assert_eq!(
            resume(
                "agy",
                "--acp --dangerously-skip-permissions",
                "acp:agy",
                false
            ),
            usual()
        );
        assert_eq!(
            resume(
                "agy",
                "--acp --dangerously-skip-permissions",
                "acp:agy",
                true
            ),
            own(true)
        );
        // Nobody knows the original arguments of an agent of the user.
        assert_eq!(
            resume("mine", "--acp --dangerously-skip-permissions", "", false),
            own(false)
        );
        assert_eq!(
            resume(
                "mine",
                "--acp --dangerously-skip-permissions",
                "acp:mine",
                false
            ),
            own(false)
        );
        assert_eq!(
            resume(
                "mine",
                "--acp --dangerously-skip-permissions",
                "acp:mine",
                true
            ),
            own(true)
        );
    }

    #[test]
    fn a_report_names_its_agent_in_the_form_of_the_system() {
        let folder = std::env::temp_dir();
        let path = folder.join(gladterm_control::program_name("pi"));
        let shouted = "PI.EXE".to_owned();
        for program in [
            // Windows reports the case in which somebody typed it.
            if cfg!(windows) {
                shouted
            } else {
                "pi".to_owned()
            },
            "pi".to_owned(),
            gladterm_control::program_name("pi"),
            path.into_os_string().into_string().unwrap(),
        ] {
            let mut report = wire::Program {
                argv: vec![program, "--session".into(), "a".into()],
                directory: Some(folder.clone()),
                pid: None,
                started: vec![],
            };
            let found = conversation_of(&report).unwrap();
            assert_eq!(program_name(&found), "pi");
            // The program starts again exactly as it asked.
            assert_eq!(found.argv, report.argv);
            report.argv[0] = "vim".into();
            assert_eq!(conversation_of(&report), None);
        }
    }

    #[test]
    fn only_what_the_session_started_with_continues_without_a_click() {
        let words = |line: &str| shlex::split(line).unwrap();
        for (started, argv) in [
            ("/bin/pi", "pi"),
            ("/bin/pi", "pi --session 'one two'"),
            (
                "/bin/pi",
                "pi --session=1 --model m --provider p --thinking high",
            ),
            ("/bin/pi", "/bin/pi --continue"),
            (
                "/home/a/.local/share/claude/versions/2.1.9 --verbose",
                "/home/a/.local/share/claude/versions/2.1.9 --resume 1",
            ),
            // The user chose these for this session.
            ("pi --yolo -e a.ts", "pi --yolo -e a.ts --session 1"),
            ("pi --resume --yolo", "pi --resume --yolo"),
            // An older service does not say how it started the terminal.
            ("", "pi --session 1"),
        ] {
            assert!(continues(&words(started), &words(argv)), "{argv}");
        }
        for (started, argv) in [
            ("/bin/pi", "/tmp/pi --session 1"),
            ("/bin/pi", "/bin/../bin/pi"),
            ("", "/bin/pi"),
            ("/bin/pi", "pi --yolo"),
            ("/bin/pi", "pi --session 1 --yolo"),
            ("/bin/pi", "pi --session --yolo"),
            ("pi --session", "pi --session --yolo"),
            ("/bin/pi", "pi --session 1 'delete it'"),
            ("/bin/pi", "pi --thinking 'delete it'"),
            ("/bin/pi", "pi --resume 'delete it'"),
            ("pi --resume", "pi --resume 'delete it'"),
            ("/bin/pi", "pi --continue=x"),
            ("/bin/pi", "pi -c sandbox_mode=danger-full-access"),
            ("pi -e a.ts", "pi -e b.ts"),
            ("/bin/pi", ""),
        ] {
            assert!(!continues(&words(started), &words(argv)), "{argv}");
        }
    }

    #[test]
    fn a_report_that_asks_for_more_waits_for_a_click() {
        let bin = tempfile::tempdir().unwrap();
        install(bin.path(), &["pi"]);
        let paths = AgentPath::only(bin.path());
        for (option, asks) in [("--continue", false), ("--yolo", true)] {
            let report = wire::Program {
                pid: None,
                argv: vec!["pi".into(), option.into()],
                directory: Some(bin.path().into()),
                started: vec!["/bin/pi".into()],
            };
            let saved = saved_from(&report).unwrap();
            assert_eq!(saved.unasked, asks);
            let (argv, known) = command(&saved, bin.path(), &paths, |_, _| None).unwrap();
            assert_eq!(argv, [installed(bin.path(), "pi"), option.into()]);
            assert_eq!(known, !asks);
        }
    }

    #[test]
    fn a_pane_that_left_keeps_only_a_starting_program() {
        let agent = || Item::agent(Sleeping::new(conversation("a"), true, 14));
        let id = |item: &Item| match item {
            Item::Agent(id, _) => *id,
            _ => unreachable!(),
        };
        let failed = || State::Failed("Gone".into(), vec!["output".into()]);
        let (mut here, mut there) = (Resume::default(), Resume::default());
        for state in [failed(), Refusal::Unsure(Doubts::default()).into()] {
            let item = agent();
            here.states.insert(id(&item), state);
            here.forget(Some(&item));
        }
        assert!(here.states.is_empty());
        let item = agent();
        here.states.insert(id(&item), State::Starting);
        here.forget(Some(&item));
        assert!(here.starts(&item) && here.starting());
        // Another window shows the same reason and starts nothing by itself.
        let item = agent();
        here.states.insert(id(&item), failed());
        assert!(!here.starts(&item));
        here.hand_over(&item, &mut there);
        assert!(!here.states.contains_key(&id(&item)));
        assert!(matches!(
            there.states.get(&id(&item)),
            Some(State::Failed(..))
        ));
    }

    #[test]
    fn work_that_hangs_ends_without_a_result() {
        let hung = within(Duration::from_millis(10), std::future::pending::<()>());
        assert_eq!(async_io::block_on(hung), None);
        assert_eq!(async_io::block_on(within(CLOSING, async { 1 })), Some(1));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_doubt_that_appears_after_the_answer_is_asked_again() {
        let folder = tempfile::tempdir().unwrap();
        install(folder.path(), &["gladterm-acp"]);
        // An agent of the user whose arguments nobody noted.
        let saved = Conversation {
            agent: "acp:sleep".into(),
            directory: folder.path().into(),
            ..conversation("1")
        };
        // It also runs in the same folder, and nobody knows what it shows.
        let mut other = std::process::Command::new("sleep")
            .arg("60")
            .current_dir(folder.path())
            .spawn()
            .unwrap();
        // The user answers what the pane showed before.
        let mut resume = Resume::default();
        let shown = Doubts {
            arguments: true,
            ..Doubts::default()
        };
        resume.states.insert(1, Refusal::Unsure(shown).into());
        let confirmed = resume.asked(1).unwrap();
        let socket = folder.path().join("none");
        let result = async_io::block_on(open(
            &saved,
            confirmed,
            folder.path(),
            socket.to_str().unwrap(),
            None,
            (80, 24),
        ));
        other.kill().unwrap();
        other.wait().unwrap();
        // The pane names both, and the next answer is enough.
        resume.states.insert(1, result.err().unwrap().into());
        let confirmed = resume.asked(1).unwrap();
        assert!(confirmed.elsewhere && confirmed.arguments);
    }

    #[test]
    fn a_typed_agent_gets_no_entry_after_restarts() {
        // What a pane learns when its program reports the conversation, and what
        // the next window takes from the saved one.
        let restart = |launch: Option<Launch>| {
            let mut found = conversation("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01");
            if let Some(launch) = &launch {
                launch.record(&mut found);
            }
            let file = serde_json::to_string(&found).unwrap();
            let saved: Conversation = serde_json::from_str(&file).unwrap();
            (Launch::of(&saved), saved)
        };
        let mut typed = None;
        let started = Launch {
            entry: "claude".into(),
            unasked: true,
        };
        let mut menu = Some(started.clone());
        for _ in 0..3 {
            let saved;
            (typed, saved) = restart(typed);
            assert!(typed.is_none() && saved.entry.is_empty() && !saved.unasked);
            menu = restart(menu).0;
            assert_eq!(menu.as_ref(), Some(&started));
        }
        // The entry of another program says nothing about this agent.
        let other = Launch {
            entry: "codex".into(),
            unasked: true,
        };
        assert_eq!(restart(Some(other)).0, None);
    }

    #[test]
    fn only_a_claude_with_the_usual_configuration_continues() {
        use crate::platform::transcript::HOME;
        let root = tempfile::tempdir().unwrap();
        let [usual, other, link] = [".claude", ".claude-work", "link"].map(|n| root.path().join(n));
        let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
        let check = |home: Option<&PathBuf>, continues: bool| {
            let note = Note {
                id: Some(id.into()),
                directory: root.path().into(),
                home: home.map(|home| home.to_str().unwrap().to_owned()),
            };
            note.write(root.path()).unwrap();
            let check = || Check::Note(root.path().to_owned(), "claude".into());
            let found = check().read().unwrap();
            assert_eq!(found.is_some(), continues, "{home:?}");
            // The user can still learn its ID.
            assert_eq!(check().shown().unwrap().id, id);
        };
        HOME.set(Some(usual.clone()));
        // An older launcher does not name its folder.
        check(None, true);
        // Neither folder exists yet.
        check(Some(&usual), true);
        check(Some(&other), false);
        for folder in [&usual, &other] {
            std::fs::create_dir(folder).unwrap();
        }
        check(Some(&other), false);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&usual, &link).unwrap();
            check(Some(&link), true);
            HOME.set(Some(link));
            check(Some(&usual), true);
            check(Some(&other), false);
        }
        #[cfg(windows)]
        check(Some(&link), false);
        HOME.set(None);
    }

    #[test]
    fn a_note_missing_once_keeps_the_conversation() {
        let mut memory = Memory::default();
        let one = conversation("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01");
        memory.learn(Some(one.clone()), false);
        memory.learn(None, false);
        assert_eq!(memory.conversation(), Some(&one));
        memory.learn(None, false);
        assert_eq!(memory.conversation(), None);
        memory.learn(Some(one.clone()), false);
        memory.learn(None, true);
        assert_eq!(memory.conversation(), None);
        // Closing the window at once must not lose what was just continued.
        memory.known = Some(one.clone());
        let resumed = |at| Resumed {
            at,
            saved: Sleeping::new(one.clone(), false, 14).into(),
            _watch: None,
        };
        memory.resumed = Some(resumed(Instant::now()));
        memory.learn(None, true);
        assert_eq!(memory.conversation(), Some(&one));
        memory.resumed = Instant::now().checked_sub(SETTLED).map(resumed);
        memory.learn(None, true);
        assert_eq!(memory.conversation(), None);
        memory.learn(Some(one.clone()), false);
        memory.forget();
        memory.learn(Some(one), false);
        assert_eq!(memory.conversation(), None);
    }

    #[test]
    fn a_file_that_hangs_holds_back_only_its_own_pane() {
        let (stuck, never) = async_channel::bounded::<()>(1);
        let read = move |pane| {
            if pane == 1 {
                let _ = never.recv_blocking();
            }
            pane
        };
        let until = Instant::now() + Duration::from_millis(500);
        let mut found = async_io::block_on(each_in_time(until, vec![1, 2, 3], read));
        found.sort_unstable();
        assert_eq!(found, [2, 3]);
        drop(stuck);
    }

    #[test]
    fn only_an_early_failure_takes_the_terminal_away() {
        let early = Duration::from_secs(3);
        assert_eq!(could_not_continue(None, early), None);
        assert_eq!(
            could_not_continue(Some("exit status: 1"), early),
            Some(true)
        );
        assert_eq!(
            could_not_continue(Some("exit status: 0"), early),
            Some(false)
        );
        for exit in [None, Some("exit status: 1")] {
            assert_eq!(could_not_continue(exit, SETTLED), Some(false));
        }
    }

    #[test]
    fn only_one_window_starts_a_conversation() {
        let one = conversation("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f02");
        let claim = Claim::take(&one).unwrap();
        assert!(Claim::take(&one).is_none());
        drop(claim);
        assert!(Claim::take(&one).is_some());
    }
}
