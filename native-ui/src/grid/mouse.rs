//! Mouse coordinates are zero-based in the grid, one-based on the wire. Mode 1016
//! counts pixels instead of cells.
use super::{Cell, Frame, Metrics};
use crate::scrollbar::notches;
use gpui::{Modifiers, MouseButton, ScrollDelta};

pub(super) fn button(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        _ => None,
    }
}

impl Frame {
    pub(super) fn mouse(&self, (row, col): Cell, mods: Modifiers, button: u8, up: bool) -> Vec<u8> {
        let flags = 8 * mods.alt as u8 + 16 * mods.control as u8;
        if self.mode("sgr_mouse") || self.mode("sgr_pixels") {
            let end = if up { 'm' } else { 'M' };
            return format!("\x1b[<{};{};{}{end}", flags + button, col + 1, row + 1).into_bytes();
        }
        let code = 32 + flags + if up { 3 } else { button };
        if self.mode("utf8_mouse") && col < 2015 && row < 2015 {
            let mut out = String::from("\x1b[M");
            out.push(char::from(code));
            for coordinate in [col, row] {
                // Mode 1005 uses only the one- and two-byte UTF-8 ranges.
                out.push(char::from_u32(33 + coordinate as u32).unwrap());
            }
            out.into_bytes()
        } else if row < 223 && col < 223 {
            vec![27, b'[', b'M', code, 33 + col as u8, 33 + row as u8]
        } else {
            Vec::new()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Target {
    #[default]
    History,
    Mouse,
    Arrows,
}

#[derive(Clone, Default)]
pub(super) struct Wheel {
    target: Target,
    x: f32,
    y: f32,
}

impl Wheel {
    pub(super) fn steps(
        &mut self,
        target: Target,
        delta: ScrollDelta,
        shift: bool,
        metrics: Metrics,
        lines: f32,
    ) -> (i32, i32) {
        if self.target != target {
            // A partial touchpad gesture in scrollback must never complete
            // as a mouse or arrow key event in the foreground TUI.
            *self = Self {
                target,
                ..Default::default()
            };
        }
        let (x, y) = match delta {
            ScrollDelta::Pixels(p) => {
                let x = f32::from(p.x);
                let y = f32::from(p.y);
                // GPUI maps Shift+wheel to the horizontal axis.
                (
                    x / metrics.cw,
                    if shift && y == 0. { x } else { y } / metrics.ch,
                )
            }
            ScrollDelta::Lines(p) => {
                let y = if shift && p.y == 0. { p.x } else { p.y };
                // A program that asked for the mouse gets one event for a notch.
                // One that did not, such as `less`, gets an arrow key for every
                // line.
                let multiplier = if target == Target::Mouse { 1. } else { lines };
                let notches = |lines| notches(lines, cfg!(target_os = "macos"));
                (notches(p.x), notches(y) * multiplier)
            }
        };
        if target == Target::Mouse {
            self.x += x;
        }
        self.y += y;
        let steps = (self.x.trunc() as i32, self.y.trunc() as i32);
        self.x -= steps.0 as f32;
        self.y -= steps.1 as f32;
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn extended_coordinates_cover_wide_terminals_and_preserve_release_codes() {
        let mut f = super::super::tests::frame();
        let m = Modifiers::default();
        assert_eq!(f.mouse((0, 222), m, 0, false), b"\x1b[M \xff!");
        assert!(f.mouse((0, 223), m, 0, false).is_empty());
        f.modes.push("utf8_mouse".into());
        assert_eq!(f.mouse((0, 95), m, 0, false), b"\x1b[M \xc2\x80!");
        assert_eq!(f.mouse((0, 399), m, 2, true), b"\x1b[M#\xc6\xb0!");
        f.modes.push("sgr_mouse".into());
        assert_eq!(
            f.mouse((0, 399), Modifiers::control(), 2, true),
            b"\x1b[<18;400;1m"
        );
    }

    #[test]
    fn pixels_do_not_depend_on_the_size_of_the_drawn_cells() {
        use super::super::{X, Y};
        let mut f = super::super::tests::frame();
        f.modes = vec!["sgr_pixels".into()];
        let (cols, rows) = (f.cols, f.rows);
        for metrics in [Metrics::new(9.), Metrics::new(16.), Metrics::new(31.)] {
            let at = |col: f32, row: f32| {
                let position = point(px(X + metrics.cw * col), px(Y + metrics.ch * row));
                metrics.reported(&f, position)
            };
            assert_eq!(at(0., 0.), (0, 0));
            assert_eq!(at(1.5, 0.5), (9, 13));
            // Outside of the grid counts as its last pixel.
            assert_eq!(at(-3., -3.), (0, 0));
            assert_eq!(at(900., 900.), (rows * 19 - 1, cols * 9 - 1));
            let m = Modifiers::default();
            assert_eq!(f.mouse(at(1.5, 0.5), m, 0, false), b"\x1b[<0;14;10M");
            assert_eq!(f.mouse(at(1.5, 0.5), m, 0, true), b"\x1b[<0;14;10m");
        }
        // Without mode 1016 the same position is a cell.
        f.modes = vec!["sgr_mouse".into()];
        let m = Metrics::new(16.);
        let position = point(px(X + m.cw * 1.5), px(Y + m.ch * 0.5));
        assert_eq!(m.reported(&f, position), (0, 1));
    }

    #[test]
    fn touchpad_axes_accumulate_separately_and_shift_returns_to_local_history() {
        let mut wheel = Wheel::default();
        let metrics = Metrics::new(16.);
        let pixels = |x, y| ScrollDelta::Pixels(point(px(x), px(y)));
        let mut step = |mode, d, shift| wheel.steps(mode, d, shift, metrics, 6.);
        assert_eq!(step(Target::Mouse, pixels(-6., 12.), false), (0, 0));
        assert_eq!(step(Target::Mouse, pixels(-6., -1.), false), (-1, 0));
        assert_eq!(step(Target::Mouse, pixels(0., 10.), false), (0, 1));
        assert_eq!(step(Target::History, pixels(19., 0.), true), (0, 0));
        assert_eq!(step(Target::Arrows, pixels(0., 5.), false), (0, 0));
        assert_eq!(
            step(Target::History, ScrollDelta::Lines(point(-3., 0.)), true),
            (0, -6)
        );
        let notch = || ScrollDelta::Lines(point(0., 3.));
        assert_eq!(step(Target::Arrows, notch(), false), (0, 6));
        assert_eq!(step(Target::Mouse, notch(), false), (0, 1));
        // A slow notch is a whole one only on macOS.
        let mac = i32::from(cfg!(target_os = "macos"));
        let slow = |y| ScrollDelta::Lines(point(0., y));
        assert_eq!(step(Target::Mouse, slow(0.1), false), (0, mac));
        assert_eq!(step(Target::Mouse, slow(-0.1), false), (0, -mac));
        assert_eq!(step(Target::Mouse, slow(0.), false), (0, 0));
        assert_eq!(step(Target::History, slow(0.1), false), (0, 6 * mac));
        assert_eq!(step(Target::Arrows, slow(-0.1), false), (0, -6 * mac));
    }
}
