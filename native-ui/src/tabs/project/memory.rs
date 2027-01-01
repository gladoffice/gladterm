//! The inputs and filters that the next search starts with.
use super::{Filters, Flags, Location, Scope, Search};
use crate::{
    tabs::{
        Tabs,
        search_window::memory::{lenient, text},
    },
    views::Follow,
};
use gpui::App;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::tabs) struct Saved {
    pub query: String,
    pub glob: String,
    /// Only the text. The next search never starts in the replace mode.
    pub replacement: String,
    pub names: bool,
    #[serde(flatten)]
    pub(super) flags: Flags,
    /// Which messages of conversations to show.
    #[serde(deserialize_with = "lenient")]
    pub(in crate::tabs) filters: Filters,
    /// The conversation in Chat, if the active tab shows one.
    pub current: bool,
    /// Nothing until the first search takes it from Files.
    #[serde(deserialize_with = "lenient")]
    pub(super) place: Option<Place>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Place {
    Folder(String),
    Active,
    Session { instance: String, id: u64 },
}

impl Saved {
    /// Nothing that would hide parts of a conversation.
    pub(in crate::tabs) fn unfiltered(&self) -> Self {
        Self {
            place: self.place.clone(),
            ..Self::default()
        }
    }

    /// The folder to start with, and the terminal to follow from there.
    pub(super) fn start(&self, tabs: &Tabs, cx: &App) -> (String, Option<Follow>) {
        let (follow, root) = match &self.place {
            Some(Place::Folder(path)) => return (path.clone(), None),
            Some(Place::Active) => (Follow::Active, tabs.project_root(cx)),
            Some(Place::Session { instance, id }) => {
                let (instance, id) = (instance.clone().into(), *id);
                (Follow::Session { instance, id }, tabs.project_root(cx))
            }
            None => tabs.files_scope(cx),
        };
        let follow = matches!(follow, Follow::Active | Follow::Session { .. }).then_some(follow);
        (root.display().to_string(), follow)
    }
}

impl Search {
    /// Without a Chat the folder counts, but the choice stays remembered.
    pub(in crate::tabs) fn miss_current(&mut self) {
        self.absent = true;
    }

    pub(in crate::tabs) fn keep(&self, saved: &mut Saved, cx: &App) {
        saved.query = text(&self.input, cx);
        saved.glob = text(&self.glob, cx);
        saved.replacement = text(&self.replacement, cx);
        saved.names = self.scope == Scope::Names;
        saved.flags = self.flags;
        saved.filters = self.filters.clone();
        saved.filters.session = text(&self.bar.session, cx);
        saved.current = self.current.is_some() || self.absent;
        if let Some(place) = self.place(cx) {
            saved.place = Some(place);
        }
    }

    /// Nothing while another scope hides the folder, or if a terminal is gone.
    fn place(&self, cx: &App) -> Option<Place> {
        if !self.in_folder() {
            return None;
        }
        let Location {
            waiting,
            error,
            source,
            ..
        } = &self.location;
        match waiting.as_ref().unwrap_or(source) {
            Follow::Fixed if error.is_none() => Some(text(&self.folder, cx))
                .map(|text| self.location.typed(&text).display().to_string())
                .filter(|path| !path.is_empty())
                .map(Place::Folder),
            Follow::Active => Some(Place::Active),
            Follow::Session { instance, id } => Some(Place::Session {
                instance: instance.to_string(),
                id: *id,
            }),
            _ => None,
        }
    }
}
