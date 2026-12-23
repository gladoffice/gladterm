//! Facts from the contents of files, for the optional columns of a file list.
//! This stub knows none.
use super::loader::State;
use gpui::{App, Context, Task};
use jiff::civil::DateTime;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Group {
    Picture,
    Media,
    Document,
    Text,
    Attributes,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Facts {
    pub(super) width: Option<u32>,
    pub(super) height: Option<u32>,
    pub(super) photographed: Option<DateTime>,
    pub(super) duration: Option<Duration>,
    pub(super) bitrate: Option<u64>,
    pub(super) frame_rate: Option<f64>,
    pub(super) aspect_ratio: Option<(u32, u32)>,
    pub(super) title: Option<String>,
    pub(super) artist: Option<String>,
    pub(super) album: Option<String>,
    pub(super) genre: Option<String>,
    pub(super) track: Option<u32>,
    pub(super) year: Option<u16>,
    pub(super) author: Option<String>,
    pub(super) pages: Option<u32>,
    pub(super) lines: Option<usize>,
    pub(super) words: Option<usize>,
    pub(super) tags: Vec<String>,
    pub(super) downloaded_from: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Orientation {
    Landscape,
    Portrait,
    Square,
}

impl Facts {
    pub(super) fn get<V: 'static>(
        _path: &Path,
        _modified: SystemTime,
        _group: Group,
        _cx: &mut Context<V>,
    ) -> State<Self> {
        State::None
    }

    pub(super) fn all(
        files: Vec<(PathBuf, SystemTime)>,
        _group: Group,
        _cx: &mut App,
    ) -> Task<Vec<Option<Arc<Self>>>> {
        Task::ready(files.iter().map(|_| None).collect())
    }

    pub(super) fn close<V: 'static>(_cx: &mut Context<V>) {}

    pub(super) fn orientation(&self) -> Option<Orientation> {
        Some(match self.width?.cmp(&self.height?) {
            std::cmp::Ordering::Greater => Orientation::Landscape,
            std::cmp::Ordering::Less => Orientation::Portrait,
            std::cmp::Ordering::Equal => Orientation::Square,
        })
    }
}
