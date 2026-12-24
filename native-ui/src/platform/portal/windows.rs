//! Windows keeps pictures of its own tool in the clipboard and offers no tool to
//! pick a color. Menus leave both commands out.
use super::files::Place;
use anyhow::{Result, bail};
use gladterm_control::Action;
use std::path::PathBuf;

fn missing<T>(command: Action) -> Result<T> {
    bail!(super::unsupported(command).unwrap_or_default())
}

pub async fn screenshot(_: &Place) -> Result<Option<PathBuf>> {
    missing(Action::ScreenshotArea)
}

pub async fn pick_color() -> Result<Option<u32>> {
    missing(Action::PickColor)
}
