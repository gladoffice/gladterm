//! Continue agent conversations whose processes ended with the service or the
//! computer. A saved pane starts its program only when it first becomes visible.
use super::{
    Client, Mode, Panel, Placement, Settings, Tabs, control, docks::Item, grid, launcher, picker,
    wire,
};
use crate::{
    agents::{Agent, Kind, Launch},
    chat::Harness,
    feed::Location,
    i18n::{msg, tr},
    platform::{
        conversation::{self, Running},
        process,
        transcript::Claude,
    },
    theme::{Preferences, Theme, ui_text},
};
use gladterm_control::{
    AgentPath, Conversation, Note,
    commands::{Code, Failure},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, Subscription, Task, WeakEntity,
    Window, WindowId, div, prelude::*, px, rgb,
};
use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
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
        } else if let Some(harness) = Harness::lookup(&conversation.agent) {
            harness.title().to_owned()
        } else {
            let name = conversation.acp().unwrap_or(&conversation.agent);
            Kind::Acp.name(name).unwrap_or_else(|| name.to_owned())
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
    // None keeps the known conversation.
    pub fn read(self) -> Option<Option<Conversation>> {
        let found = match self {
            Self::Keep => return None,
            Self::Gone => None,
            Self::Note(events, agent) => Note::read(&events).and_then(|note| {
                Some(Conversation {
                    agent,
                    entry: String::new(),
                    unasked: false,
                    id: note.id?,
                    argv: vec![],
                    directory: note.directory,
                    launcher: true,
                })
            }),
            Self::Process(pid, agent) => {
                let found = if agent == "claude" {
                    Claude::conversation(pid)
                        .ok()?
                        .map(|(id, directory)| (id, directory.into()))
                } else if agent == "codex" {
                    conversation::codex_thread(pid)?.zip(process::working_directory(pid).ok())
                } else {
                    None
                };
                found.map(|(id, directory)| Conversation {
                    agent,
                    entry: String::new(),
                    unasked: false,
                    id,
                    argv: vec![],
                    directory,
                    launcher: false,
                })
            }
        };
        Some(found.filter(Conversation::valid))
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
        if self.route.host().is_some() || self.view.watching() || self.frame.exit.is_some() {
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
                Some(list) => Some(list.programs.get(&id).and_then(conversation_of)),
            };
        }
        (self.page, found)
    }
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

/// None if the service gave no answer.
async fn reports(path: &str, panes: &[Pane]) -> Option<wire::Programs> {
    if panes.iter().all(|pane| pane.reported.is_none()) {
        return None;
    }
    let late = async {
        async_io::Timer::after(Duration::from_secs(1)).await;
        None
    };
    futures_lite::future::or(async { wire::programs(path).await.ok() }, late).await
}

/// Why only a click continues a conversation, or what the user confirmed.
#[derive(Clone, Copy)]
struct Doubts {
    /// It could be open in another program.
    elsewhere: bool,
    /// Nobody noted the arguments of an agent that the user added.
    arguments: bool,
}

impl Doubts {
    const NONE: Self = Self {
        elsewhere: false,
        arguments: false,
    };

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
            Refusal::Unsure(doubt) => Self::Unsure(doubt),
            Refusal::Reason(reason) => Self::Failed(reason, vec![]),
            Refusal::Service(e) => Self::Failed(e.to_string(), vec![]),
        }
    }
}

enum State {
    Starting,
    Failed(String, Vec<String>),
    Unsure(Doubts),
}

#[derive(Default)]
pub(super) struct Resume {
    states: HashMap<u64, State>,
    saved: Option<Vec<u8>>,
    /// Counts the saves of closing windows and restarts, which are newer.
    closings: usize,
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
                // Every window saves, but one look finds the agents of all.
                let found = if first_look(&path, Instant::now()) {
                    cx.background_spawn(look(path, checks)).await
                } else {
                    vec![]
                };
                let snapshot = this.update_in(cx, |tabs, w, cx| -> std::io::Result<_> {
                    learn(found, false, cx);
                    if !tabs.settled() {
                        return Ok(None);
                    }
                    let snapshot = tabs.snapshot(w, cx)?;
                    let closings = tabs.resume.closings;
                    let saved = &mut tabs.resume.saved;
                    Ok(snapshot
                        .filter(|new| saved.is_none() || *saved != new.data)
                        // Until the write ends, nobody knows what the file holds.
                        .map(|new| (new, saved.take(), closings)))
                });
                let result = match snapshot {
                    Ok(Ok(Some((new, old, closings)))) => {
                        let write = cx.background_spawn(async move { (new.store(), new.data) });
                        let (result, data) = write.await;
                        let _ = this.update(cx, |tabs, _| {
                            tabs.resume.stored(closings, &result, data, old);
                        });
                        result.map(drop)
                    }
                    Ok(Err(e)) => Err(e),
                    Ok(Ok(None)) | Err(_) => Ok(()),
                };
                if let Err(e) = result {
                    eprintln!("Cannot save the open conversations. {e}");
                }
            }
        }));
    }

    /// Note what the file holds after a save, unless a newer one is on its way.
    fn stored(
        &mut self,
        closings: usize,
        result: &io::Result<bool>,
        data: Option<Vec<u8>>,
        old: Option<Vec<u8>>,
    ) {
        if self.closings == closings && self.saved.is_none() {
            self.saved = match result {
                Ok(true) => data,
                Ok(false) => None,
                Err(_) => old,
            };
        }
    }

    /// This window ends the program if its pane is gone by the time it runs.
    pub fn starting(&self) -> bool {
        let mut states = self.states.values();
        states.any(|state| matches!(state, State::Starting))
    }

    /// The doubts that this pane shows. An answer covers no others.
    fn asked(&self, id: u64) -> Option<Doubts> {
        match self.states.get(&id)? {
            State::Unsure(doubts) => Some(*doubts),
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

/// Whether no window looked at the agents of this service for a while.
fn first_look(service: &str, now: Instant) -> bool {
    static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    // The timers of the windows are not in step.
    let recent = SAVE * 9 / 10;
    if let Some((path, time)) = &*last
        && path == service
        && now.saturating_duration_since(*time) < recent
    {
        return false;
    }
    *last = Some((service.to_owned(), now));
    true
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
    let (files, others): (Vec<_>, Vec<_>) = checks
        .into_iter()
        .partition(|pane| matches!(pane.check, Check::Note(..) | Check::Process(..)));
    let others = others.into_iter();
    let mut found: Found = others.map(|pane| pane.read(programs.as_ref())).collect();
    found.extend(each_in_time(until, files, move |pane| pane.read(programs.as_ref())).await);
    found
}

/// Do work that can block, each piece on a thread of its own. The result lacks
/// what is late.
async fn each_in_time<T: Send + 'static, R: Send + 'static>(
    until: Instant,
    items: Vec<T>,
    work: impl Fn(T) -> R + Send + Sync + 'static,
) -> Vec<R> {
    let work = Arc::new(work);
    let (send, done) = async_channel::unbounded();
    for item in items {
        let (send, work) = (send.clone(), work.clone());
        thread::spawn(move || {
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
    tr("This conversation is already running. Look for it in another tab, in Sessions or in another terminal.").to_owned()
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
    } else if let Some(harness) = Harness::lookup(&conversation.agent) {
        (
            harness.title().to_owned(),
            harness.program().to_owned(),
            vec![],
        )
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
        return Ok((std::iter::once(program).chain(rest).collect(), known));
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

    fn agent_checks(&self, cx: &App) -> Vec<Pane> {
        let mut pages: Vec<_> = self.pages.iter().map(|(_, page)| page).collect();
        for tabs in self.other_windows(cx) {
            pages.extend(tabs.pages.iter().map(|(_, page)| page));
        }
        pages
            .into_iter()
            .map(|page| self.agent_check(page, cx))
            .collect()
    }

    fn agent_check(&self, page: &Entity<Client>, cx: &App) -> Pane {
        let client = page.read(cx);
        let check = client.check_agent();
        let here = client.route == self.primary
            && client.frame.terminal.resumable
            && client.frame.exit.is_none()
            && !client.view.watching();
        Pane {
            page: page.downgrade(),
            check,
            reported: here.then(|| (client.view.instance.clone(), client.view.id)),
        }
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
        let checks = self.agent_checks(cx);
        let agents = self.resume.saved.is_some()
            || self.tools.values().any(|i| matches!(i, Item::Agent(..)))
            || checks.iter().any(|pane| {
                matches!(pane.check, Check::Note(..) | Check::Process(..))
                    || pane.reported.is_some()
                    || (pane.page.upgrade()).is_some_and(|page| page.read(cx).agent.known.is_some())
            });
        agents.then(|| (self.primary.path().to_owned(), checks))
    }

    /// Learn for the last time what the agents of all windows show. The task
    /// returns their panes, which may have left the window by then.
    pub(super) fn read_all_agents(&mut self, cx: &mut Context<Self>) -> Task<Vec<Entity<Client>>> {
        // Another process can have replaced the file in the meantime.
        self.resume.saved = None;
        self.resume.closings += 1;
        if !self.can_resume(cx) {
            return Task::ready(vec![]);
        }
        self.learn_in_time(self.agent_checks(cx), cx)
    }

    /// The same before a logout, which gives no window time to go on. Each one is
    /// saved together with the others, so one look at each service is enough.
    #[cfg(target_os = "macos")]
    pub(super) fn learn_at_logout(cx: &mut App) {
        let mut looks = HashMap::new();
        for window in cx.windows().iter().filter_map(|w| w.downcast::<Self>()) {
            let _ = window.update(cx, |tabs, _, cx| {
                tabs.resume.saved = None;
                tabs.resume.closings += 1;
                let saves = !tabs.temporary && tabs.primary_instance.is_some();
                if saves && tabs.can_resume(cx) {
                    looks
                        .entry(tabs.primary.path().to_owned())
                        .or_insert_with(|| {
                            let mut checks = tabs.agent_checks(cx);
                            checks.retain(|pane| {
                                let page = pane.page.upgrade();
                                page.is_some_and(|page| page.read(cx).route == tabs.primary)
                            });
                            checks
                        });
                }
            });
        }
        let looks = looks.into_iter();
        let looks = looks.map(|(path, checks)| cx.background_spawn(look_in_time(path, checks)));
        for found in async_io::block_on(futures_util::future::join_all(looks)) {
            learn(found, true, cx);
        }
    }

    /// The same for panes that close. Their sessions must not end before the
    /// task does.
    pub(super) fn read_closing_agents(
        &self,
        keys: &HashSet<u64>,
        cx: &mut Context<Self>,
    ) -> Task<Vec<Entity<Client>>> {
        if !self.can_resume(cx) {
            return Task::ready(vec![]);
        }
        let closing = self.pages.iter().filter(|(key, _)| keys.contains(key));
        let checks = closing
            .map(|(_, page)| self.agent_check(page, cx))
            .collect();
        self.learn_in_time(checks, cx)
    }

    fn learn_in_time(
        &self,
        checks: Vec<Pane>,
        cx: &mut Context<Self>,
    ) -> Task<Vec<Entity<Client>>> {
        let route = &self.primary;
        let pages = checks.iter().filter_map(|pane| pane.page.upgrade());
        let pages = pages.filter(|page| page.read(cx).route == *route).collect();
        let found = cx.background_spawn(look_in_time(route.path().to_owned(), checks));
        cx.spawn(async move |_, cx| {
            let found = found.await;
            cx.update(|cx| learn(found, true, cx));
            pages
        })
    }

    /// Look for open conversations now, without blocking the window.
    pub(super) fn find_agents(&self, cx: &mut Context<Self>) -> Task<()> {
        if !self.can_resume(cx) {
            return Task::ready(());
        }
        let found = look_in_time(self.primary.path().to_owned(), self.agent_checks(cx));
        let found = cx.background_spawn(found);
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |_, cx| learn(found, false, cx));
        })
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
            let waiting: Vec<_> = tabs
                .waiting_agents()
                .map(|(id, saved)| (id, saved.clone()))
                .collect();
            for (id, saved) in waiting {
                tabs.resume_agent(id, saved, Doubts::NONE, w, cx);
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
            self.resume.states.remove(&id);
            self.schedule_resume(w, cx);
            cx.notify();
        }
    }

    /// The user knows that no other program has the conversation open, or agrees
    /// to the arguments in Settings.
    fn continue_here(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(confirmed) = self.resume.asked(id) else {
            return;
        };
        if self.panel.is_some() {
            return;
        }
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
        let directory = directory.to_owned();
        let there = cx.background_spawn(async move { directory.is_dir().then_some(directory) });
        cx.spawn_in(w, async move |tabs, cx| {
            let folder = within(CLOSING, there).await.flatten();
            let _ = tabs.update_in(cx, |tabs, w, cx| {
                if tabs.panel.is_none() {
                    let launch = control::Launch {
                        cwd: folder.and_then(|path| path.into_os_string().into_string().ok()),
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
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_4()
            .text_size(ui_text(cx))
            .text_color(rgb(ui.text))
            .child(saved.mark(36.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(crate::speech::text(saved.title.clone())),
            )
            .child(muted(saved.conversation.directory.display().to_string()));
        let both;
        let (reason, output, unsure) = match self.resume.states.get(&id) {
            Some(State::Failed(reason, output)) => (reason.as_str(), output.as_slice(), false),
            Some(State::Unsure(doubts)) => {
                let elsewhere = tr(
                    "GladTerm cannot check whether this conversation is open in another program. Continue only if it is closed everywhere else.",
                );
                let arguments = tr(
                    "GladTerm does not know the arguments with which this conversation started. It continues with those in Settings.",
                );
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
                (reason, &[][..], true)
            }
            Some(State::Starting) | None => {
                return body.child(muted(tr("Continuing the conversation…").to_owned()));
            }
        };
        let directory = saved.conversation.directory.clone();
        body.child(
            div()
                .max_w(px(560.))
                .text_center()
                .child(crate::speech::news(reason.to_owned())),
        )
        .when(!output.is_empty(), |body| {
            body.child(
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
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap_3()
                .child(if unsure {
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
    fn one_window_looks_at_the_agents_for_all() {
        let start = Instant::now();
        let looks = |windows: u32| {
            // Their timers run a second apart, for five rounds.
            let ticks = (0..5).flat_map(|n| (0..windows).map(move |w| (n, w)));
            ticks
                .filter(|&(n, w)| {
                    let time = start + SAVE * n + Duration::from_secs(w.into());
                    first_look(&format!("{windows} windows"), time)
                })
                .count()
        };
        assert_eq!((looks(1), looks(4)), (5, 5));
    }

    #[test]
    fn a_resumed_conversation_gets_the_options_of_its_entry() {
        let bin = tempfile::tempdir().unwrap();
        let helpers = ["gladterm-claude", "gladterm-codex", "gladterm-acp"];
        install(bin.path(), &helpers);
        install(bin.path(), &["claude", "codex", "opencode"]);
        let path = |name: &str| installed(bin.path(), name);
        let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";
        let argv = |agent: &str, entry: &str, args: &str| {
            let saved = Conversation {
                agent: agent.into(),
                entry: entry.into(),
                // OpenCode has only an option that skips questions.
                unasked: agent == "opencode",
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
        ] {
            let resume = match agent {
                "claude" => "--resume",
                "codex" => "resume",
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
    fn a_pane_that_left_keeps_only_a_starting_program() {
        let agent = || Item::agent(Sleeping::new(conversation("a"), true, 14));
        let id = |item: &Item| match item {
            Item::Agent(id, _) => *id,
            _ => unreachable!(),
        };
        let failed = || State::Failed("Gone".into(), vec!["output".into()]);
        let (mut here, mut there) = (Resume::default(), Resume::default());
        for state in [failed(), State::Unsure(Doubts::NONE)] {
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
    fn an_older_save_does_not_say_what_a_closing_window_wrote() {
        let mut resume = Resume::default();
        let layout = || Some(b"a".to_vec());
        resume.stored(0, &Ok(true), layout(), None);
        assert_eq!(resume.saved, layout());
        // A restart saves another layout while this one is on its way.
        resume.saved = None;
        resume.closings += 1;
        resume.stored(0, &Ok(true), layout(), None);
        assert_eq!(resume.saved, None);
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
            ..Doubts::NONE
        };
        resume.states.insert(1, State::Unsure(shown));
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
