//! Commands from the catalog: find the target, check the permission, run the
//! handler of the group and send the result.
use super::{Answer, Order};
use crate::{Client, platform::local::Stream, tabs::Tabs, wire};
use futures_lite::{
    future,
    io::{AsyncReadExt, AsyncWriteExt},
};
use gladterm_control::{
    commands::{Call, Code, Failure, Object, Spec, Target, WindowRequest},
    permission::{Decision, Level, Query},
};
use gpui::{App, AsyncWindowContext, Context, Entity, Task, WeakEntity, Window};
use serde::Serialize;
use serde_json::{Value, json};
use std::io;

/// A command that is ready for the permission check.
struct Prepared {
    request: WindowRequest,
    order: Order,
    /// The service that knows the caller.
    service: String,
    query: Query,
}

/// Handlers can return a `Failure` to choose the exit code.
fn failure(error: anyhow::Error) -> Failure {
    error
        .downcast()
        .unwrap_or_else(|e| Failure::new(Code::Failed, e.to_string()))
}

async fn send(mut client: &Stream, line: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(line)?;
    line.push(b'\n');
    // A caller that stops reading gets no more than this.
    super::timed(client.write_all(&line)).await
}

/// Answer one connection. The caller can wait as long as it wants. Its end
/// cancels the wait, but never a change that already happened.
pub(super) async fn serve(
    tabs: WeakEntity<Tabs>,
    client: Stream,
    window: u64,
    call: Call,
    cx: &mut AsyncWindowContext,
) -> io::Result<()> {
    send(&client, &json!({"accepted":null})).await?;
    let pid = gladterm_control::peer_pid(client.get_ref())?;
    let work = async {
        match run(tabs, &client, window, pid, call, cx).await {
            Ok(value) => send(&client, &json!({"ok":value})).await,
            Err(failure) => send(&client, &failure).await,
        }
    };
    let gone = async {
        let _ = (&client).read(&mut [0]).await;
        Err(io::ErrorKind::ConnectionAborted.into())
    };
    future::or(work, gone).await
}

async fn run(
    tabs: WeakEntity<Tabs>,
    client: &Stream,
    window: u64,
    pid: u32,
    call: Call,
    cx: &mut AsyncWindowContext,
) -> Result<Value, Failure> {
    let ready = tabs
        .update(cx, |tabs, cx| tabs.prepare(&call, window, pid, cx))
        .map_err(failure)??;
    permit(&tabs, &ready.service, &ready.query, cx).await?;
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
            while let Ok(item) = items.recv().await {
                send(client, &json!({"item":item})).await?;
            }
            Ok(Value::Null)
        }
    }
}

/// The only way to a permission in a window. The service decides. If it says
/// ask, the question appears in this window and this waits for the answer.
async fn permit(
    _tabs: &WeakEntity<Tabs>,
    service: &str,
    query: &Query,
    _cx: &mut AsyncWindowContext,
) -> Result<(), Failure> {
    let decision = match wire::authorize(service, query).await {
        Ok(verdict) => verdict.decision,
        // Sessions keep an older service running after an update.
        Err(e) if e.to_string().starts_with("unknown variant `authorize`") => {
            if query.level > Level::Layout {
                return Err(Failure::denied(
                    "The running GladTerm service is older than this command and cannot check the permission. End its sessions and restart it.",
                ));
            }
            Decision::Allow
        }
        Err(e) => return Err(e.into()),
    };
    if decision == Decision::Ask {
        return Err(Failure::denied(
            "This needs the user's permission. Allow it in Settings.",
        ));
    }
    decision.check()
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
        let query = Query {
            pid: order.pid,
            caller: order.claim.clone(),
            level,
            object: pane
                .map(|pane| self.terminal_token(pane, cx))
                .transpose()?
                .flatten(),
        };
        let service = self.command_service()?;
        Ok(cx.spawn_in(w, async move |tabs, cx| {
            permit(&tabs, &service, &query, cx).await
        }))
    }

    /// The terminal in a pane. Files, Editor and other tools have none.
    pub(super) fn terminal_in(&self, pane: u64) -> Option<&Entity<Client>> {
        self.pages
            .iter()
            .find(|(key, _)| *key == pane)
            .map(|(_, client)| client)
    }

    /// The tab with this pane, from 0. Not for panes in a dock.
    pub(super) fn tab_with(&self, pane: u64) -> Option<usize> {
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
    pub(super) fn command_service(&self) -> io::Result<String> {
        if self.primary.host().is_none() {
            return Ok(self.primary.path().to_owned());
        }
        let path = gladterm_control::runtime_dir()?.join("control");
        Ok(path.to_string_lossy().into_owned())
    }

    fn prepare(&self, call: &Call, window: u64, pid: u32, cx: &App) -> Result<Prepared, Failure> {
        let spec = call.spec()?;
        let request = WindowRequest::new(call)?;
        let caller = call
            .caller
            .as_deref()
            .and_then(|token| self.pane_of(token, cx));
        let target = self.target(spec, call.target, caller, cx)?;
        let level = call.level(spec);
        // Only the text of a terminal has an owner. Layout has none.
        let object = target
            .filter(|_| matches!(spec.level, Level::Read | Level::Input))
            .map(|pane| self.terminal_token(pane, cx))
            .transpose()?
            .flatten();
        Ok(Prepared {
            request,
            order: Order {
                window,
                target,
                caller,
                focus: call.focus,
                pid,
                claim: call.caller.clone(),
            },
            service: self.command_service()?,
            query: Query {
                pid,
                caller: call.caller.clone(),
                level,
                object,
            },
        })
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
            self.pages.iter().find_map(|(key, client)| {
                let page = client.read(cx);
                (page.route.host().is_none() && page.view.id == session).then_some(*key)
            })
        } else if let Some(tab) = target.tab {
            tab.checked_sub(1)
                .and_then(|index| self.groups.get(index))
                .map(|group| group.selected)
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
            Permission(request) => self.permission_command(request, order, w, cx),
            Skill(request) => self.skill_command(request, order, w, cx),
        }
    }
}
