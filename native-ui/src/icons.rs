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

static OPENCODE: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../assets/harness/opencode.svg").to_vec(),
    ))
});

pub fn agent_mark(name: &str, size: f32) -> Option<Div> {
    match name {
        "opencode" => Some(
            div()
                .flex_none()
                .size(px(size))
                .rounded(px(3.))
                .bg(rgb(0x171717))
                .child(
                    img(OPENCODE.clone())
                        .object_fit(gpui::ObjectFit::Contain)
                        .size_full(),
                ),
        ),
        _ => Harness::lookup(name).map(|h| h.mark(size)),
    }
}

pub fn action_mark(action: Action, size: f32) -> Option<Div> {
    if action == Action::OpenCode {
        agent_mark("opencode", size)
    } else {
        Harness::from_action(action).map(|h| h.mark(size))
    }
}

pub fn search() -> gpui::Svg {
    gpui::svg()
        .data(include_bytes!("../../assets/search.svg"))
        .size(px(20.))
}

pub fn plus() -> gpui::Svg {
    gpui::svg()
        .data(include_bytes!("../../assets/plus.svg"))
        .size(px(20.))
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
        let mark = match &self.detector {
            Detector::Native(h) => Some(h.mark(size)),
            Detector::Acp(name) => agent_mark(name, size),
            _ => None,
        };
        mark.unwrap_or_else(|| {
            div()
                .flex_none()
                .text_color(rgb(crate::SKY))
                .text_size(px(size))
                .line_height(px(size + 4.))
                .child("◇")
        })
    }
}
