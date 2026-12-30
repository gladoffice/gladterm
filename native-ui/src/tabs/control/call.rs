//! Commands from the catalog: find the target, check the permission, run the
//! handler of the group and send the result.
mod plugin;

use super::{
    Answer, Older, Order,
    ask::{Choice, readable},
    tab::Doomed,
};
use crate::{
    Client, packages,
    platform::local::Stream,
    tabs::Tabs,
    wire::{self, Foreground},
};
use async_io::Timer;
use futures_lite::{
    future,
    io::{AsyncReadExt, AsyncWriteExt},
};
use gladterm_control::{
    Action, Request,
    commands::{
        Call, Code, Failure, Object, Spec, Target, WindowRequest, pane, tab, terminal,
        window as windows,
    },
    permission::{self, Caller, Decision, Level, Query},
};
use gpui::{
    App, AppContext, AsyncWindowContext, Context, Entity, Task, WeakEntity, Window, WindowHandle,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{io, time::Instant};

const REFUSED: &str = "The user denied this. Do not try another way.";

/// A command that is ready for the permission check.
struct Prepared {
    request: WindowRequest,
    order: Order,
    /// The service that knows the caller.
    service: String,
    query: Query,
}

/// Handlers can return a `Failure` to choose the exit code.
pub(in crate::tabs) fn failure(error: anyhow::Error) -> Failure {
    let error = match error.downcast::<Failure>() {
        Ok(failure) => return failure,
        Err(error) => error,
    };
    match error.downcast_ref().and_then(Failure::within) {
        Some(lost) if lost.code == Code::Unknown => {
            Failure::lost(format!("{}.", lost.message.trim_end_matches('.')))
        }
        Some(failure) => failure,
        None => Failure::new(Code::Failed, error.to_string()),
    }
}

async fn send(mut client: &Stream, line: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(line)?;
    line.push(b'\n');
    client.write_all(&line).await
}

/// Answer one connection. The caller can wait as long as it wants. Its end
/// cancels the wait, but never a change that already happened.
pub(super) async fn serve(
    tabs: WeakEntity<Tabs>,
    client: Stream,
    window: u64,
    request: Request,
    cx: &mut AsyncWindowContext,
) -> io::Result<()> {
    super::timed(send(&client, &json!({"accepted":null}))).await?;
    let pid = gladterm_control::peer_pid(client.get_ref())?;
    let work = async {
        let result = match request {
            Request::Command(call) if call.plugin.is_some() => Err(Failure::denied(
                "Only the user runs the command of a plugin, in the window.",
            )),
            Request::Command(call) => run(&tabs, Some(&client), window, pid, call, cx).await,
            Request::Ask { question } => forward(&tabs, question, cx).await,
            _ => unreachable!("see listen"),
        };
        // A caller that stops reading gets no more than this.
        super::timed(async {
            match result {
                Ok(value) => send(&client, &json!({"ok":value})).await,
                Err(failure) => send(&client, &failure).await,
            }
        })
        .await
    };
    let gone = async {
        let _ = (&client).read(&mut [0]).await;
        Err(io::ErrorKind::ConnectionAborted.into())
    };
    let result = future::or(work, gone).await;
    let _ = tabs.update_in(cx, |tabs, w, cx| tabs.drop_question(w, cx));
    result
}

/// Requests from before the catalog: the user and scripts of the user need no
/// permission, agents need the same as for the commands of the catalog.
pub(super) async fn serve_older(
    tabs: WeakEntity<Tabs>,
    client: Stream,
    request: Request,
    cx: &mut AsyncWindowContext,
) -> io::Result<()> {
    let pid = gladterm_control::peer_pid(client.get_ref())?;
    let work = async {
        let result = match permit_older(&tabs, &client, pid, &request, cx).await {
            Err(failure) => Err(failure.message),
            Ok((older, receiver)) => {
                let reply = tabs.update_in(cx, |tabs, w, cx| {
                    tabs.handle(request, older, receiver, w, cx)
                });
                match reply {
                    Ok(Ok(reply)) => super::timed(async { Ok(reply.await) }).await?,
                    Ok(Err(e)) | Err(e) => Err(e.to_string()),
                }
            }
        };
        let line = match result {
            Ok(value) => json!({"ok":value}),
            Err(e) => json!({"error":e}),
        };
        super::timed(send(&client, &line)).await
    };
    let gone = async {
        let _ = (&client).read(&mut [0]).await;
        Err(io::ErrorKind::ConnectionAborted.into())
    };
    let result = future::or(work, gone).await;
    let _ = tabs.update_in(cx, |tabs, w, cx| tabs.drop_question(w, cx));
    result
}

/// Sessions keep an older service running after an update.
fn older_service(error: &io::Error) -> bool {
    error.to_string().starts_with("unknown variant `authorize`")
}

async fn permit_older(
    tabs: &WeakEntity<Tabs>,
    client: &Stream,
    pid: u32,
    request: &Request,
    cx: &mut AsyncWindowContext,
) -> Result<(Older, Option<Foreground>), Failure> {
    let (service, query, older) = tabs
        .update_in(cx, |tabs, w, cx| tabs.older_query(pid, request, w, cx))
        .map_err(failure)??;
    let verdict = match wire::authorize(&service, &query).await {
        Ok(verdict) => verdict,
        // These requests worked before with a service that knows no permissions,
        // and an agent in a terminal needs a service.
        Err(e)
            if older_service(&e)
                || query.level == Level::Layout
                || matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
        {
            return Ok((older, None));
        }
        Err(e) => return Err(Failure::before(e)),
    };
    if verdict.caller.agent.is_none() {
        return Ok((older, None));
    }
    match verdict.decision {
        Decision::Allow => Ok((older, None)),
        Decision::Deny(reason) => Err(Failure::denied(reason)),
        Decision::Ask => {
            super::timed(send(client, &json!({"accepted":null}))).await?;
            let receiver = permit(tabs, &service, &query, cx).await?;
            Ok((older, receiver))
        }
    }
}

async fn run(
    tabs: &WeakEntity<Tabs>,
    client: Option<&Stream>,
    window: u64,
    pid: u32,
    call: Call,
    cx: &mut AsyncWindowContext,
) -> Result<Value, Failure> {
    let host = super::host::named(&call, cx).await?;
    let mut ready = tabs
        .update(cx, |tabs, cx| tabs.prepare(call, window, pid, cx))
        .map_err(failure)??;
    ready.order.host = host;
    if attaches(&ready.request) {
        // Every service counts its sessions from 1, and this one can be replaced
        // while the user reads the question. A window can know an older one.
        let list = wire::SessionList::brief(&ready.service).await;
        ready.order.instance = Some(list.map_err(Failure::before)?.instance);
    }
    ready.order.receiver = permit(tabs, &ready.service, &ready.query, cx).await?;
    if super::host::named(&ready.order.call, cx).await? != ready.order.host {
        return Err(Failure::missing(
            "This host changed during the question. Check host list and try again.",
        ));
    }
    let answer = tabs
        .update_in(cx, |tabs, w, cx| {
            tabs.dispatch(ready.request, &ready.order, w, cx)
        })
        .and_then(|answer| answer)
        .map_err(failure)?;
    match answer {
        Answer::Now(value) => Ok(value),
        Answer::Later(task) => task.await.map_err(failure),
        Answer::Stream(items) => {
            let client = client.ok_or_else(|| Failure::usage("This command never ends."))?;
            while let Ok(item) = items.recv().await {
                // A paused reader can continue later.
                send(client, &json!({"item":item?})).await?;
            }
            Ok(Value::Null)
        }
    }
}

fn attaches(request: &WindowRequest) -> bool {
    matches!(
        request,
        WindowRequest::Tab(tab::InWindow::New {
            attach: Some(_),
            ..
        }) | WindowRequest::Pane(pane::InWindow::Attach { .. })
    )
}

/// The only way to a permission in a window. The service decides. If it says
/// ask, the question appears in this window and this waits for the answer. Then
/// it returns what the user meant, for the check at the write.
async fn permit(
    tabs: &WeakEntity<Tabs>,
    service: &str,
    query: &Query,
    cx: &mut AsyncWindowContext,
) -> Result<Option<Foreground>, Failure> {
    let verdict = match wire::authorize(service, query).await {
        // Whatever an older service says about the window is not about the plugin.
        Ok(verdict) if !plugin::is_caller(&query.call, &verdict) => {
            return Err(plugin::older());
        }
        Err(e) if query.call.plugin.is_some() && plugin::is_older(&e.to_string()) => {
            return Err(plugin::older());
        }
        Ok(verdict) => verdict,
        Err(e) if older_service(&e) => {
            if query.level > Level::Layout {
                return Err(Failure::denied(
                    "The running GladTerm service is older than this command and cannot check the permission. Restart it with gladterm restart service.",
                ));
            }
            return Ok(None);
        }
        Err(e) => return Err(Failure::before(e)),
    };
    match (verdict.decision, verdict.question) {
        (Decision::Allow, _) => return Ok(None),
        (Decision::Deny(reason), _) => return Err(Failure::denied(reason)),
        (Decision::Ask, None) => {
            return Err(Failure::denied("This needs the user's permission."));
        }
        (Decision::Ask, Some(number)) => {
            answered(tabs, service, number, cx).await?;
        }
    }
    // The agent in the terminal can need approval by now, or another program can
    // run there, so check again.
    let verdict = wire::authorize(service, query)
        .await
        .map_err(Failure::before)?;
    match verdict.decision {
        Decision::Allow => Ok(verdict
            .receiver
            .map(|(group, program)| Foreground { group, program })),
        Decision::Deny(reason) => Err(Failure::denied(reason)),
        Decision::Ask => Err(Failure::denied("This needs the user's permission.")),
    }
}

/// The service refused a command until the user allows it here.
async fn forward(
    tabs: &WeakEntity<Tabs>,
    number: u64,
    cx: &mut AsyncWindowContext,
) -> Result<Value, Failure> {
    let service = tabs
        .update(cx, |tabs, _| tabs.command_service())
        .map_err(failure)??;
    answered(tabs, &service, number, cx).await?;
    Ok(Value::Null)
}

/// Ask the user and tell the service what they allowed.
async fn answered(
    tabs: &WeakEntity<Tabs>,
    service: &str,
    number: u64,
    cx: &mut AsyncWindowContext,
) -> Result<(), Failure> {
    let reply = match ask(tabs, service, number, cx).await? {
        Choice::Once => permission::Reply::Once,
        _ => permission::Reply::Session,
    };
    let answer = wire::answer(service, number, reply).await;
    answer.map_err(Failure::before)
}

/// Wait for the user. No answer means no.
async fn ask(
    tabs: &WeakEntity<Tabs>,
    service: &str,
    number: u64,
    cx: &mut AsyncWindowContext,
) -> Result<Choice, Failure> {
    let question = wire::question(service, number)
        .await
        .map_err(Failure::before)?;
    let text = readable(question.call.line()).map_err(Failure::denied)?;
    // A lasting answer is only for the copy of the plugin that asks. A program
    // in a terminal can also ask in the name of a plugin that does not run here.
    let mut revision = None;
    if let Some(id) = question.caller.plugin_id() {
        let known = tabs.update(cx, |_, cx| packages::revision(id, cx));
        revision = known.map_err(failure)?;
        if revision.is_none() {
            let id = id.to_owned();
            let read = cx.background_spawn(async move { packages::installer::current(&id).ok() });
            revision = read.await;
        }
    }
    let since = Instant::now();
    let turn = tabs
        .update(cx, |tabs, _| tabs.questions.turn())
        .map_err(failure)?
        .ok_or_else(|| {
            Failure::denied("Too many questions wait for the user already. Ask for less at once.")
        })?;
    let _turn = turn.await;
    // The answer to an earlier question can cover this one.
    if let Some(choice) = tabs
        .update(cx, |tabs, _| tabs.questions.settled(&question, since))
        .map_err(failure)?
    {
        return Ok(choice);
    }
    let answer = tabs
        .update_in(cx, |tabs, w, cx| {
            tabs.show_question(question, revision, text, w, cx)
        })
        .map_err(failure)?;
    let choice = future::or(async { answer.recv().await.ok() }, async {
        Timer::after(permission::ANSWER_LIMIT).await;
        None
    })
    .await;
    drop(answer);
    let _ = tabs.update_in(cx, |tabs, w, cx| tabs.drop_question(w, cx));
    match choice {
        Some(Choice::Deny) => Err(Failure::denied(REFUSED)),
        Some(choice) => Ok(choice),
        None => Err(Failure::denied(
            "The user did not answer the question in the window.",
        )),
    }
}

#[allow(dead_code)]
impl Tabs {
    /// Check another permission from a handler. The level and the target of the
    /// command itself are already checked. Use this if the arguments touch more
    /// than that, and after a wait before writing to a terminal.
    pub(super) fn permit(
        &self,
        order: &Order,
        level: Level,
        pane: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Task<Result<(), Failure>>> {
        let object = pane
            .map(|pane| self.terminal_token(pane, cx))
            .transpose()?
            .flatten();
        self.check(order, level, object, w, cx)
    }

    /// The same for a session that needs no pane in this window.
    pub(super) fn permit_session(
        &self,
        order: &Order,
        level: Level,
        session: u64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Task<Result<(), Failure>>> {
        let instance = self
            .local_instance()
            .ok_or_else(|| Failure::missing("This window has no local sessions."))?;
        self.check(order, level, Some(format!("{instance}:{session}")), w, cx)
    }

    fn check(
        &self,
        order: &Order,
        level: Level,
        object: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Task<Result<(), Failure>>> {
        let query = order.query(level, object);
        let service = self.command_service()?;
        Ok(cx.spawn_in(w, async move |tabs, cx| {
            permit(&tabs, &service, &query, cx).await.map(|_| ())
        }))
    }

    /// Who runs the command. The service follows the process, so a wrong
    /// GLADTERM_SESSION cannot pretend to be another agent.
    pub(super) fn caller(
        &self,
        order: &Order,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Task<Result<Caller, Failure>>> {
        let query = order.query(Level::Layout, None);
        let service = self.command_service()?;
        Ok(cx.background_spawn(async move {
            let verdict = wire::authorize(&service, &query).await;
            Ok(verdict.map_err(Failure::before)?.caller)
        }))
    }

    /// The number of this window for --window. None without its listener.
    pub(in crate::tabs) fn window_number(&self) -> Option<u64> {
        self.control.as_ref().map(|listener| listener.window)
    }

    /// A window of this process by its number. Two windows of one application
    /// can be separate processes, see `window list`.
    pub(super) fn find_window(
        &self,
        number: u64,
        w: &Window,
        cx: &App,
    ) -> Option<WindowHandle<Self>> {
        let own = w.window_handle();
        // GPUI cannot read a window while it updates.
        if self.window_number() == Some(number) {
            return own.downcast();
        }
        cx.windows()
            .into_iter()
            .filter(|handle| handle.window_id() != own.window_id())
            .filter_map(|handle| handle.downcast::<Self>())
            .find(|handle| {
                handle
                    .read(cx)
                    .is_ok_and(|tabs| tabs.window_number() == Some(number))
            })
    }

    /// The instance of the local service, if this window belongs to it.
    pub(in crate::tabs) fn local_instance(&self) -> Option<&str> {
        self.primary_instance
            .as_deref()
            .filter(|_| self.primary.host().is_none())
    }

    /// The terminal in a pane. Files, Editor and other tools have none.
    pub(in crate::tabs) fn terminal_in(&self, pane: u64) -> Option<&Entity<Client>> {
        self.pages
            .iter()
            .find(|(key, _)| *key == pane)
            .map(|(_, client)| client)
    }

    /// The pane with this local session. A pane can still show a terminal of a
    /// service that ended, and the new one uses the same numbers.
    pub(in crate::tabs) fn pane_with(&self, session: u64, cx: &App) -> Option<u64> {
        let instance = self.local_instance();
        self.pages.iter().find_map(|(key, client)| {
            let page = client.read(cx);
            (page.route.host().is_none()
                && page.view.id == session
                && instance.is_none_or(|own| page.view.instance == own))
            .then_some(*key)
        })
    }

    /// The tab with this pane, from 0. Not for panes in a dock.
    pub(in crate::tabs) fn tab_with(&self, pane: u64) -> Option<usize> {
        self.groups
            .iter()
            .position(|group| group.tree.contains(pane))
    }

    /// Run something without changing the selected pane, for commands without
    /// --focus. It restores the selection if that pane still exists.
    pub(super) fn keep_focus<T>(
        &mut self,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) -> T,
    ) -> T {
        let before = self.groups.get(self.group).map(|group| group.selected);
        let result = work(self, w, cx);
        if let Some(pane) = before.filter(|pane| !order.focus && self.tab_with(*pane).is_some())
            && self.groups.get(self.group).map(|group| group.selected) != Some(pane)
        {
            self.select_view(pane, w, cx);
        }
        result
    }

    /// INSTANCE:SESSION of the terminal in a pane, `None` for a tool.
    fn terminal_token(&self, pane: u64, cx: &App) -> Result<Option<String>, Failure> {
        let Some(client) = self.terminal_in(pane) else {
            return Ok(None);
        };
        let page = client.read(cx);
        if page.route.host().is_some() {
            return Err(Failure::denied(
                "This terminal runs on another host. Use gladterm there.",
            ));
        }
        Ok(Some(format!("{}:{}", page.view.instance, page.view.id)))
    }

    /// The local service. It knows the calling process.
    pub(in crate::tabs) fn command_service(&self) -> io::Result<String> {
        if self.primary.host().is_none() {
            return Ok(self.primary.path().to_owned());
        }
        let path = gladterm_control::runtime_dir()?.join("control");
        Ok(path.to_string_lossy().into_owned())
    }

    /// Whether this pane got another terminal than this one, INSTANCE:SESSION. A
    /// saved agent that starts again keeps the number of its pane.
    pub(super) fn has_another(&self, pane: Option<u64>, terminal: Option<&str>, cx: &App) -> bool {
        let Some((pane, terminal)) = pane.zip(terminal) else {
            return false;
        };
        let now = self.terminal_token(pane, cx).ok().flatten();
        now.is_some_and(|now| now != terminal)
    }

    /// Whether the terminal in this pane is only the last picture of it. Its
    /// service can be gone, and the next one must not judge its number.
    fn only_shown(&self, pane: Option<u64>, cx: &App) -> bool {
        pane.and_then(|pane| self.terminal_in(pane))
            .is_some_and(|page| matches!(page.read(cx).mode, crate::Mode::Disconnected))
    }

    fn older_query(
        &self,
        pid: u32,
        request: &Request,
        w: &Window,
        cx: &App,
    ) -> Result<(String, Query, Older), Failure> {
        if let Request::Perform { action } = request
            && let Some(reason) = super::only_desktop(*action)
        {
            return Err(Failure::denied(reason));
        }
        let view = self.current_view(w, cx);
        let selected = self.groups.get(self.group).map(|group| group.selected);
        let pane = match request {
            Request::GetText { pane: None } => {
                let page = self.active_page().ok_or_else(|| {
                    Failure::missing("Select a local terminal or specify its pane ID.")
                })?;
                Some(page.0)
            }
            Request::GetText { pane } => *pane,
            Request::SendText { pane, .. } => Some(*pane),
            Request::ActivateTab { tab } => {
                let group = tab.checked_sub(1).and_then(|i| self.groups.get(i));
                let group = group
                    .ok_or_else(|| Failure::missing("Use a tab index from gladterm cli list."))?;
                Some(group.selected)
            }
            _ => selected,
        };
        let terminal = pane.and_then(|pane| self.terminal_token(pane, cx).ok()?);
        let uses = match request {
            Request::GetText { .. } | Request::SendText { .. } => true,
            // Files or another tool can have the keyboard beside the terminal.
            Request::Perform {
                action: Action::ScreenshotAll,
            } => {
                let mut pages = self.pages.iter();
                pages.any(|(key, page)| Some(*key) == pane && Some(page.entity_id()) == view)
            }
            _ => false,
        };
        let older = Older {
            pane,
            terminal: terminal.clone(),
            closed: self.closed.local(),
            launch: self.launch_origin(cx),
            view,
        };
        // The user sees the request as its fields.
        let mut args = match serde_json::to_value(request) {
            Ok(Value::Object(args)) => args,
            _ => Default::default(),
        };
        let op = args.remove("op").unwrap_or_default();
        let call = Call {
            command: format!("cli {}", op.as_str().unwrap_or_default().replace('_', "-")),
            args,
            target: Target::default(),
            focus: false,
            caller: None,
            plugin: None,
            instance: None,
        };
        let query = Query {
            pid,
            call,
            level: super::older_level(request),
            // A pane can still show a terminal of a service that ended.
            object: terminal
                .filter(|_| uses && !self.only_shown(pane, cx))
                .filter(|token| {
                    let instance = token.split(':').next();
                    self.local_instance()
                        .is_none_or(|own| instance == Some(own))
                }),
            approved: false,
        };
        Ok((self.command_service()?, query, older))
    }

    fn prepare(
        &self,
        mut call: Call,
        window: u64,
        pid: u32,
        cx: &Context<Self>,
    ) -> Result<Prepared, Failure> {
        let spec = call.spec()?;
        let mut request = WindowRequest::new(&call)?;
        // Positions can change while the user reads a question or while other
        // commands go first. Choose what they mean now.
        let mut reopen = None;
        match &mut request {
            WindowRequest::Pane(request) => self.pin_destination(request, window, cx)?,
            WindowRequest::Tab(tab::InWindow::Reopen {}) => reopen = self.closed.local(),
            _ => {}
        }
        // Only the handler needs them. The service and its question do not.
        for secret in call.secrets() {
            *secret = true.into();
        }
        let caller = call
            .caller
            .as_deref()
            .and_then(|token| self.pane_of(token, cx));
        let (target, terminal) = if let Some(token) = self.elsewhere(spec, &call, caller, cx) {
            (None, Some(token))
        } else {
            // A caller from elsewhere must not change the pane in use by accident.
            if caller.is_none()
                && call.caller.is_some()
                && call.target == Target::default()
                && (matches!(spec.group, "pane" | "tab") || spec.level == Level::Manage)
                && matches!(spec.object, Object::Pane | Object::Tab)
            {
                return Err(Failure::usage(
                    "This window does not show your terminal. Name a target with --pane or --tab, see pane list.",
                ));
            }
            let target = self.target(spec, call.target, caller, cx)?;
            // Only the text of a terminal has an owner. Layout has none.
            let used = spec.object == Object::Terminal || spec.level > Level::Layout;
            let terminal = target
                .filter(|_| used)
                .map(|pane| self.terminal_token(pane, cx))
                .transpose()?
                .flatten();
            (target, terminal)
        };
        let doomed = match request {
            WindowRequest::Tab(tab::InWindow::Close { others, right, .. }) => target
                .and_then(|pane| Doomed::of(others, right, pane).ok())
                .map(|doomed| self.doomed_panes(doomed))
                .transpose()
                .map_err(failure)?,
            WindowRequest::Window(windows::InWindow::Close { .. }) => {
                Some(self.doomed_panes(Doomed::Window).map_err(failure)?)
            }
            _ => None,
        };
        // These only read what the pane still shows.
        let shown = matches!(
            request,
            WindowRequest::Terminal(terminal::InWindow::Selection {} | terminal::InWindow::Copy {})
        ) && self.only_shown(target, cx);
        let level = call.level(spec);
        let order = Order {
            doomed: doomed.unwrap_or_default(),
            selected: self.groups.get(self.group).map(|group| group.selected),
            launch: caller
                .and_then(|pane| self.origin_of(pane, cx))
                .unwrap_or_else(|| self.launch_origin(cx)),
            instance: None,
            untitled: match &request {
                WindowRequest::Editor(editor) => {
                    self.untitled_target(editor, cx).map_err(failure)?
                }
                _ => None,
            },
            window,
            target,
            terminal,
            caller,
            focus: call.focus,
            pid,
            reopen,
            host: None,
            call,
            receiver: None,
        };
        Ok(Prepared {
            request,
            service: self.command_service()?,
            query: order.query(level, order.terminal.clone().filter(|_| !shown)),
            order,
        })
    }

    /// The chosen terminal, INSTANCE:SESSION, if this window has no pane with it.
    fn elsewhere(&self, spec: &Spec, call: &Call, caller: Option<u64>, cx: &App) -> Option<String> {
        let target = call.target;
        if spec.object != Object::Terminal || target.pane.is_some() || target.tab.is_some() {
            return None;
        }
        let token = if let Some(session) = target.session {
            format!("{}:{session}", self.local_instance()?)
        } else if caller.is_none() {
            call.caller.clone()?
        } else {
            return None;
        };
        self.pane_of(&token, cx).is_none().then_some(token)
    }

    /// The pane with the terminal INSTANCE:SESSION that this window controls.
    fn pane_of(&self, token: &str, cx: &App) -> Option<u64> {
        let (instance, session) = token.split_once(':')?;
        let session: u64 = session.parse().ok()?;
        self.pages.iter().find_map(|(key, client)| {
            let page = client.read(cx);
            (page.route.host().is_none()
                && page.view.instance == instance
                && page.view.id == session)
                .then_some(*key)
        })
    }

    /// Choose the pane now, so that a question or a change of focus in between
    /// cannot redirect the command.
    fn target(
        &self,
        spec: &Spec,
        target: Target,
        caller: Option<u64>,
        cx: &App,
    ) -> Result<Option<u64>, Failure> {
        if !matches!(spec.object, Object::Pane | Object::Tab | Object::Terminal) {
            return Ok(None);
        }
        let missing =
            |what: &str| Failure::missing(format!("No {what} in this window. See pane list."));
        let pane = if target.current {
            Some(caller.ok_or_else(|| missing("pane of the caller"))?)
        } else if let Some(pane) = target.pane {
            self.groups
                .iter()
                .any(|group| group.tree.contains(pane))
                .then_some(pane)
        } else if let Some(session) = target.session {
            self.pane_with(session, cx)
        } else if let Some(tab) = target.tab {
            let group = tab
                .checked_sub(1)
                .and_then(|index| self.groups.get(index))
                .ok_or_else(|| missing("such tab"))?;
            if spec.object == Object::Terminal {
                let terminals = self.pages.iter().map(|(key, _)| *key);
                return Target::only_terminal(terminals.filter(|key| group.tree.contains(*key)))
                    .map(Some);
            }
            Some(group.selected)
        } else {
            caller.or_else(|| self.groups.get(self.group).map(|group| group.selected))
        };
        pane.map(Some).ok_or_else(|| missing("such pane"))
    }

    fn dispatch(
        &mut self,
        request: WindowRequest,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Answer> {
        use WindowRequest::*;
        if self.has_another(order.target, order.terminal.as_deref(), cx) {
            return Err(
                Failure::missing("The pane now has another terminal. See pane list.").into(),
            );
        }
        match request {
            Window(request) => self.window_command(request, order, w, cx),
            Tab(request) => self.tab_command(request, order, w, cx),
            Pane(request) => self.pane_command(request, order, w, cx),
            Dock(request) => self.dock_command(request, order, w, cx),
            Layout(request) => self.layout_command(request, order, w, cx),
            Terminal(request) => self.terminal_command(request, order, w, cx),
            Agent(request) => self.agent_command(request, order, w, cx),
            File(request) => self.file_command(request, order, w, cx),
            Editor(request) => self.editor_command(request, order, w, cx),
            Edit(request) => self.edit_command(request, w, cx),
            Git(request) => self.git_command(request, order, w, cx),
            Search(request) => self.search_command(request, order, w, cx),
            Screenshot(request) => self.screenshot_command(request, order, w, cx),
            Notification(request) => self.notification_command(request, order, w, cx),
            Events(request) => self.events_command(request, order, w, cx),
            Settings(request) => self.settings_command(request, order, w, cx),
            Theme(request) => self.theme_command(request, order, w, cx),
            Icons(request) => self.icons_command(request, order, w, cx),
            Shortcut(request) => self.shortcut_command(request, order, w, cx),
            Plugin(request) => self.plugin_command(request, order, w, cx),
            Host(request) => self.host_command(request, order, w, cx),
            Update(request) => self.update_command(request, order, w, cx),
            Restart(request) => self.restart_command(request, order, w, cx),
            Permission(request) => self.permission_command(request, order, w, cx),
            Guide(request) => self.guide_command(request, order, w, cx),
            Skill(request) => self.skill_command(request, order, w, cx),
            Status(request) => self.status_command(request, order, w, cx),
        }
    }
}
