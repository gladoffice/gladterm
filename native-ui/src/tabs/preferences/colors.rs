//! The picker edits the same value as Hex. Keep hue while dragging through gray.
use super::{Color, Control, Editor, SettingsWindow, button, label, row, shortcut, tip, tr};
use gpui::{
    Anchor, Context, Div, HitboxBehavior, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Window, anchored, canvas, deferred, div, hsla, linear_color_stop,
    linear_gradient, prelude::*, px, rgb, rgba,
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Track {
    Hue,
    Shade,
}

#[derive(Clone, Copy)]
pub(crate) struct Spectrum {
    original: Color,
    hue: f32,
    saturation: f32,
    value: f32,
    drag: Option<Track>,
}

impl Spectrum {
    pub(crate) fn new(original: Color) -> Self {
        let c = gpui::Hsla::from(rgb(original.0));
        let value = c.l + c.s * c.l.min(1. - c.l);
        Self {
            original,
            hue: c.h,
            saturation: if value == 0. {
                0.
            } else {
                2. * (1. - c.l / value)
            },
            value,
            drag: None,
        }
    }

    pub(crate) fn color(self) -> Color {
        let rgb = hsla(self.hue % 1., 1., 0.5, 1.).to_rgb();
        let byte = |channel: f32| {
            (255. * self.value * (1. - self.saturation * (1. - channel))).round() as u32
        };
        Color(byte(rgb.r) << 16 | byte(rgb.g) << 8 | byte(rgb.b))
    }

    /// The arrows change the shade, and with Alt the hue. Shift makes the steps
    /// small. Returns whether the key was one of them.
    pub(crate) fn step(&mut self, key: &str, mods: Modifiers) -> bool {
        let step = if mods.shift { 0.01 } else { 0.05 };
        let step = match key {
            "left" | "down" => -step,
            "right" | "up" => step,
            _ => return false,
        };
        if mods.alt {
            self.hue = (self.hue + step).rem_euclid(1.);
        } else if matches!(key, "left" | "right") {
            self.saturation = (self.saturation + step).clamp(0., 1.);
        } else {
            self.value = (self.value + step).clamp(0., 1.);
        }
        true
    }

    /// Stop following the pointer.
    pub(crate) fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// A strip or square to pick from. `change` stores and applies the result.
    pub(crate) fn track<T: 'static>(
        self,
        track: Track,
        cx: &Context<T>,
        change: fn(&mut T, Self, &mut Window, &mut Context<T>),
    ) -> Div {
        let (x, y) = match track {
            Track::Shade => (self.saturation, 1. - self.value),
            Track::Hue => (self.hue, 0.5),
        };
        let gradient = |angle, a: gpui::Hsla, b: gpui::Hsla| {
            linear_gradient(angle, linear_color_stop(a, 0.), linear_color_stop(b, 1.))
        };
        let hue = |h: f32| hsla(h % 1., 1., 0.5, 1.);
        let surface = match track {
            Track::Shade => div()
                .h(px(144.))
                .bg(gradient(90., gpui::white(), hue(self.hue)))
                .child(
                    div()
                        .size_full()
                        .bg(gradient(180., rgba(0).into(), gpui::black())),
                ),
            Track::Hue => div().flex().h(px(18.)).children((0..6).map(|i| {
                div().flex_1().h_full().bg(gradient(
                    90.,
                    hue(i as f32 / 6.),
                    hue((i + 1) as f32 / 6.),
                ))
            })),
        };
        let indicator = div()
            .absolute()
            .left(gpui::relative(x))
            .top(gpui::relative(y))
            .ml(px(-7.))
            .mt(px(-7.))
            .size(px(14.))
            .rounded_full()
            .border_2()
            .border_color(gpui::white())
            .shadow_md()
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .border_1()
                    .border_color(gpui::black()),
            );
        let update = cx.listener(move |view, &(x, y): &(f32, f32), w, cx| {
            let mut s = self;
            s.drag = Some(track);
            match track {
                Track::Hue => s.hue = x,
                Track::Shade => {
                    s.saturation = x;
                    s.value = 1. - y;
                }
            }
            change(view, s, w, cx);
        });
        // Use the painted hitbox even when the popover snaps against a window edge.
        let overlay = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, w, _| {
                let position = move |point: Point<Pixels>| {
                    (
                        ((point.x - bounds.left()) / bounds.size.width).clamp(0., 1.),
                        ((point.y - bounds.top()) / bounds.size.height).clamp(0., 1.),
                    )
                };
                let id = hitbox.id;
                if self.drag == Some(track) {
                    w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                        if phase.capture() && e.pressed_button == Some(MouseButton::Left) {
                            update(&position(e.position), w, cx);
                        }
                    });
                } else {
                    w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                        if phase.bubble() && e.button == MouseButton::Left && id.is_hovered(w) {
                            w.prevent_default();
                            update(&position(e.position), w, cx);
                            cx.stop_propagation();
                        }
                    });
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        surface
            .relative()
            .w_full()
            .cursor_crosshair()
            .child(indicator)
            .child(overlay)
    }
}

impl SettingsWindow {
    pub(super) fn open_spectrum(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.edit_preferences(w, cx, |p, _, _| {
            p.menu = None;
            p.cursor = Some(Control::Spectrum);
            // An open one still knows the color from before.
            if p.spectrum.is_none() {
                p.spectrum = Some(Spectrum::new(*p.color()));
            }
        });
    }

    fn change_spectrum(&mut self, spectrum: Spectrum, w: &mut Window, cx: &mut Context<Self>) {
        self.edit_preferences(w, cx, |p, _, cx| {
            if p.spectrum.is_some() {
                p.spectrum = Some(spectrum);
                p.paint(cx);
            }
        });
    }
}

impl Editor {
    fn paint(&mut self, cx: &mut Context<SettingsWindow>) {
        let value = self.spectrum.unwrap().color();
        *self.color() = value;
        self.hex.update(cx, |f, cx| f.set_text(value.into(), cx));
    }

    pub(super) fn spectrum_key(
        &mut self,
        key: &str,
        mods: Modifiers,
        cx: &mut Context<SettingsWindow>,
    ) -> bool {
        let Some(s) = &mut self.spectrum else {
            return false;
        };
        match key {
            "escape" => {
                let original = s.original;
                self.spectrum = None;
                self.hex.update(cx, |f, cx| f.set_text(original.into(), cx));
            }
            "enter" | "space" | "tab" => self.spectrum = None,
            _ if s.step(key, mods) => self.paint(cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn color_field(&self, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let value = self.hex.read(cx).text().trim().to_owned();
        let swatch = Color::try_from(value).unwrap_or(Color(ui.control));
        let em = crate::theme::ui_text(cx);
        let sample_width = (em * 3.).max(px(54.));
        let trigger = crate::button::button("color-picker", tr("Pick a color"))
            .aria_expanded(self.spectrum.is_some())
            .h(super::Draft::field_height(cx))
            .w(sample_width - px(8.))
            .flex_none()
            .rounded_md()
            .border_1()
            .border_color(rgb(ui.border))
            .bg(rgb(swatch.0))
            .hover(|e| e.border_2().border_color(rgb(ui.text)))
            .tooltip(tip(format!(
                "{}  ·  {}",
                tr("Pick a color"),
                shortcut("Alt+3")
            )));
        let field = div()
            .relative()
            .flex_none()
            .w(sample_width + (em * 6. + px(30.)).max(px(120.)))
            .child(
                row()
                    .gap_0()
                    .child(
                        label(cx, ui, tr("Color"))
                            .w(sample_width)
                            .flex_none()
                            .pr_1()
                            .truncate(),
                    )
                    .child(label(cx, ui, tr("Hex"))),
            )
            .child(
                row()
                    .mt_1()
                    .child(self.command(Control::Spectrum, trigger, cx))
                    .child(self.text_field(Control::Hex, cx)),
            );
        let Some(s) = self.spectrum else {
            return field;
        };
        let close =
            cx.listener(|tabs, _, w, cx| tabs.edit_preferences(w, cx, |p, _, _| p.spectrum = None));
        let esc = shortcut("Esc");
        let popup =
            div()
                .id("color-spectrum")
                .occlude()
                .p_3()
                .w(px(290.))
                .flex()
                .flex_col()
                .gap_3()
                .rounded_lg()
                .shadow_lg()
                .bg(rgb(ui.panel))
                .border_1()
                .border_color(rgb(ui.border))
                .on_mouse_down_out(close)
                .on_mouse_up(MouseButton::Left, cx.listener(stop_drag))
                .on_mouse_up_out(MouseButton::Left, cx.listener(stop_drag))
                .child(s.track(Track::Shade, cx, SettingsWindow::change_spectrum))
                .child(s.track(Track::Hue, cx, SettingsWindow::change_spectrum))
                .child(
                    row()
                        .child(div().size(px(24.)).rounded_md().bg(rgb(s.color().0)))
                        .child(div().flex_1().child(String::from(s.color())))
                        .child(button(cx, ui, tr("Restore")).tooltip(tip(esc)).on_click(
                            cx.listener(|tabs, _, w, cx| {
                                tabs.edit_preferences(w, cx, |p, _, cx| {
                                    p.spectrum_key("escape", Modifiers::default(), cx);
                                });
                            }),
                        ))
                        .child(
                            super::primary_button(cx, ui, tr("Done")).on_click(cx.listener(
                                |tabs, _, w, cx| {
                                    tabs.edit_preferences(w, cx, |p, _, _| p.spectrum = None)
                                },
                            )),
                        ),
                );
        field.child(
            div().absolute().right_0().top_full().child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .snap_to_window_with_margin(px(6.))
                        .child(popup),
                )
                .priority(2),
            ),
        )
    }
}

fn stop_drag(
    tabs: &mut SettingsWindow,
    _: &gpui::MouseUpEvent,
    _: &mut Window,
    cx: &mut Context<SettingsWindow>,
) {
    let p = &mut tabs.editor;
    if let Some(s) = &mut p.spectrum
        && s.release()
    {
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_arrows_change_shade_and_hue_within_their_limits() {
        let mut s = Spectrum::new(Color(0xff0000));
        let (none, alt) = (Modifiers::default(), Modifiers::alt());
        assert!(!s.step("a", none));
        // The brightest red has no more to give.
        assert!(s.step("up", none) && s.step("right", none));
        assert_eq!(s.color(), Color(0xff0000));
        assert!(s.step("down", none));
        assert_eq!(s.color(), Color(0xf20000));
        assert!(s.step("up", none) && s.step("left", none));
        assert_eq!(s.color(), Color(0xff0d0d));
        // The hue goes round.
        s = Spectrum::new(Color(0xff0000));
        assert!(s.step("left", alt));
        assert_eq!(s.color(), Color(0xff004d));
        assert!(s.step("right", alt) && s.step("right", alt));
        assert_eq!(s.color(), Color(0xff4d00));
    }

    #[test]
    fn spectrum_preserves_hex_values_including_gray_and_black() {
        for value in [
            0, 0xffffff, 0x787878, 0x38bdf8, 0xc5a5ff, 0xffaf7b, 0xff0000, 0x00ff00, 0x0000ff,
        ] {
            assert_eq!(Spectrum::new(Color(value)).color(), Color(value));
        }
    }
}
