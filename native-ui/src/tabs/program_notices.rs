//! Notifications that programs send with OSC 99. The service hands them to the
//! window that controls their terminal, and the list of notifications treats them like those of
//! `gladterm notification show`. One idle connection for each service is enough.
use super::{Client, Mode, Tabs};
use crate::wire;
use gladterm_control::{commands::notification::Urgency, permission::Caller};
use gpui::{Context, Entity, Task, Window};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(tag = "name", rename_all = "lowercase")]
enum Line {
    Notice {
        session: u64,
        number: u64,
        replaces: Option<u64>,
        title: String,
        text: Option<String>,
        urgency: Urgency,
        when: When,
        /// The program wants to know what becomes of it.
        report: bool,
    },
    Withdrawn {
        session: u64,
        number: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum When {
    Always,
    Unfocused,
    Invisible,
}

/// A new service at the same path gives the same numbers to other sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Service {
    path: String,
    instance: String,
}

impl Service {
    pub(super) fn of(page: &Client) -> Self {
        Self {
            path: page.route.path().to_owned(),
            instance: page.view.instance.clone(),
        }
    }
}

pub(super) struct Shown {
    service: Service,
    session: u64,
    /// As the service counts.
    number: u64,
    /// In the list or in the notice of the window.
    message: u64,
    report: bool,
}

#[derive(Default)]
pub(super) struct ProgramNotices {
    services: HashMap<String, Task<()>>,
    shown: Vec<Shown>,
}

impl ProgramNotices {
    /// A program can only mean its own notifications.
    fn take(&mut self, service: &Service, session: u64, number: u64) -> Option<Shown> {
        let own = |s: &Shown| s.service == *service && s.session == session && s.number == number;
        let i = self.shown.iter().position(own)?;
        Some(self.shown.swap_remove(i))
    }

    /// A new service at this path counts from the start.
    fn connected(&mut self, service: &Service) {
        self.shown
            .retain(|s| s.service.path != service.path || s.service == *service);
    }

    /// These messages go to another window, which answers their programs.
    pub(super) fn release(&mut self, messages: &[u64]) -> Vec<Shown> {
        let goes = |s: &mut Shown| messages.contains(&s.message);
        self.shown.extract_if(.., goes).collect()
    }

    pub(super) fn receive(&mut self, shown: Vec<Shown>) {
        self.shown.extend(shown);
    }

    pub(super) fn messages_of(&self, terminals: &[(Service, u64)]) -> Vec<u64> {
        let from = |s: &&Shown| terminals.contains(&(s.service.clone(), s.session));
        self.shown.iter().filter(from).map(|s| s.message).collect()
    }
}

impl Tabs {
    /// Listen to every service that a tab uses, and to no other.
    pub(super) fn follow_programs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut services = std::mem::take(&mut self.program_notices.services);
        for (_, page) in &self.pages {
            let path = page.read(cx).route.path();
            if self.program_notices.services.contains_key(path) {
                continue;
            }
            let path = path.to_owned();
            let task = services
                .remove(&path)
                .unwrap_or_else(|| Self::follow_service(path.clone(), w, cx));
            self.program_notices.services.insert(path, task);
        }
    }

    // The task knows a path only. It must not keep an SSH tunnel alive.
    fn follow_service(path: String, w: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(w, async move |this, cx| {
            match wire::Changes::notices(&path).await {
                Ok(mut lines) => {
                    let service = Service {
                        path: path.clone(),
                        instance: lines.instance.clone(),
                    };
                    let known = this.update(cx, |tabs, _| tabs.program_notices.connected(&service));
                    if known.is_err() {
                        return;
                    }
                    while let Ok(line) = lines.next().await {
                        let Ok(line) = serde_json::from_value(line) else {
                            continue;
                        };
                        let done = this
                            .update_in(cx, |tabs, w, cx| tabs.program_line(&service, line, w, cx));
                        if done.is_err() {
                            return;
                        }
                    }
                }
                // An older service refuses. Do not ask it again.
                Err(e) if e.kind() == std::io::ErrorKind::Unsupported => return,
                Err(_) => {}
            }
            // The next change of the layout or F5 connects again.
            let _ = this.update(cx, |tabs, _| {
                if let Some(task) = tabs.program_notices.services.remove(&path) {
                    task.detach();
                }
            });
        })
    }

    fn controlling(
        &self,
        service: &Service,
        session: u64,
        cx: &Context<Self>,
    ) -> Option<&(u64, Entity<Client>)> {
        self.pages.iter().find(|(_, page)| {
            let page = page.read(cx);
            page.view.id == session
                && !page.view.watching()
                && !matches!(page.mode, Mode::Disconnected)
                && Service::of(page) == *service
        })
    }

    fn program_line(
        &mut self,
        service: &Service,
        line: Line,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (session, number, replaces, title, text, urgency, when, report) = match line {
            Line::Withdrawn { session, number } => {
                return self.withdraw_program_notice(service, session, number, cx);
            }
            Line::Notice {
                session,
                number,
                replaces,
                title,
                text,
                urgency,
                when,
                report,
            } => (
                session, number, replaces, title, text, urgency, when, report,
            ),
        };
        let Some((pane, page)) = self.controlling(service, session, cx) else {
            return;
        };
        let (pane, page) = (*pane, page.clone());
        if let Some(old) = replaces {
            self.withdraw_program_notice(service, session, old, cx);
        }
        let client = page.read(cx);
        let focused = w.is_window_active()
            && self.current.is_some_and(|i| self.pages[i].0 == pane)
            && client.active;
        let visible = w.is_visible() && client.area.is_some();
        let wanted = match when {
            When::Always => true,
            When::Unfocused => !focused,
            When::Invisible => !visible,
        };
        // The user looks at this terminal.
        let seen = w.is_window_active() && self.pane_visible(pane);
        // Session numbers of another computer mean nothing here. Name it instead.
        let (from, title) = match client.route.host() {
            None => (Some(session), title),
            Some(host) => (None, format!("{} · {session} · {title}", host.target)),
        };
        let from = Caller {
            session: from,
            agent: None,
        };
        let added = wanted
            .then(|| self.add_message(from, pane, (title, text, urgency), seen, w, cx))
            .and_then(Result::ok);
        match added {
            Some((message, _, _)) => self.program_notices.shown.push(Shown {
                service: service.clone(),
                session,
                number,
                message,
                report,
            }),
            // Nobody will see it. Let the program stop waiting.
            None if report => {
                let _ = page.read(cx).view.notified(number, false);
            }
            None => {}
        }
        self.sweep_program_notices(cx);
    }

    fn withdraw_program_notice(
        &mut self,
        service: &Service,
        session: u64,
        number: u64,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.program_notices.take(service, session, number) {
            self.take_back_notification(old.message, cx);
            self.clear_notifications(&[old.message], cx);
            cx.notify();
        }
    }

    /// The user opened a message. It can belong to a program.
    pub(super) fn program_notice_opened(&mut self, message: u64, cx: &Context<Self>) {
        let shown = &mut self.program_notices.shown;
        if let Some(i) = shown.iter().position(|s| s.message == message) {
            let shown = shown.swap_remove(i);
            self.answer_program(&shown, true, cx);
        }
    }

    /// Tell programs that wait about messages that left the list and the window.
    pub(super) fn close_program_notices(&mut self, cx: &Context<Self>) {
        if self.program_notices.shown.iter().any(|s| s.report) {
            self.sweep_program_notices(cx);
        }
    }

    fn sweep_program_notices(&mut self, cx: &Context<Self>) {
        let kept: Vec<_> = self
            .notifications(cx)
            .iter()
            .map(|entry| entry.id)
            .collect();
        let shown = std::mem::take(&mut self.program_notices.shown);
        for shown in shown {
            if kept.contains(&shown.message) || self.shows_message(shown.message) {
                self.program_notices.shown.push(shown);
            } else {
                self.answer_program(&shown, false, cx);
            }
        }
    }

    fn answer_program(&self, shown: &Shown, opened: bool, cx: &Context<Self>) {
        if shown.report
            && let Some((_, page)) = self.controlling(&shown.service, shown.session, cx)
        {
            let _ = page.read(cx).view.notified(shown.number, opened);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_the_service_are_understood() {
        let line = r#"{"number":4,"replaces":null,"title":"T","text":"B","urgency":"low",
            "when":"unfocused","report":true,"session":2,"time":1.5,"name":"notice"}"#;
        let Ok(Line::Notice { number, when, .. }) = serde_json::from_str(line) else {
            panic!("not a notification")
        };
        assert_eq!((number, when), (4, When::Unfocused));
        let line = r#"{"number":4,"session":2,"time":1.5,"name":"withdrawn"}"#;
        assert!(matches!(
            serde_json::from_str(line),
            Ok(Line::Withdrawn {
                session: 2,
                number: 4
            })
        ));
    }

    #[test]
    fn a_program_withdraws_only_its_own_notification() {
        let service = |path: &str, instance: &str| Service {
            path: path.into(),
            instance: instance.into(),
        };
        let shown = |path: &str, session| Shown {
            service: service(path, "old"),
            session,
            number: 1,
            message: 10 + session,
            report: false,
        };
        let mut notices = ProgramNotices {
            shown: vec![shown("a", 1), shown("a", 2), shown("b", 1)],
            ..Default::default()
        };
        let (a, b) = (service("a", "old"), service("b", "old"));
        assert!(notices.take(&b, 2, 1).is_none());
        assert!(notices.take(&a, 1, 2).is_none());
        // Another service at this path uses the same numbers.
        assert!(notices.take(&service("a", "new"), 2, 1).is_none());
        assert_eq!(notices.take(&a, 2, 1).unwrap().message, 12);
        assert_eq!(notices.shown.len(), 2);
        assert_eq!(notices.messages_of(&[(b.clone(), 1), (a, 2)]), [11]);
        assert!(notices.messages_of(&[(service("b", "new"), 1)]).is_empty());
        // The same service after a lost connection still has them, a new one has not.
        notices.connected(&b);
        notices.connected(&service("a", "new"));
        assert_eq!(notices.shown.len(), 1);
        assert!(notices.take(&b, 1, 1).is_some());

        // In another window the program can still take its notification back.
        let mut old = ProgramNotices {
            shown: vec![shown("a", 1), shown("a", 2)],
            ..Default::default()
        };
        let mut new = ProgramNotices::default();
        new.receive(old.release(&[11, 99]));
        let a = service("a", "old");
        assert!(old.take(&a, 1, 1).is_none() && old.take(&a, 2, 1).is_some());
        assert_eq!(new.take(&a, 1, 1).unwrap().message, 11);
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_osc_data() {
    use crate::platform::mutations::bytes;
    let notice = br#"{"number":4,"title":"T","text":"B","urgency":"low","when":"unfocused","report":true,"session":2,"name":"notice"}"#;
    bytes(notice, |data| {
        let result = serde_json::from_slice::<Line>(data);
        if data == notice {
            assert!(matches!(result, Ok(Line::Notice { number: 4, .. })));
        }
        if let Ok(Line::Notice { title, text, .. }) = result {
            assert!(title.len() + text.unwrap_or_default().len() <= data.len());
        }
    });
    let copy = br#"{"ok":true,"copy":{"primary":false,"text":"a\u200bb"}}"#;
    bytes(copy, |data| {
        let copied = serde_json::from_slice::<wire::Answer>(data)
            .ok()
            .and_then(|answer| answer.copy);
        if data == copy {
            assert_eq!(copied.as_ref().unwrap().text, "a\u{200b}b");
        }
        assert!(copied.is_none_or(|copy| copy.text.len() <= data.len()));
    });
    let seed = br#"{"directory":"/work","progress":[1,42],"links":[{"uri":"https://example.com","row":0,"start":1,"end":2}]}"#;
    bytes(seed, |data| {
        let terminal = serde_json::from_slice::<crate::terminal::Terminal>(data);
        if data == seed {
            assert_eq!(terminal.as_ref().unwrap().links.len(), 1);
        }
        if let Ok(terminal) = terminal {
            for link in terminal.links {
                if let Some(url) = crate::grid::web_url(&link.uri) {
                    assert!(matches!(url.scheme(), "http" | "https") && url.host().is_some());
                }
            }
        }
    });
}
