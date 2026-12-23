//! Previews of files for the icon view. This stub shows none.
use super::loader::State;
use gpui::{Context, RenderImage};
use std::{path::Path, time::SystemTime};

pub(super) type Thumb = State<RenderImage>;

pub(super) struct Thumbnails;

impl Thumbnails {
    pub(super) fn get<V: 'static>(
        _path: &Path,
        _modified: SystemTime,
        _size_px: u32,
        _cx: &mut Context<V>,
    ) -> Thumb {
        State::None
    }

    pub(super) fn close<V: 'static>(_cx: &mut Context<V>) {}
}
