//! Shared image handles are allocated on first use. PTY text never selects a file.
use crate::agents::Kind;
use crate::chat::{Harness, Profile};
use crate::tabs::launcher::terminal;
use crate::worker::profile::Detector;
use gladterm_control::Action;
use gpui::{Div, div, prelude::*, px, rgb};

#[macro_export]
macro_rules! icon {
    ("circle-fill", $size:expr) => {
        $crate::icon!(own "circle-fill", $size)
    };
    (own $name:literal, $size:expr) => {
        $crate::icons::symbol(
            $name,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../assets/",
                $name,
                ".svg"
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

/// An on/off switch without its label.
pub fn switch(on: bool, ui: crate::theme::UiColors) -> Div {
    let (track, line, knob) = match on {
        true => (ui.accent, ui.accent, ui.on_accent),
        false => (ui.field, ui.muted, ui.muted),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(30.))
        .h(px(18.))
        .p(px(2.))
        .rounded_full()
        .bg(rgb(track))
        .border_1()
        .border_color(rgb(line))
        .when(on, |d| d.justify_end())
        .child(div().size(px(12.)).rounded_full().bg(rgb(knob)))
}

mod brands {
    use super::*;
    use gpui::{Image, ImageFormat, img};
    use std::sync::{Arc, LazyLock};

    pub fn agent_mark(name: &str, size: f32) -> Option<Div> {
        let icon = icon(name)?;
        let tile = match name {
            "claude" | "claude-agent-acp" | "codex" | "codex-acp" | "agy" => None,
            "opencode" => Some((0x171717, 0.)),
            "copilot" => Some((0x18202d, 1.)),
            // Many of these marks are plain black, so they need a tile on dark themes.
            _ => Some((0xf5f7fa, 1.)),
        };
        Some(
            div()
                .flex_none()
                .size(px(size))
                .when_some(tile, |d, (color, padding)| {
                    d.rounded(px(3.)).bg(rgb(color)).p(px(padding))
                })
                .child(
                    img(icon)
                        .object_fit(gpui::ObjectFit::Contain)
                        .size_full()
                        .aspect_square(),
                ),
        )
    }

    pub fn has_mark(name: &str) -> bool {
        icon(name).is_some()
    }

    // Executable names can differ from the registry IDs used for the SVG files.
    fn icon(program: &str) -> Option<Arc<Image>> {
        macro_rules! icon {
            ($id:literal) => {{
                static ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
                    let bytes = include_bytes!(concat!("../../assets/harness/", $id, ".svg"));
                    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
                });
                ICON.clone()
            }};
        }
        Some(match program {
            "claude" | "claude-agent-acp" => icon!("claude-code"),
            "codex" | "codex-acp" => icon!("codex"),
            "opencode" => icon!("opencode"),
            "amp-acp" | "amp" => icon!("acp/amp-acp"),
            "agy" => icon!("acp/antigravity-acp"),
            "auggie" => icon!("acp/auggie"),
            "autohand" => icon!("acp/autohand"),
            "bob" => icon!("acp/bob"),
            "cline" => icon!("acp/cline"),
            "codebuddy" => icon!("acp/codebuddy-code"),
            "cortex" => icon!("acp/cortex-code"),
            "corust-agent-acp" => icon!("acp/corust-agent"),
            "crow-cli" => icon!("acp/crow-cli"),
            "cursor-agent" => icon!("acp/cursor"),
            "dsh" => icon!("acp/deepseek"),
            "deepagents-acp" => icon!("acp/deepagents"),
            "devin" => icon!("acp/devin"),
            "dimcode" => icon!("acp/dimcode"),
            "dirac" => icon!("acp/dirac"),
            "droid" => icon!("acp/factory-droid"),
            "fast-agent-acp" => icon!("acp/fast-agent"),
            "freehand" => icon!("acp/freehand"),
            "gemini" => icon!("acp/gemini"),
            "copilot" => icon!("acp/github-copilot-cli"),
            "duo-linux-x64" => icon!("acp/gitlab-duo"),
            "glm-acp-agent" => icon!("acp/glm-acp-agent"),
            "goose" => icon!("acp/goose"),
            "grok" => icon!("acp/grok-build"),
            "harn" => icon!("acp/harn"),
            "hermes" => icon!("acp/hermes"),
            "junie" => icon!("acp/junie"),
            "kilo" => icon!("acp/kilo"),
            "kimchi" => icon!("acp/kimchi"),
            "kimi" => icon!("acp/kimi-code"),
            "kiro-cli" => icon!("acp/kiro"),
            "letta" => icon!("acp/letta"),
            "maki" => icon!("acp/maki"),
            "code-acp" => icon!("acp/minimax-code"),
            "minion-code" => icon!("acp/minion-code"),
            "vibe-acp" => icon!("acp/mistral-vibe"),
            "muse" => icon!("acp/muse-code"),
            "nova" => icon!("acp/nova"),
            "pi" | "pi-acp" => icon!("acp/pi-acp"),
            "pool-linux-amd64" => icon!("acp/poolside"),
            "qodercli" => icon!("acp/qoder"),
            "qwen" => icon!("acp/qwen-code"),
            "sigit-linux-amd64" => icon!("acp/sigit"),
            "stakpak" => icon!("acp/stakpak"),
            "vtcode" => icon!("acp/vtcode"),
            _ => return None,
        })
    }

    impl Harness {
        pub fn mark(self, size: f32) -> Div {
            agent_mark(self.program(), size).expect("every harness has a logo")
        }
    }
}

use brands::agent_mark as builtin_mark;

/// The logo of an agent by its name or launcher entry, such as `acp:agy`.
pub fn agent_mark(name: &str, size: f32) -> Option<Div> {
    let (kinds, id) = kinds(name);
    if let Some(icon) = kinds.iter().find_map(|kind| kind.icon(id)) {
        return Some(
            div().flex_none().size(px(size)).child(
                gpui::img(icon)
                    .object_fit(gpui::ObjectFit::Contain)
                    .size_full()
                    .aspect_square(),
            ),
        );
    }
    builtin_mark(id, size).or_else(|| {
        let agent = kinds.iter().find_map(|kind| kind.get(id))?;
        // Another entry for a known program looks like that program.
        let family = terminal::family(&agent.program).filter(|_| kinds.contains(&Kind::Tui));
        family
            .and_then(|program| builtin_mark(program, size))
            .or_else(|| Some(crate::icon!("bot", size)))
    })
}

/// Where to look for an agent. A bare name can be either kind.
fn kinds(name: &str) -> (&'static [Kind], &str) {
    match name.split_once(':') {
        Some(("acp", id)) => (&[Kind::Acp], id),
        Some(("tui", id)) => (&Kind::ALL, id),
        _ => (&Kind::ALL, name),
    }
}

/// Whether `agent_mark` has something for this name, without drawing it.
pub fn has_mark(name: &str) -> bool {
    let (kinds, id) = kinds(name);
    brands::has_mark(id) || kinds.iter().any(|kind| kind.known(id))
}

pub fn action_mark(action: Action, size: f32) -> Option<Div> {
    if action == Action::OpenCode {
        agent_mark("acp:opencode", size)
    } else {
        agent_mark(Harness::from_action(action)?.program(), size)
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
        self.detector.mark(size)
    }
}

impl Detector {
    pub fn mark(&self, size: f32) -> Div {
        let mark = match self {
            Self::Native(h) => agent_mark(h.program(), size),
            Self::Acp(name) => agent_mark(&format!("acp:{name}"), size),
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
