//! Optional VT metadata. Coordinates are physical cells relative to the viewport.
use serde::{Deserialize, Serialize};

/// The size of a cell in pixels that programs learn from the service. Every
/// window draws cells in its own size and converts pixels to this one, so they
/// mean the same after a change of the font, the scale or the computer.
pub const CELL: (u16, u16) = (9, 19);

// Run style bits 5–7 distinguish extended SGR underlines. All forms also
// set bit 2 so plain renderers continue to display an underline.
pub mod underline {
    pub const SINGLE: u8 = 4;
    pub const DOUBLE: u8 = SINGLE | 1 << 5;
    pub const CURLY: u8 = SINGLE | 2 << 5;
    pub const DOTTED: u8 = SINGLE | 3 << 5;
    pub const DASHED: u8 = SINGLE | 4 << 5;
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terminal {
    pub keyboard: u8,
    pub modify_keys: u8,
    pub directory: Option<String>,
    pub prompts: Vec<i32>,
    pub phase: Option<char>,
    pub command_exit: Option<i32>,
    pub report: Option<Report>,
    pub progress: Option<(u8, u8)>,
    pub message: Option<String>,
    pub links: Vec<Link>,
    pub images: Vec<Placement>,
    /// The visible pictures with several frames.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animations: Vec<Animation>,
    /// Counts copy requests. Only the controlling window can read the text.
    pub copies: u64,
    /// A program in this terminal reported how to resume it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub resumable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub state: crate::overview::State,
    pub progress: Option<u8>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub row: usize,
    pub start: usize,
    pub end: usize,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub key: u64,
    pub x: usize,
    pub y: i32,
    pub cols: usize,
    pub rows: usize,
    pub z: i32,
    pub format: u32,
    pub width: u32,
    pub height: u32,
    /// Set if the picture does not fill its cells or shows only a part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
}

/// SIXEL text in `Placement::format`. The others are the numbers of Kitty.
pub const SIXEL: u32 = 6;

impl Placement {
    /// Where the picture lies, in cells from `x` and `y`, and which of its
    /// pixels are there. Both are left, top, width and height.
    #[allow(dead_code)] // Only the window draws.
    pub fn view(&self) -> View {
        self.view.unwrap_or(View {
            area: [0., 0., self.cols as f32, self.rows as f32],
            part: [0., 0., self.width as f32, self.height as f32],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub area: [f32; 4],
    pub part: [f32; 4],
}

/// One change to the frames of a picture. It travels like a picture of its own,
/// as this in JSON, a line break and the Base64 data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Step {
    /// Put pixels on `frame`. The number after the last frame adds one, which
    /// starts as a copy of `base` or in one RGBA color.
    Draw {
        frame: usize,
        base: Option<usize>,
        color: u32,
        at: (u32, u32),
        format: u32,
        size: (u32, u32),
        replace: bool,
    },
    /// Put a part of one frame on another.
    Copy {
        from: usize,
        to: usize,
        source: (u32, u32),
        at: (u32, u32),
        size: (u32, u32),
        replace: bool,
    },
    Remove {
        frame: usize,
    },
}

impl Step {
    /// How many pixels this paints in a picture of `side` pixels per frame.
    pub fn work(&self, side: usize, frames: usize) -> usize {
        let area = |(w, h): (u32, u32)| w as usize * h as usize;
        match self {
            Self::Draw { frame, size, .. } if *frame >= frames => side + area(*size),
            Self::Draw { size, .. } | Self::Copy { size, .. } => area(*size),
            Self::Remove { .. } => 0,
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Play {
    #[default]
    Stopped,
    /// Wait for more at the last frame.
    Loading,
    Looping,
}

/// When which frame of a picture is shown. Nothing has to run for this: the
/// time that passed tells the frame.
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animation {
    pub key: u64,
    /// Keys of all steps in the order in which they apply.
    pub steps: Vec<u64>,
    /// Milliseconds of each frame. One without any is skipped.
    pub gaps: Vec<u32>,
    pub play: Play,
    pub frame: usize,
    /// How often it still plays, or forever.
    pub loops: Option<u32>,
    /// Milliseconds since `frame` was shown.
    pub elapsed: u64,
    /// Changes whenever the fields above do, apart from `elapsed`.
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub frame: usize,
    /// Milliseconds since it was shown and until the next one.
    pub elapsed: u64,
    pub next: Option<u64>,
    pub loops: Option<u32>,
}

impl Animation {
    pub fn at(&self, mut elapsed: u64) -> Moment {
        let gaps = &self.gaps;
        let mut frame = self.frame.min(gaps.len().saturating_sub(1));
        let mut loops = self.loops;
        let total: u64 = gaps.iter().map(|gap| u64::from(*gap)).sum();
        let after = |from: usize| (from..gaps.len()).find(|i| gaps[*i] > 0);
        let Some(first) = after(0).filter(|_| self.play != Play::Stopped && gaps.len() > 1) else {
            return Moment {
                frame,
                elapsed,
                next: None,
                loops,
            };
        };
        loop {
            let gap = u64::from(gaps[frame]);
            if elapsed < gap {
                return Moment {
                    frame,
                    elapsed,
                    next: Some(gap - elapsed),
                    loops,
                };
            }
            if let Some(next) = after(frame + 1) {
                elapsed -= gap;
                frame = next;
                continue;
            }
            if self.play == Play::Loading || loops.is_some_and(|n| n < 2) {
                return Moment {
                    frame,
                    elapsed: gap,
                    next: None,
                    loops: if self.play == Play::Loading {
                        loops
                    } else {
                        Some(0)
                    },
                };
            }
            elapsed -= gap;
            frame = first;
            // Skip whole rounds instead of walking through each.
            let rounds = elapsed / total;
            let rounds = loops.map_or(rounds, |n| rounds.min(u64::from(n) - 2));
            elapsed -= rounds * total;
            loops = loops.map(|n| n - 1 - rounds as u32);
        }
    }
}
