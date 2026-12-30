//! Commands from the catalog that the service answers. One file per group.
mod agent;
mod ask;
mod dock;
mod editor;
pub mod events;
mod file;
mod git;
mod guide;
mod host;
mod icons;
mod layout;
mod notification;
mod pane;
mod permission;
mod plugin;
mod screenshot;
mod search;
mod settings;
mod shortcut;
mod skill;
mod status;
mod tab;
mod terminal;
mod theme;
mod update;
mod window;

use ask::Asked;
pub use ask::{Questions, from_window};

use crate::{
    Server, activity, agents,
    local_socket::UnixStream,
    process,
    session::{Session, aside, no_answer, soon},
    startup,
};
use gladterm_control::{
    commands::{Call, Code, Failure, Kind, Object, ServiceRequest, Spec, time_limit},
    permission::{Accessed, Caller, Decision, Level, Policy, Query, Question, Verdict, protects},
};
use serde::Serialize;
use serde_json::Value;
use std::{io, path::PathBuf, rc::Rc, time::Duration};
use tokio::{
    sync::Semaphore,
    time::{timeout, timeout_at},
};

/// Why an answer of the user does not count any more.
const CHANGED: &str =
    "This terminal does not run the same as when the user was asked. Nothing was done.";

/// What a handler knows besides its arguments.
pub struct Order {
    /// The process behind the command.
    pid: u32,
    call: Call,
    /// Who asks, once the permission is checked.
    caller: Caller,
    /// What the user allowed once for this command.
    approved: Vec<Asked>,
    /// The terminal the command works on, for commands `on Terminal`.
    target: Option<u64>,
}

impl Order {
    /// The terminal for commands `on Terminal`. Its permission is checked.
    #[allow(dead_code)]
    pub fn session(&self) -> Result<u64, Failure> {
        self.target
            .ok_or_else(|| Failure::usage("Choose a terminal with --session N. See terminal list."))
    }

    /// Whether the user, if asked, meant what runs in this terminal now.
    fn fits(&self, id: u64, session: &Session) -> bool {
        let approved = self.approved.iter();
        let mut asked = approved
            .filter(|asked| {
                asked.question.session == Some(id) && asked.question.level >= Level::Input
            })
            .peekable();
        asked.peek().is_none() || {
            let now = session.receiver();
            asked.any(|asked| asked.fits(&now))
        }
    }
}

/// Wait until a terminal draws something new after revision `after` or ends.
/// Returns the new revision. Start with `session.revision()`. No polling.
#[allow(dead_code)]
pub async fn next_change(session: &Session, after: u64) -> Result<u64, Failure> {
    session.next_change(after).await.map_err(Into::into)
}

/// Give up after this time. `None` waits without a limit.
pub async fn within<T>(
    limit: Option<Duration>,
    work: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    let Some(limit) = limit else {
        return work.await;
    };
    timeout(limit, work)
        .await
        .unwrap_or_else(|_| Err(Failure::new(Code::Timeout, "The time limit passed.")))
}

/// Whether a command can write a file of this profile, also as an export. Its
/// settings hold the permissions, and other files there run by themselves.
async fn writes_own_files(call: &Call, level: Level) -> io::Result<bool> {
    let Ok(spec) = call.spec() else {
        return Ok(false);
    };
    // These groups show files at the lower levels.
    if level <= Level::Read && matches!(spec.group, "file" | "editor" | "git" | "search") {
        return Ok(false);
    }
    let Some(config) = startup::config_dir() else {
        return Ok(false);
    };
    let paths = spec.args.iter().filter(|arg| arg.kind == Kind::Path);
    let paths: Vec<_> = paths
        .filter_map(|arg| call.args.get(arg.key))
        .flat_map(|value| match value {
            Value::Array(list) => list.iter().collect(),
            value => vec![value],
        })
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if paths.is_empty() {
        return Ok(false);
    }
    aside(soon(), move || {
        paths.iter().any(|path| protects(&config, path.as_ref()))
    })
    .await
}

/// Who acts, and what the rules say about it. The button of a plugin acts for
/// the plugin, and never with more rights than the process that asks.
fn judge(
    policy: &Policy,
    questions: &Questions,
    process: Caller,
    query: &Query,
    object: Option<Accessed>,
    own_files: bool,
) -> io::Result<(Caller, Decision)> {
    let decide = |caller: &Caller| {
        if caller.agent.is_some() && own_files {
            return Decision::Deny(
                "Only the user changes the files of GladTerm itself. Ask the user to do it.".into(),
            );
        }
        policy.decide(caller, query.level, object, &questions.granted(caller))
    };
    let decision = decide(&process);
    let Some(id) = &query.call.plugin else {
        return Ok((process, decision));
    };
    let plugin = Caller::plugin(id).ok_or_else(|| io::Error::other("Invalid plugin ID."))?;
    let decision = decision.stricter(decide(&plugin));
    Ok((plugin, decision))
}

/// Only a desktop window runs the button of a plugin. Another program could show
/// the user a question in the name of a plugin.
pub fn check_plugin(call: &Call, peer: &UnixStream) -> Result<(), Failure> {
    if call.plugin.is_some() && !from_window(peer) {
        return Err(Failure::denied(
            "Only a GladTerm window runs the commands of a plugin.",
        ));
    }
    Ok(())
}

/// The permissions in the settings at this moment.
async fn policy() -> io::Result<Policy> {
    // A read from a dead disk keeps its thread after nobody waits any more, so
    // the next request must not take another one.
    static ONE: Semaphore = Semaphore::const_new(1);
    let end = soon();
    let turn = timeout_at(end.into(), ONE.acquire()).await;
    let turn = turn.map_err(no_answer)?;
    let load = |dir: PathBuf| Policy::load(&dir);
    aside(end, move || {
        let _until_read = turn;
        startup::config_dir().map(load).unwrap_or_default()
    })
    .await
}

/// The number of a session means another terminal in the next service at the same
/// path. The command comes again after a question, so this also covers the time
/// that the user needed.
fn check_instance(call: &Call, own: &str) -> Result<(), Failure> {
    if call.instance.as_ref().is_some_and(|named| named != own) {
        return Err(Failure::missing(
            "This terminal belongs to another GladTerm service.",
        ));
    }
    Ok(())
}

/// Where a calling process belongs.
#[derive(Default)]
struct Origin {
    session: Option<u64>,
    agent: Option<&'static str>,
    /// Its GLADTERM_SESSION if no parent is the shell of a session.
    token: Option<String>,
}

/// Follow the parents of a process to the shell of a session. A process that
/// left its session still has the variable in its request, which can only add
/// limits. `shells` has the process and number of each session.
fn trace(pid: u32, claim: Option<String>, shells: &[(u32, u64)]) -> io::Result<Origin> {
    let mut origin = Origin::default();
    let mut next = process::identity(pid);
    if next.is_none() {
        return Err(io::Error::other("Cannot identify the calling process."));
    }
    // A cycle cannot exist, but the table can change while we read it.
    for _ in 0..256 {
        let Some(process) = next.filter(|process| process.pid > 1) else {
            break;
        };
        let executable = process::executable(process.pid);
        let name = executable
            .as_deref()
            .and_then(process::program)
            .unwrap_or_default();
        origin.agent = origin.agent.or_else(|| {
            let agent = agents::identify(
                &name,
                || process::arguments(process.pid),
                || executable.clone(),
                agents::follow,
            );
            Some(agent?.name)
        });
        let shell = shells.iter().find(|(shell, _)| *shell == process.pid);
        if let Some((_, id)) = shell {
            origin.session = Some(*id);
            return Ok(origin);
        }
        next = process::identity(process.parent);
    }
    origin.token = claim.or_else(|| process::variable(pid, "GLADTERM_SESSION"));
    Ok(origin)
}

/// Turn a reply of the catalog into JSON.
fn done(reply: impl Serialize) -> Result<Value, Failure> {
    serde_json::to_value(reply).map_err(|e| io::Error::from(e).into())
}

impl Server {
    /// Check the permission, then run the command. Nothing here retries.
    pub async fn command(&self, call: Call, pid: Option<u32>) -> Result<Value, Failure> {
        let spec = call.spec()?;
        check_instance(&call, &self.instance)?;
        let request = ServiceRequest::new(&call)?;
        let level = call.level(spec);
        let mut order = Order {
            caller: Caller::default(),
            target: self.target(&call, spec)?,
            approved: self.questions.approved(&call),
            call,
            pid: pid.ok_or_else(|| Failure::denied("Cannot identify the calling process."))?,
        };
        let result = match self.permit(&order, level, order.target).await {
            Ok(caller) => {
                order.caller = caller;
                self.dispatch(request, &order).await
            }
            Err(failure) => Err(failure),
        };
        if result.as_ref().is_err_and(|e| e.question.is_some()) {
            // It comes again after the next answer. Nothing has happened yet.
            self.questions.keep(order.approved);
        }
        result
    }

    async fn dispatch(&self, request: ServiceRequest, order: &Order) -> Result<Value, Failure> {
        match request {
            ServiceRequest::Window(request) => self.window(request, order).await,
            ServiceRequest::Tab(request) => self.tab(request, order).await,
            ServiceRequest::Pane(request) => self.pane(request, order).await,
            ServiceRequest::Dock(request) => self.dock(request, order).await,
            ServiceRequest::Layout(request) => self.layout(request, order).await,
            ServiceRequest::Terminal(request) => self.terminal(request, order).await,
            ServiceRequest::Agent(request) => self.agent(request, order).await,
            ServiceRequest::File(request) => self.file(request, order).await,
            ServiceRequest::Editor(request) => self.editor(request, order).await,
            ServiceRequest::Git(request) => self.git(request, order).await,
            ServiceRequest::Search(request) => self.search(request, order).await,
            ServiceRequest::Screenshot(request) => self.screenshot(request, order).await,
            ServiceRequest::Notification(request) => self.notification(request, order).await,
            ServiceRequest::Events(request) => self.events(request, order).await,
            ServiceRequest::Settings(request) => self.settings(request, order).await,
            ServiceRequest::Theme(request) => self.theme(request, order).await,
            ServiceRequest::Icons(request) => self.icons(request, order).await,
            ServiceRequest::Shortcut(request) => self.shortcut(request, order).await,
            ServiceRequest::Plugin(request) => self.plugin(request, order).await,
            ServiceRequest::Host(request) => self.host(request, order).await,
            ServiceRequest::Update(request) => self.update(request, order).await,
            ServiceRequest::Restart(request) => match request {},
            ServiceRequest::Permission(request) => self.permission(request, order).await,
            ServiceRequest::Guide(request) => self.guide(request, order).await,
            ServiceRequest::Skill(request) => self.skill(request, order).await,
            ServiceRequest::Status(request) => self.status(request, order).await,
        }
    }

    fn target(&self, call: &Call, spec: &Spec) -> Result<Option<u64>, Failure> {
        if spec.object != Object::Terminal {
            return Ok(None);
        }
        let target = call.target;
        if target.pane.is_some() || target.tab.is_some() {
            return Err(Failure::usage("The service knows sessions, not panes."));
        }
        let id = target
            .session
            .or_else(|| self.own_session(call.caller.as_deref()?));
        id.map(|id| self.find_session(id).map(|_| id)).transpose()
    }

    /// A session by its number. Do not keep it across an await longer than
    /// needed: a closed terminal lives as long as somebody holds it.
    pub fn find_session(&self, id: u64) -> Result<Rc<Session>, Failure> {
        self.session(id)
            .map_err(|_| Failure::missing(format!("No session {id}. See terminal list.")))
    }

    /// Check a permission. `command` already did this for the level and the
    /// target of the command. Call it again before another terminal is read or
    /// written, and after a wait before writing: the agent in the terminal can
    /// need approval by now. After a question the whole command runs again, so
    /// call it before the first change. Returns who asks.
    pub async fn permit(
        &self,
        order: &Order,
        level: Level,
        session: Option<u64>,
    ) -> Result<Caller, Failure> {
        let query = Query {
            pid: order.pid,
            call: order.call.clone(),
            level,
            object: session.map(|id| format!("{}:{id}", self.instance)),
            approved: false,
        };
        let verdict = self.authorize(&query, &order.approved).await?;
        match verdict.decision {
            Decision::Allow => Ok(verdict.caller),
            Decision::Deny(reason) => Err(Failure::denied(reason)),
            Decision::Ask => Err(Failure {
                question: verdict.question,
                ..Failure::denied(
                    "This needs the user's permission. Open a GladTerm window, which can ask.",
                )
            }),
        }
    }

    /// Remember what an agent may type or start through a window or launcher.
    pub fn drives(&self, query: &Query, verdict: &Verdict) {
        if verdict.decision == Decision::Allow && query.level == Level::Input {
            let session = query.object.as_deref();
            let session = session.and_then(|token| self.own_session(token));
            // The window writes to agents only, and refuses this.
            let refused = |id: u64| {
                query.call.command.starts_with("agent ")
                    && self
                        .session(id)
                        .is_ok_and(|session| activity::summary(id, &session).agent.is_none())
            };
            if session.is_some_and(refused) {
                return;
            }
            self.questions.drives(&verdict.caller, session, &query.call);
        }
    }

    /// The only place that decides about permissions, also for the windows.
    pub async fn authorize(&self, query: &Query, approved: &[Asked]) -> io::Result<Verdict> {
        let origin = self.origin(query.pid, query.call.caller.clone()).await?;
        let own_files = writes_own_files(&query.call, query.level).await?;
        let policy = policy().await?;
        let object = match &query.object {
            Some(token) => {
                let id = self
                    .own_session(token)
                    .ok_or_else(|| io::Error::other("Session service changed."))?;
                Some(Accessed {
                    session: id,
                    waits: query.level == Level::Input && self.waits(id).await?,
                })
            }
            None => None,
        };
        // Nothing may wait from here on. The caller writes right after this.
        let caller = self.caller(origin)?;
        let (caller, mut decision) =
            judge(&policy, &self.questions, caller, query, object, own_files)?;
        let (mut number, mut receiver) = (None, None);
        if decision == Decision::Ask {
            let question = Question {
                caller: caller.clone(),
                call: query.call.clone(),
                level: query.level,
                session: object.map(|object| object.session),
            };
            let session = question.session.map(|id| self.session(id)).transpose()?;
            let now = session.map(|session| session.receiver());
            let answered = approved.iter().filter(|asked| asked.question == question);
            let answered = answered
                .map(|asked| now.as_ref().is_none_or(|now| asked.fits(now)))
                .reduce(|any, fits| any || fits);
            let agreed = query
                .approved
                .then(|| self.questions.agreed(&question, now.as_ref()))
                .flatten();
            if let Some(fits) = agreed.or(answered) {
                decision = if fits {
                    Decision::Allow
                } else {
                    Decision::Deny(CHANGED.into())
                };
                receiver = now
                    .and_then(|now| now.foreground())
                    .map(|now| (now.group, now.program));
            } else {
                number = Some(self.questions.open(Asked {
                    question,
                    receiver: now,
                }));
            }
        }
        Ok(Verdict {
            caller,
            decision,
            question: number,
            receiver,
        })
    }

    /// Whether an agent in this terminal waits for a person.
    async fn waits(&self, id: u64) -> io::Result<bool> {
        self.recognize(Some(id)).await;
        let job = activity::job(id, &*self.session(id)?, Some(true));
        Ok(tokio::task::spawn_blocking(move || job.waits()).await??.0)
    }

    /// Let the programs in this session, or in all of them, have a name.
    pub async fn recognize(&self, only: Option<u64>) {
        let sessions: Vec<_> = self
            .sessions
            .borrow()
            .iter()
            .filter(|(id, _)| only.is_none_or(|only| only == **id))
            .map(|(_, session)| session.clone())
            .collect();
        for session in sessions {
            session.recognize().await;
        }
    }

    async fn origin(&self, pid: u32, claim: Option<String>) -> io::Result<Origin> {
        let shells: Vec<_> = self
            .sessions
            .borrow()
            .iter()
            .map(|(id, session)| (session.pid, *id))
            .collect();
        let mut origin = aside(soon(), move || trace(pid, claim, &shells)).await??;
        origin.session = origin.session.or_else(|| {
            self.own_session(origin.token.as_deref()?)
                .filter(|id| self.sessions.borrow().contains_key(id))
        });
        if origin.session.is_some() {
            self.recognize(origin.session).await;
        }
        Ok(origin)
    }

    fn caller(&self, origin: Origin) -> io::Result<Caller> {
        let Some(id) = origin.session else {
            return Ok(Caller::default());
        };
        let foreground = activity::summary(id, &*self.session(id)?).agent;
        Ok(Caller {
            session: Some(id),
            agent: foreground
                .or_else(|| origin.agent.map(str::to_owned))
                .or_else(|| self.questions.driver(id)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::{
        commands::find,
        permission::{Reply, Saved},
    };

    fn query(command: &str, level: Level, plugin: Option<&str>) -> Query {
        let mut call = Call::new(find(command).unwrap());
        call.plugin = plugin.map(str::to_owned);
        Query {
            pid: 1,
            call,
            level,
            object: None,
            approved: false,
        }
    }

    fn claude() -> Caller {
        Caller {
            session: Some(1),
            agent: Some("claude".into()),
        }
    }

    #[test]
    fn a_plugin_never_acts_as_the_user() {
        let questions = Questions::default();
        let judge = |level, plugin, own_files| {
            let query = query("terminal read", level, plugin);
            let user = Caller::default();
            judge(
                &Policy::default(),
                &questions,
                user,
                &query,
                None,
                own_files,
            )
            .unwrap()
        };
        assert_eq!(
            judge(Level::Manage, None, true),
            (Caller::default(), Decision::Allow)
        );
        for level in [Level::Read, Level::Input, Level::Manage] {
            let (caller, decision) = judge(level, Some("cat"), false);
            assert_eq!(caller.agent.as_deref(), Some("plugin:cat"));
            assert_eq!(decision, Decision::Ask);
            // It cannot write the settings with the permissions either.
            let (_, decision) = judge(level, Some("cat"), true);
            assert!(matches!(decision, Decision::Deny(_)));
        }
    }

    #[test]
    fn a_session_number_counts_only_in_its_own_service() {
        let mut call = query("terminal read", Level::Read, Some("cat")).call;
        assert!(check_instance(&call, "new").is_ok());
        call.instance = Some("old".into());
        assert!(check_instance(&call, "old").is_ok());
        assert!(check_instance(&call, "new").is_err());
    }

    #[test]
    fn the_name_of_a_plugin_gives_no_rights() {
        let saved = |agent: &str| Saved {
            agent: agent.into(),
            level: Level::Read,
        };
        let questions = Questions::default();
        let judge = |saved: Vec<Saved>, plugin| {
            let policy = Policy {
                saved,
                ..Policy::default()
            };
            let query = query("terminal read", Level::Read, Some(plugin));
            judge(&policy, &questions, claude(), &query, None, false)
        };
        // An agent that claims a plugin with more rights, and the reverse.
        let (_, decision) = judge(vec![saved("plugin:cat")], "cat").unwrap();
        assert_eq!(decision, Decision::Ask);
        let (_, decision) = judge(vec![saved("claude")], "cat").unwrap();
        assert_eq!(decision, Decision::Ask);
        let both = vec![saved("claude"), saved("plugin:cat")];
        assert_eq!(judge(both.clone(), "cat").unwrap().1, Decision::Allow);
        assert_eq!(judge(both, "dog").unwrap().1, Decision::Ask);
        assert!(judge(vec![], "cat\n").is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_a_window_names_a_plugin() {
        let (here, _there) = UnixStream::pair().unwrap();
        let call = |plugin| query("pane list", Level::Layout, plugin).call;
        // This test is no window.
        assert!(check_plugin(&call(None), &here).is_ok());
        let refused = check_plugin(&call(Some("cat")), &here).unwrap_err();
        assert_eq!(refused.code, Code::Denied);
    }

    #[test]
    fn an_answer_for_a_plugin_serves_one_command_of_that_plugin() {
        let questions = Questions::default();
        let asked = |plugin| {
            let call = query("terminal send", Level::Input, plugin).call;
            let question = Question {
                caller: Caller::plugin(plugin.unwrap_or("cat")).unwrap(),
                call,
                level: Level::Input,
                session: Some(2),
            };
            Asked {
                question,
                receiver: None,
            }
        };
        let cat = asked(Some("cat"));
        // A window that asks for more gets one command as well.
        let number = questions.open(cat.clone());
        questions.answer(number, Reply::Session).unwrap();
        assert!(questions.granted(&cat.question.caller).is_empty());
        // Neither the command line nor another plugin can use it.
        assert!(questions.approved(&asked(None).question.call).is_empty());
        assert!(
            questions
                .approved(&asked(Some("dog")).question.call)
                .is_empty()
        );
        assert_eq!(questions.approved(&cat.question.call), [cat]);
    }
}
