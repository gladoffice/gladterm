//! Search the conversation shown in Chat instead of a folder.
use super::{Location, Search, SearchWindow, Section};
use crate::{Client, history::Transcript, tabs::Tabs, views::Follow};
use gpui::{App, Context, Entity, EntityId, Task, WeakEntity};

pub(super) struct Current {
    page: WeakEntity<Client>,
    pub label: String,
    pub transcript: Option<Transcript>,
    /// Why there is no transcript yet, or why it was not read again.
    pub notice: &'static str,
    reading: Option<Task<()>>,
}

impl Current {
    fn waiting(&self) -> &'static str {
        if self.transcript.is_some() {
            ""
        } else {
            "Loading…"
        }
    }
}

impl Tabs {
    /// The active tab, if it shows a conversation in Chat.
    pub(in crate::tabs) fn active_chat(&self, cx: &App) -> Option<&Entity<Client>> {
        let (_, page) = self.active_page()?;
        page.read(cx).in_chat().then_some(page)
    }
}

impl Search {
    /// Everything in the results belongs to this Chat.
    pub(in crate::tabs) fn follows(&self, page: EntityId) -> bool {
        self.current
            .as_ref()
            .is_some_and(|current| current.page.entity_id() == page)
    }

    /// Read the conversation again. A closed or changed tab keeps what was read.
    pub(super) fn read_current(&mut self, cx: &mut Context<SearchWindow>) {
        if let Some(current) = &mut self.current
            && let Some(page) = current.page.upgrade()
        {
            current.notice = current.waiting();
            match page.update(cx, |page, cx| page.transcript(cx)) {
                Ok(transcript) => {
                    current.reading = Some(cx.spawn(async move |this, cx| {
                        let result = transcript.await;
                        let _ = this.update(cx, |search, cx| {
                            let Section::Project(p) = &mut search.section else {
                                return;
                            };
                            if let Some(current) = &mut p.current {
                                match result {
                                    Ok(transcript) => {
                                        current.transcript = Some(transcript);
                                        current.notice = "";
                                    }
                                    Err(error) => current.notice = error,
                                }
                                p.refresh(true, cx);
                            }
                        });
                    }));
                }
                Err(error) => current.notice = error,
            }
        }
        self.refresh(true, cx);
    }
}

impl SearchWindow {
    pub(in crate::tabs) fn active_chat(&self, cx: &App) -> Option<(Entity<Client>, String)> {
        let page = self.main.read(cx).ok()?.active_chat(cx)?;
        let client = page.read(cx);
        let title = &client.chat.as_ref()?.harness.title;
        let mut label = crate::tabs::session_name(client.view.id, Some(title), None);
        if let Some(host) = client.route.host() {
            label.push_str(&format!(" · {}", host.target));
        }
        Some((page.clone(), label))
    }

    /// Search the conversation in the active tab of the main window. The same
    /// tab can show another one by now, so this always reads it again.
    pub(in crate::tabs) fn search_current(&mut self, cx: &mut Context<Self>) {
        let Some((page, label)) = self.active_chat(cx) else {
            return;
        };
        let Section::Project(p) = &mut self.section else {
            return;
        };
        if p.follows(page.entity_id()) {
            return p.read_current(cx);
        }
        let location = std::mem::take(&mut p.location);
        // Going back to the folder follows the same terminal again.
        p.location = Location::waiting(location.waiting.or(match location.source {
            follow @ (Follow::Active | Follow::Session { .. }) => Some(follow),
            _ => None,
        }));
        p.flags.all = false;
        p.current = Some(Current {
            page: page.downgrade(),
            label,
            transcript: None,
            notice: "",
            reading: None,
        });
        p.read_current(cx);
    }
}
