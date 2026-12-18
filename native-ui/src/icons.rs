//! Shared image handles are allocated on first use. PTY text never selects a file.
use crate::chat::{Harness, Profile};
use crate::worker::profile::Detector;
use gladterm_control::Action;
use gpui::{Div, div, prelude::*, px, rgb};

#[macro_export]
macro_rules! icon {
    ("circle-fill", $size:expr) => {
        $crate::icons::symbol(
            "circle-fill",
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../assets/circle-fill.svg"
            )),
            $size,
        )
    };
    ($name:literal, $size:expr) => {
        $crate::icons::symbol(
            $name,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../assets/lucide/",
                $name,
                ".svg"
            )),
            $size,
        )
    };
}

// GPUI's Svg skips painting when its own color is unset. Read the actual
// foreground at paint time so hover, selection and theme colors propagate.
pub fn symbol(name: &'static str, data: &'static [u8], size: f32) -> Div {
    div().size(px(size)).flex_none().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                if let Err(e) = window.paint_svg(
                    bounds,
                    name.into(),
                    Some(data),
                    Default::default(),
                    window.text_style().color,
                    cx,
                ) {
                    eprintln!("Cannot draw icon {name}: {e}");
                }
            },
        )
        .size_full(),
    )
}

pub fn checkbox(checked: bool, ui: crate::theme::UiColors) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(rgb(ui.muted))
        .when(checked, |d| {
            d.bg(rgb(ui.accent))
                .border_color(rgb(ui.accent))
                .child(crate::icon!("check", 14.).text_color(rgb(ui.on_accent)))
        })
}

#[cfg(not(feature = "distribution"))]
mod brands {
    use super::*;
    use gpui::{Image, ImageFormat, img};
    use std::sync::{Arc, LazyLock};

    static CLAUDE: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            include_bytes!("../../assets/harness/claude-code.svg").to_vec(),
        ))
    });
    static CODEX: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            include_bytes!("../../assets/harness/codex.svg").to_vec(),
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
            "claude-agent-acp" => Some(Harness::Claude.mark(size)),
            "codex-acp" => Some(Harness::Codex.mark(size)),
            _ => Harness::lookup(name).map(|h| h.mark(size)).or_else(|| {
                let icon = acp_icon(name)?;
                Some(
                    div()
                        .flex_none()
                        .size(px(size))
                        .rounded(px(3.))
                        .bg(rgb(if name == "copilot" {
                            0x18202d
                        } else {
                            0xf5f7fa
                        }))
                        .p(px(1.))
                        .child(img(icon).object_fit(gpui::ObjectFit::Contain).size_full()),
                )
            }),
        }
    }

    // Executable names can differ from the registry IDs used for the SVG files.
    fn acp_icon(program: &str) -> Option<Arc<Image>> {
        macro_rules! icon {
            ($id:literal) => {{
                static ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
                    let bytes = include_bytes!(concat!("../../assets/harness/acp/", $id, ".svg"));
                    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
                });
                ICON.clone()
            }};
        }
        Some(match program {
            "amp-acp" => icon!("amp-acp"),
            "agy" => icon!("antigravity-acp"),
            "auggie" => icon!("auggie"),
            "autohand" => icon!("autohand"),
            "bob" => icon!("bob"),
            "cline" => icon!("cline"),
            "codebuddy" => icon!("codebuddy-code"),
            "cortex" => icon!("cortex-code"),
            "corust-agent-acp" => icon!("corust-agent"),
            "crow-cli" => icon!("crow-cli"),
            "cursor-agent" => icon!("cursor"),
            "dsh" => icon!("deepseek"),
            "deepagents-acp" => icon!("deepagents"),
            "devin" => icon!("devin"),
            "dimcode" => icon!("dimcode"),
            "dirac" => icon!("dirac"),
            "droid" => icon!("factory-droid"),
            "fast-agent-acp" => icon!("fast-agent"),
            "freehand" => icon!("freehand"),
            "gemini" => icon!("gemini"),
            "copilot" => icon!("github-copilot-cli"),
            "duo-linux-x64" => icon!("gitlab-duo"),
            "glm-acp-agent" => icon!("glm-acp-agent"),
            "goose" => icon!("goose"),
            "grok" => icon!("grok-build"),
            "harn" => icon!("harn"),
            "junie" => icon!("junie"),
            "kilo" => icon!("kilo"),
            "kimchi" => icon!("kimchi"),
            "kimi" => icon!("kimi-code"),
            "kiro-cli" => icon!("kiro"),
            "code-acp" => icon!("minimax-code"),
            "minion-code" => icon!("minion-code"),
            "vibe-acp" => icon!("mistral-vibe"),
            "muse" => icon!("muse-code"),
            "nova" => icon!("nova"),
            "pi-acp" => icon!("pi-acp"),
            "pool-linux-amd64" => icon!("poolside"),
            "qodercli" => icon!("qoder"),
            "qwen" => icon!("qwen-code"),
            "sigit-linux-amd64" => icon!("sigit"),
            "stakpak" => icon!("stakpak"),
            "vtcode" => icon!("vtcode"),
            _ => return None,
        })
    }

    impl Harness {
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
}

#[cfg(not(feature = "distribution"))]
use brands::agent_mark as builtin_mark;

pub fn agent_mark(name: &str, size: f32) -> Option<Div> {
    if let Some(custom) = crate::agents::get(name) {
        if let Some(icon) = custom.icon {
            return Some(
                div().flex_none().size(px(size)).child(
                    gpui::img(icon)
                        .object_fit(gpui::ObjectFit::Contain)
                        .size_full(),
                ),
            );
        }
        return builtin_mark(name, size).or_else(|| Some(crate::icon!("bot", size)));
    }
    builtin_mark(name, size)
}

#[cfg(feature = "distribution")]
fn builtin_mark(name: &str, size: f32) -> Option<Div> {
    let mark = match name {
        "claude" | "claude-agent-acp" => crate::icon!("sparkles", size),
        "codex" | "codex-acp" => crate::icon!("code-xml", size),
        "opencode" => crate::icon!("terminal", size),
        _ => crate::icon!("bot", size),
    };
    Some(div().flex_none().size(px(size)).child(mark))
}

#[cfg(feature = "distribution")]
impl Harness {
    pub fn mark(self, size: f32) -> Div {
        agent_mark(self.program(), size).unwrap()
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
                .child(crate::icon!("bot", size))
        })
    }
}
