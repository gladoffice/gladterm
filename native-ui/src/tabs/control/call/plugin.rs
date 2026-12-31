//! The command of a button that a plugin drew. It takes the same way as a
//! command from outside, but the service sees `plugin:ID` instead of the user.
use super::{REFUSED, failure, forward, older_service, run};
use crate::{
    chat_view::clean_paste,
    i18n::msg,
    packages::{self, Ended},
    tabs::Tabs,
    theme::Preferences,
    wire,
};
use futures_lite::future;
use gladterm_control::{
    commands::{Call, Code, Failure, Object, Place, Target},
    permission::{Caller, Rule, Verdict},
};
use gpui::{AsyncWindowContext, Context, EntityId, Task, WeakEntity, Window, canvas, prelude::*};
use serde_json::Value;
use std::io;
use unicode_width::UnicodeWidthStr;

/// Whether the service judged the one who asked. The window itself counts as
/// the user, so nothing else may be taken for a permission of a plugin.
pub(super) fn is_caller(call: &Call, verdict: &Verdict) -> bool {
    let Some(id) = &call.plugin else { return true };
    Caller::plugin(id).is_some_and(|plugin| plugin == verdict.caller)
}

/// It refuses the field, or does not know the request at all.
pub(super) fn is_older(e: &str) -> bool {
    ["plugin", "instance"]
        .iter()
        .any(|field| e.contains(&format!("unknown field `{field}`")))
        || older_service(&io::Error::other(e))
        || e.starts_with("unknown variant `command`")
}

pub(super) fn older() -> Failure {
    Failure::denied(
        "The running GladTerm service is older than this window and cannot check what a plugin may do. Restart it with gladterm restart service.",
    )
}

/// The message box shows such a text from its beginning to its end.
fn is_short(text: &str) -> bool {
    // Several characters become a line break there.
    let text = clean_paste(text);
    text.split('\n').count() <= 3 && text.width().max(text.chars().count()) <= 160
}

impl Tabs {
    /// Put a short text of `agent draft` into the Chat around the button. It needs
    /// no question, because the user sees all of it there before sending it. It
    /// never takes the place of another text. `None` if the command means anything
    /// else or the user forbids input, and then it takes the way of the others.
    fn draft_here(
        &self,
        owner: EntityId,
        call: &Call,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, Failure>> {
        let page = self.terminal_in(call.target.pane?)?.clone();
        let text = call.args.get("text")?.as_str()?;
        let replaces = call.args.get("replace").is_some_and(|value| *value == true);
        let waits = self.waits(page.read(cx)) || page.read(cx).asks();
        let denied = cx.global::<Preferences>().agent_input == Rule::Deny;
        let here = call.command == "agent draft" && page.entity_id() == owner;
        if !here || !is_short(text) || replaces || waits || denied {
            return None;
        }
        let result = page.update(cx, |page, cx| page.put_draft(text, false, true, w, cx));
        Some(result.map(|_| Value::Null).map_err(failure))
    }

    /// Run the command of a button. Only call this for a click of the user. Like
    /// a launcher that somebody interrupts, a plugin that stops takes back its
    /// question and does not wait for the result.
    pub(crate) fn run_for_plugin(
        &mut self,
        id: &str,
        owner: EntityId,
        mut call: Call,
        ended: Ended,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<Value, Failure>> {
        call.plugin = Some(id.to_owned());
        let id = id.to_owned();
        let drafted = self.draft_here(owner, &call, w, cx);
        cx.spawn_in(w, async move |tabs, cx| {
            let work = async {
                Some(match drafted {
                    Some(result) => result,
                    None => answer(&tabs, call, cx).await,
                })
            };
            let result = future::or(work, async {
                let _ = ended.recv().await;
                None
            })
            .await;
            let _ = tabs.update_in(cx, |tabs, w, cx| {
                tabs.drop_question(w, cx);
                // The user knows what they refused.
                if let Some(Err(failure)) = &result
                    && failure.message != REFUSED
                {
                    let text = msg(
                        "The command of the plugin {} failed. {}",
                        &[&id, &failure.message],
                    );
                    tabs.show_message(text, cx);
                }
            });
            result.unwrap_or_else(|| Err(Failure::denied("The plugin stopped.")))
        })
    }

    /// Tells the plugins what a frame shows, once all views have drawn.
    pub(in crate::tabs) fn after_plugins(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !packages::enabled(cx) {
            return None;
        }
        let pane = self.groups.get(self.group).map(|group| {
            let page = self.terminal_in(group.selected).map(|page| page.read(cx));
            let local = page.filter(|page| page.route.host().is_none());
            (group.selected, local.map(|page| page.view.id))
        });
        let pages = self.pages.iter();
        let shown = pages.filter(|(key, _)| self.pane_visible(*key));
        let shown: Vec<_> = shown.map(|(_, page)| page.read(cx)).collect();
        let waits = shown.iter().any(|page| page.asks() || self.waits(page));
        let tips = if waits || self.question_open() {
            packages::Tips::None
        } else if shown.iter().all(|page| page.in_chat()) {
            packages::Tips::All
        } else {
            packages::Tips::Own
        };
        let service = self.command_service().ok();
        let drew = canvas(
            move |_, w, cx| {
                let window = w.window_handle().window_id();
                packages::drew(window, pane, tips, || service, cx);
            },
            |_, _, _, _| {},
        );
        Some(drew.absolute().size_0())
    }

    /// The service knows sessions and no panes.
    fn for_service(&self, call: &mut Call, cx: &Context<Self>) -> Result<String, Failure> {
        let spec = call.spec()?;
        let another = || Failure::missing("This terminal belongs to another GladTerm service.");
        if spec.object == Object::Terminal && call.target.session.is_none() {
            let none = || Failure::missing("This pane has no terminal. See pane list.");
            let pane = self.target(spec, call.target, None, cx)?.ok_or_else(none)?;
            let token = self.terminal_token(pane, cx)?.ok_or_else(none)?;
            let session = token.split_once(':').and_then(|(instance, session)| {
                // Every service counts its sessions from 1.
                (self.local_instance() == Some(instance)).then(|| session.parse().ok())?
            });
            let session = session.ok_or_else(another)?;
            call.target = Target {
                session: Some(session),
                ..Target::default()
            };
        }
        if call.target.session.is_some() {
            // Another service can listen at this path by the time this arrives.
            let instance = self.local_instance().ok_or_else(another)?;
            call.instance = Some(instance.to_owned());
        }
        Ok(self.command_service()?)
    }
}

async fn answer(
    tabs: &WeakEntity<Tabs>,
    mut call: Call,
    cx: &mut AsyncWindowContext,
) -> Result<Value, Failure> {
    let closed = |_| Failure::missing("The window closed.");
    if call.spec()?.place != Place::Service {
        let number = tabs.update(cx, |tabs, _| tabs.window_number());
        number
            .map_err(closed)?
            .ok_or_else(|| Failure::missing("This window takes no commands. Open a new one."))?;
        let value = run(tabs, None, std::process::id(), call.clone(), cx).await?;
        return check(&call, value);
    }
    let service = tabs.update(cx, |tabs, cx| tabs.for_service(&mut call, cx));
    let service = service.map_err(closed)??;
    loop {
        // A reply can have megabytes, and this is the thread of the window.
        let (path, sent) = (service.clone(), call.clone());
        let work = cx.background_spawn(async move {
            let value = wire::command(&path, &sent).await?;
            check(&sent, value)
        });
        match work.await {
            // It refused before any change. Once the user allows it, the same
            // command may run.
            Err(failure) if let Some(question) = failure.question => {
                forward(tabs, question, cx).await?;
            }
            Err(failure) if is_older(&failure.message) => return Err(older()),
            result => return result,
        }
    }
}

/// A result can say that the command did not work, as in the launcher.
fn check(call: &Call, value: Value) -> Result<Value, Failure> {
    match (call.spec()?.problem)(&value) {
        Some(problem) => Err(Failure::new(Code::Failed, problem)),
        None => Ok(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::{commands::find, permission::Decision};

    fn call() -> Call {
        let mut call = Call::new(find("pane list").unwrap());
        call.plugin = Some("cat".into());
        call
    }

    #[test]
    fn only_a_verdict_about_the_plugin_counts() {
        let verdict = |caller| Verdict {
            caller,
            decision: Decision::Allow,
            question: None,
            receiver: None,
        };
        assert!(is_caller(&call(), &verdict(Caller::plugin("cat").unwrap())));
        // The user, an agent and another plugin.
        assert!(!is_caller(&call(), &verdict(Caller::default())));
        let claude = Caller {
            session: Some(1),
            agent: Some("claude".into()),
        };
        assert!(!is_caller(&call(), &verdict(claude)));
        assert!(!is_caller(
            &call(),
            &verdict(Caller::plugin("dog").unwrap())
        ));
        let mut wrong = call();
        wrong.plugin = Some("cat dog".into());
        assert!(!is_caller(&wrong, &verdict(Caller::default())));
    }

    #[test]
    fn a_text_without_a_question_has_three_lines_of_160_columns() {
        for (short, long) in [
            ("a".repeat(160), "a".repeat(161)),
            ("字".repeat(80), "字".repeat(81)),
            ("one\ntwo\nthree".into(), "one\n\n\nfour".into()),
            ("one\r\ntwo".into(), "one\r\u{2028}\u{85}four".into()),
        ] {
            assert!(is_short(&short), "{short:?}");
            assert!(!is_short(&long), "{long:?}");
        }
    }

    #[test]
    fn a_command_that_found_a_problem_did_not_work() {
        let bad = Call::new(find("file verify-checksums").unwrap());
        let reply = |ok| {
            serde_json::json!({
                "ok": ok, "counts": {}, "files": [], "unknown_lines": [], "all": false
            })
        };
        assert!(check(&bad, reply(true)).is_ok());
        assert!(check(&bad, reply(false)).is_err());
        assert!(check(&call(), Value::Null).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn an_older_service_runs_nothing_for_a_plugin() {
        use std::io::{BufRead, BufReader, Write};
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("control");
        let listener = gladterm_control::UnixListener::bind(&path).unwrap();
        let service = std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            client
                .write_all(b"{\"error\":\"unknown field `plugin`, expected one of `command`\"}\n")
                .unwrap();
            line
        });
        let failed = async_io::block_on(wire::command(path.to_str().unwrap(), &call()));
        let failed = failed.unwrap_err();
        assert!(is_older(&failed.message), "{failed}");
        let sent: Value = serde_json::from_str(&service.join().unwrap()).unwrap();
        assert_eq!(
            (&sent["op"], &sent["plugin"]),
            (&"command".into(), &"cat".into())
        );
        for older in [
            "unknown variant `authorize`, x",
            "unknown variant `command`, x",
            "unknown field `instance`, x",
        ] {
            assert!(is_older(older));
        }
        assert!(!is_older("No session 3."));
    }
}
