//! Scroll select has no source of pictures on macOS and Windows yet. Menus leave the
//! command out, so no value of these types ever exists.
use anyhow::{Result, bail};
use image::RgbImage;
use std::convert::Infallible;

pub struct Cast {
    pub window: bool,
    never: Infallible,
}

impl Cast {
    pub async fn open() -> Result<Option<Self>> {
        Ok(None)
    }

    pub fn close(&self) {
        match self.never {}
    }

    pub async fn closed(&self) -> Result<()> {
        match self.never {}
    }

    pub fn frames(&self, _: &Helper) -> Result<Frames> {
        match self.never {}
    }
}

pub fn check_tools() -> Result<()> {
    bail!(super::unsupported(gladterm_control::Action::ScreenshotScroll).unwrap_or_default())
}

#[derive(Default)]
pub struct Helper {}

impl Helper {
    pub fn stop(&self) {}

    pub fn started(&self) -> bool {
        false
    }

    pub fn stopped(&self) -> bool {
        false
    }
}

pub struct Frames(Infallible);

impl Frames {
    pub fn next(&mut self) -> Result<Option<RgbImage>> {
        match self.0 {}
    }
}
