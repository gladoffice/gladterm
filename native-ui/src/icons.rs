//! Shared image handles are allocated on first use. PTY text never selects a file.
use crate::chat::{Harness, Profile};
use crate::worker::profile::Detector;
use gladterm_control::Action;
use gpui::{Div, Image, ImageFormat, div, img, prelude::*, px, rgb};
use std::sync::{Arc, LazyLock};

static CLAUDE: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../assets/harness/claude-code.svg").to_vec(),
    ))
});
static CODEX: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/harness/codex.png").to_vec(),
    ))
});
static SEARCH: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../assets/search.svg").to_vec(),
    ))
});

pub fn search() -> gpui::Img {
    img(SEARCH.clone()).size(px(17.))
}

impl Harness {
    pub fn from_action(action: Action) -> Option<Self> {
        match action {
            Action::Claude => Some(Self::Claude),
            Action::Codex => Some(Self::Codex),
            _ => None,
        }
    }

    pub fn mark(self, size: f32) -> Div {
        let handle = match self {
            Self::Claude => CLAUDE.clone(),
            Self::Codex => CODEX.clone(),
        };
        div()
            .flex_none()
            .size(px(size))
            .child(img(handle).object_fit(gpui::ObjectFit::Contain).size_full())
    }
}

impl Profile {
    pub fn mark(&self, size: f32) -> Div {
        match self.detector {
            Detector::Native(h) => h.mark(size),
            _ => div()
                .flex_none()
                .text_color(rgb(crate::SKY))
                .text_size(px(size))
                .line_height(px(size + 4.))
                .child("◇"),
        }
    }
}
