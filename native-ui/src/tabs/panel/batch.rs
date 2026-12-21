//! Only act on the session IDs shown in this picker, on the same daemon.
//! An independent claim for each detached session protects other controllers.
use super::{Panel, Route, Sessions, Tabs, wire};
use crate::{
    grid::Metrics,
    i18n::{msg, tr},
    tabs::{Group, Settings},
};
use futures_util::{StreamExt, stream};
use gpui::{AppContext, Context, Window};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) enum Batch {
    EndAll,
    Attach,
}

pub(in crate::tabs) enum Confirm {
    End(usize),
    EndAll(Available),
    Attach(Vec<u64>),
}

#[derive(Default)]
pub(in crate::tabs) struct Available {
    pub count: usize,
    pub attach: Vec<u64>,
    pub end: Vec<u64>,
}

const WARN_TABS: usize = 5;

impl Tabs {
    pub(super) fn available(
        &self,
        route: &Route,
        list: &wire::SessionList,
        picker: &super::Picker,
        cx: &Context<Self>,
    ) -> Available {
        let mut available = Available::default();
        for &i in &picker.rows {
            if picker
                .marked
                .as_ref()
                .is_some_and(|marked| !marked.contains(&i))
            {
                continue;
            }
            available.count += 1;
            let entry = &list.entries[i];
            let tab = self.session_index(route, &list.instance, entry.id, cx);
            if !self.can_end(tab, entry, &list.instance, cx) {
                continue;
            }
            if tab.is_some_and(|t| self.pages[t].1.read(cx).conversation.has_draft(cx)) {
                continue;
            }
            if !self.kept_draft(&list.instance, entry.id) {
                available.end.push(entry.id);
            }
            if tab.is_none() && entry.exit.is_none() {
                available.attach.push(entry.id);
            }
        }
        available
    }

    pub(super) fn request_batch(&mut self, action: Batch, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions
        else {
            return;
        };
        if picker.composing(cx) {
            return;
        }
        let targets = self.available(route, list, picker, cx);
        let (confirm, title) = match action {
            Batch::EndAll if !targets.end.is_empty() => (
                Confirm::EndAll(targets),
                if picker.marked.is_some() {
                    "GladTerm · End selected"
                } else if picker.filtered() {
                    "GladTerm · End filtered"
                } else {
                    "GladTerm · End all"
                },
            ),
            Batch::Attach if !targets.attach.is_empty() => (
                Confirm::Attach(targets.attach),
                "GladTerm · Attach available",
            ),
            _ => return,
        };
        let open = matches!(&confirm, Confirm::Attach(ids) if ids.len() < WARN_TABS);
        if open {
            self.run_sessions(confirm, w, cx);
        } else {
            self.present(Panel::ConfirmSessions(confirm, title), w, cx);
        }
    }

    pub(super) fn confirm_sessions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Panel::ConfirmSessions(action, _)) = self.panel.take() {
            self.run_sessions(action, w, cx);
        }
    }

    fn run_sessions(&mut self, action: Confirm, w: &mut Window, cx: &mut Context<Self>) {
        let Sessions { route, list, .. } = self.sessions.as_ref().unwrap();
        let route = route.clone();
        let instance = list.instance.clone();
        let (attach, ids) = match action {
            Confirm::Attach(ids) => (true, ids),
            Confirm::EndAll(targets) => (false, targets.end),
            Confirm::End(i) => (false, vec![list.entries[i].id]),
        };
        if attach {
            self.present(Panel::Busy, w, cx);
            self.attach_sessions(route, instance, ids, w, cx);
        } else {
            self.end_sessions(route, instance, ids, w, cx);
        }
    }

    fn attach_sessions(
        &mut self,
        route: Route,
        instance: String,
        ids: Vec<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = route.path().to_owned();
        let job = cx.background_spawn(async move {
            let (path, instance) = (path.as_str(), instance.as_str());
            stream::iter(ids)
                .map(|id| async move {
                    (id, wire::Session::attach_running(path, instance, id).await)
                })
                .buffered(8)
                .collect::<Vec<_>>().await
        });
        cx.spawn_in(w, async move |this, cx| {
            let results = job.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                let first = tabs.pages.len();
                let metrics = Metrics::configured(cx, None);
                let mut failed = Vec::new();
                // Push inactive tabs, then activate the first success only once.
                for (id, result) in results {
                    let Ok(session) = result else {
                        failed.push(id);
                        continue;
                    };
                    tabs.next_key += 1;
                    tabs.groups.push(Group::new(tabs.next_key));
                    tabs.push(
                        tabs.next_key,
                        route.clone(),
                        session,
                        Settings {
                            metrics,
                            ..Settings::default()
                        },
                        w,
                        cx,
                    );
                }
                if tabs.pages.len() > first {
                    tabs.current = Some(first);
                }
                if failed.is_empty() || matches!(tabs.panel, Some(Panel::Closing)) {
                    tabs.finish_pending(None, w, cx);
                } else {
                    tabs.refresh_sessions(
                        route,
                        Some(failures(&failed)),
                        tabs.panel.is_none(),
                        w,
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    fn end_sessions(
        &mut self,
        route: Route,
        instance: String,
        ids: Vec<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tools.is_empty()
            && !self.pages.is_empty()
            && self.pages.iter().all(|(_, page)| {
                let page = page.read(cx);
                page.route == route && ids.contains(&page.view.id)
            })
            && self.unsaved_editor(cx)
        {
            return self.ask_save(w, cx, move |tabs, w, cx| {
                tabs.discard_editor(cx);
                tabs.end_sessions(route, instance, ids, w, cx);
            });
        }
        self.present(Panel::Busy, w, cx);
        let commands = ids
            .into_iter()
            .map(|id| {
                let attached = self.session_index(&route, &instance, id, cx).map(|i| {
                    let (key, page) = &self.pages[i];
                    (*key, page.read(cx).view.end())
                });
                (id, attached)
            })
            .collect::<Vec<_>>();
        let path = route.path().to_owned();
        let service = instance.clone();
        let job = cx.background_spawn(async move {
            let (path, instance) = (path.as_str(), instance.as_str());
            stream::iter(commands)
                .map(|(id, attached)| async move {
                    let result = async {
                        if let Some((key, done)) = attached {
                            done?
                                .recv()
                                .await
                                .map_err(|_| "Connection lost. Check the session list.")??;
                            Ok::<_, String>(Some(key))
                        } else {
                            wire::Session::end_detached(path, instance, id, wire::End::Explicit)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(None)
                        }
                    }
                    .await;
                    (id, result)
                })
                .buffered(8)
                .collect::<Vec<_>>()
                .await
        });
        cx.spawn_in(w, async move |this, cx| {
            let results = job.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                let mut keys = HashSet::new();
                let mut failed = Vec::new();
                let mut error = None;
                for (id, result) in results {
                    match result {
                        Ok(key) => {
                            keys.extend(key);
                            tabs.forget_draft(&service, id);
                        }
                        Err(reason) => {
                            failed.push(id);
                            error = Some(msg("Cannot change session {}. Refresh Sessions and check who has control. {}", &[&id, &tr(&reason)]));
                        }
                    }
                }
                if !keys.is_empty() {
                    tabs.remove_pages(&keys, w, cx);
                }
                if matches!(tabs.panel, Some(Panel::Closing)) {
                    return tabs.finish_pending(None, w, cx);
                }
                if failed.len() > 1 {
                    error = Some(failures(&failed));
                }
                tabs.refresh_sessions(route, error, tabs.panel.is_none(), w, cx);
            });
        }).detach();
    }
}

fn failures(ids: &[u64]) -> String {
    let list = ids
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    msg(
        "Could not change sessions {}. Press F5 and check who has control.",
        &[&list],
    )
}
