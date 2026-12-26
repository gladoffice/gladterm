//! A small player for one sound file. Nothing runs before the user presses
//! play, and only drawing keeps the clock going.
use super::{Views, columns::show_duration, control::failed, display_path, inspection::Inspection};
use crate::{
    i18n::{msg, tr},
    platform::process::CancelOnDrop,
    sound::player::Sound,
    tabs::tip,
    theme::UiColors,
};
use anyhow::Result;
use gladterm_control::commands::{Code, Failure, editor::DocumentInfo};
use gpui::{
    AnyElement, App, AsyncWindowContext, Bounds, Context, DispatchPhase, Entity, FontWeight,
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Role, Task, WeakEntity, Window, accesskit::Action, accesskit::ActionData, canvas, div,
    prelude::*, px, relative, rgb,
};
use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// The arrow keys move this far.
const STEP: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(250);

/// Wait until something is heard, or fail like the player. A hidden view draws
/// nothing, so this has to look at the position itself.
pub(crate) async fn started(
    view: &Entity<Views>,
    from: Duration,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    let late = Instant::now() + Duration::from_secs(10);
    loop {
        let waiting = view.read_with(cx, |views, _| {
            let player = &views.viewport.player;
            match &player.error {
                Some(error) => Err(failed(error.clone())),
                None => Ok(player.playing.is_some() && player.position() <= from),
            }
        })?;
        if !waiting {
            return Ok(());
        }
        if Instant::now() > late {
            let text = "The sound did not start in time. Check the sound system.";
            return Err(Failure::new(Code::Timeout, text).into());
        }
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
    }
}

/// Where the user is in one file.
#[derive(Default)]
pub(super) struct Player {
    /// In milliseconds. The sound moves it on while it plays.
    position: Arc<AtomicU64>,
    /// The sound ends with this task.
    playing: Option<Task<()>>,
    /// Draws the next position.
    tick: Option<Task<()>>,
    /// Where the user holds the slider.
    held: Option<Duration>,
    slider: Rc<Cell<Bounds<Pixels>>>,
    error: Option<String>,
}

/// The Editor with the only sound of the program.
struct Playing(WeakEntity<Views>);
impl gpui::Global for Playing {}

impl Player {
    pub(super) fn pause(&mut self) {
        let position = self.position();
        self.playing = None;
        self.tick = None;
        self.held = None;
        // The task that just ended can still write to the old one.
        self.move_to(position);
    }

    fn position(&self) -> Duration {
        Duration::from_millis(self.position.load(Ordering::Relaxed))
    }

    fn move_to(&mut self, to: Duration) {
        self.position = Arc::new(AtomicU64::new(to.as_millis() as u64));
    }

    /// The time below the pointer.
    fn time_at(&self, x: Pixels, length: Duration) -> Duration {
        let slider = self.slider.get();
        let part = (x - slider.left()) / slider.size.width.max(px(1.));
        length.mul_f32(part.clamp(0., 1.))
    }
}

impl Views {
    fn sound(&self) -> Option<&Sound> {
        match self.page.as_ref()? {
            super::Load::Ready(page) => match page.inspection()? {
                Inspection::Sound(sound) => Some(sound),
                _ => None,
            },
            _ => None,
        }
    }

    /// Before each frame: end a sound whose file is gone from the Editor, and
    /// draw again soon while one plays.
    pub(super) fn follow_sound(&mut self, cx: &mut Context<Self>) {
        if self.viewport.player.playing.is_none() {
            return;
        }
        if self.sound().is_none() {
            self.viewport.player.pause();
        } else if self.show_preview && self.viewport.player.tick.is_none() {
            self.viewport.player.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TICK).await;
                let _ = this.update(cx, |views, cx| {
                    views.viewport.player.tick = None;
                    cx.notify();
                });
            }));
        }
    }

    fn toggle_sound(&mut self, cx: &mut Context<Self>) {
        if self.viewport.player.playing.is_some() {
            self.pause_sound(cx);
        } else {
            self.start_sound(cx);
        }
    }

    pub(crate) fn pause_sound(&mut self, cx: &mut Context<Self>) {
        self.viewport.player.pause();
        cx.notify();
    }

    fn start_sound(&mut self, cx: &mut Context<Self>) {
        let length = self.sound().and_then(|sound| sound.facts.length);
        let player = &mut self.viewport.player;
        // The position has whole milliseconds.
        if length.is_some_and(|end| player.position().as_millis() >= end.as_millis()) {
            player.move_to(Duration::ZERO);
        }
        self.play_sound(false, cx);
    }

    /// The length can be unknown. Fails if this Editor shows no sound file.
    pub(crate) fn sound_length(&self) -> Result<Option<Duration>> {
        let sound = self.sound().ok_or_else(|| {
            failed("This Editor shows no sound file. Use editor show with a sound file first.")
        })?;
        Ok(sound.facts.length)
    }

    /// For `editor play`. Returns where the sound starts.
    pub(crate) fn play_from(
        &mut self,
        at: Option<f64>,
        cx: &mut Context<Self>,
    ) -> Result<Duration> {
        let length = self.sound_length()?;
        if let Some(at) = at {
            let at = Duration::try_from_secs_f64(at).ok();
            let at = at.filter(|at| length.is_none_or(|end| *at < end));
            let at = at.ok_or_else(|| {
                Failure::usage(match length {
                    Some(end) => format!(
                        "Use a time from 0 to less than {:.1} seconds.",
                        end.as_secs_f64()
                    ),
                    None => "Use a time of zero or more seconds.".into(),
                })
            })?;
            self.viewport.player.pause();
            self.viewport.player.move_to(at);
        }
        if self.viewport.player.playing.is_none() {
            self.start_sound(cx);
        }
        Ok(self.viewport.player.position())
    }

    pub(super) fn describe_sound(&self, info: &mut DocumentInfo) {
        let Some(sound) = self.sound() else { return };
        let player = &self.viewport.player;
        let playing = player.playing.is_some();
        info.sound = Some(if playing { "playing" } else { "paused" }.into());
        let length = sound.facts.length;
        let at = player.position().min(length.unwrap_or(Duration::MAX));
        info.position = Some(at.as_secs_f64());
        info.length = length.map(|length| length.as_secs_f64());
        info.error.clone_from(&player.error);
    }

    fn play_sound(&mut self, settle: bool, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let last = cx.try_global::<Playing>().map(|last| last.0.clone());
        if let Some(last) = last.filter(|last| *last != this) {
            let _ = last.update(cx, |views, cx| {
                views.viewport.player.pause();
                cx.notify();
            });
        }
        cx.set_global(Playing(this));
        self.viewport.player.pause();
        let Some(sound) = self.sound() else { return };
        let player = &self.viewport.player;
        let cancel = CancelOnDrop::default();
        let (from, position) = (player.position(), player.position.clone());
        let sound = sound.play(from, settle, position, cancel.flag(), cx);
        self.viewport.player.error = None;
        self.viewport.player.playing = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let result = sound.await;
            let _ = this.update(cx, |views, cx| {
                let player = &mut views.viewport.player;
                player.pause();
                match result {
                    Ok(()) => player.move_to(Duration::ZERO),
                    Err(e) => player.error = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn seek_sound(&mut self, to: Duration, cx: &mut Context<Self>) {
        let Some(sound) = self.sound() else { return };
        let to = to.min(sound.facts.length.unwrap_or(Duration::MAX));
        let playing = self.viewport.player.playing.is_some();
        self.viewport.player.pause();
        self.viewport.player.move_to(to);
        if playing {
            self.play_sound(true, cx);
        }
        cx.notify();
    }

    fn step_sound(&mut self, back: bool, cx: &mut Context<Self>) {
        if self
            .sound()
            .is_none_or(|sound| sound.facts.length.is_none())
        {
            return;
        }
        let at = self.viewport.player.position();
        let to = if back {
            at.saturating_sub(STEP)
        } else {
            at + STEP
        };
        self.seek_sound(to, cx);
    }

    fn player_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers != Modifiers::default() {
            return;
        }
        match event.keystroke.key.as_str() {
            "space" if event.is_held => {}
            "space" => self.toggle_sound(cx),
            "left" => self.step_sound(true, cx),
            "right" => self.step_sound(false, cx),
            "home" => self.seek_sound(Duration::ZERO, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn player(&self, sound: &Sound, ui: UiColors, cx: &Context<Self>) -> AnyElement {
        let player = &self.viewport.player;
        let facts = &sound.facts;
        let at = player.held.unwrap_or_else(|| player.position());
        let at = at.min(facts.length.unwrap_or(Duration::MAX));
        let title = facts.title.as_deref().map(|t| display_path(Path::new(t)));
        let title = title.unwrap_or_else(|| super::document_name(self.file.as_deref()));
        let artist = facts.artist.as_deref().map(|a| display_path(Path::new(a)));
        let channels = match facts.channels {
            1 => tr("Mono").to_owned(),
            2 => tr("Stereo").to_owned(),
            n => msg("{} channels", &[&n]),
        };
        // Rounding would show a second before it was heard.
        let clock = |time: Duration| show_duration(Duration::from_secs(time.as_secs()));
        let mut details = format!(
            "{}  ·  {} kHz  ·  {channels}",
            sound.format,
            f64::from(facts.rate) / 1000.
        );
        let mut times = clock(at);
        if let Some(length) = facts.length.map(clock) {
            details.push_str("  ·  ");
            details.push_str(&length);
            times.push_str(" / ");
            times.push_str(&length);
        }
        let (label, icon) = if player.playing.is_some() {
            ("Pause", crate::icon!("pause", 18.))
        } else {
            ("Play", crate::icon!("play", 18.))
        };
        // The label changes, but the button keeps the keyboard.
        let button = crate::button::button("play-sound", tr(label))
            .size(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgb(ui.accent))
            .text_color(rgb(ui.on_accent))
            .hover(move |s| s.bg(rgb(ui.accent_hover)))
            .tooltip(tip(tr(label)))
            .aria_keyshortcuts("Space")
            .child(icon)
            .on_click(cx.listener(|views, _, _, cx| views.toggle_sound(cx)));
        div()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|views, _, w, cx| w.focus(&views.editor_focus, cx)),
            )
            .on_key_down(cx.listener(Self::player_key))
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(px(440.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(artist.map(|artist| div().truncate().child(artist)))
                    .child(div().text_color(rgb(ui.muted)).child(details))
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(button)
                            .child(self.slider(at, facts.length, &times, ui, cx))
                            .child(div().flex_none().child(times)),
                    )
                    .children(player.error.clone().map(|error| {
                        // The button stays under the mouse.
                        div()
                            .absolute()
                            .top_full()
                            .left_0()
                            .right_0()
                            .pt_2()
                            .whitespace_normal()
                            .text_color(rgb(ui.error))
                            .child(error)
                    })),
            )
            .into_any_element()
    }

    fn slider(
        &self,
        at: Duration,
        length: Option<Duration>,
        times: &str,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let part = length.map_or(0., |end| at.as_secs_f32() / end.as_secs_f32().max(0.001));
        let bounds = self.viewport.player.slider.clone();
        let views = cx.weak_entity();
        let step = |back| {
            let step = cx.listener(move |views: &mut Self, (): &(), _, cx| {
                views.step_sound(back, cx);
            });
            move |_: Option<&ActionData>, w: &mut Window, cx: &mut App| step(&(), w, cx)
        };
        let set = cx.listener(|views, to: &f64, _, cx| {
            if let Ok(to) = Duration::try_from_secs_f64(*to) {
                views.seek_sound(to, cx);
            }
        });
        div()
            .id("sound-position")
            // Readers announce it, and the keys of the pane work from here.
            .track_focus(&self.editor_focus)
            .role(Role::Slider)
            .aria_label(tr("Position"))
            .aria_value(times.to_owned())
            .aria_numeric_value(at.as_secs_f64())
            .aria_min_numeric_value(0.)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(24.))
            .flex()
            .items_center()
            .map(|slider| match length {
                // It cannot show where the sound is, but it keeps the keyboard.
                None => crate::button::disabled(slider).opacity(0.35),
                Some(length) => slider
                    .aria_max_numeric_value(length.as_secs_f64())
                    .aria_numeric_value_step(STEP.as_secs_f64())
                    .on_a11y_action(Action::Decrement, step(true))
                    .on_a11y_action(Action::Increment, step(false))
                    .on_a11y_action(Action::SetValue, move |data, w, cx| {
                        if let Some(ActionData::NumericValue(to)) = data {
                            set(to, w, cx);
                        }
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|views, e: &MouseDownEvent, _, cx| {
                            views.hold_sound(e.position.x, cx);
                        }),
                    ),
            })
            .child(
                div()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .bg(rgb(ui.border))
                    .child(
                        div()
                            .h_full()
                            .w(relative(part))
                            .rounded_full()
                            .bg(rgb(ui.accent)),
                    ),
            )
            .child(
                canvas(
                    move |new, _, _| bounds.set(new),
                    move |_, (), w, _| follow_pointer(&views, w),
                )
                .absolute()
                .inset_0(),
            )
    }

    fn hold_sound(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(length) = self.sound().and_then(|sound| sound.facts.length) else {
            return;
        };
        let to = self.viewport.player.time_at(x, length);
        self.viewport.player.held = Some(to);
        cx.notify();
    }

    fn release_sound(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.viewport.player.held.take() {
            self.seek_sound(to, cx);
        }
    }
}

/// The pointer may leave the slider while the user holds it. Waiting for the
/// press would lose moves that come before the next frame.
fn follow_pointer(views: &WeakEntity<Views>, w: &mut Window) {
    let held = views.clone();
    w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = held.update(cx, |views, cx| {
                if views.viewport.player.held.is_none() {
                    return;
                }
                if e.pressed_button == Some(MouseButton::Left) {
                    views.hold_sound(e.position.x, cx);
                } else {
                    // The button went up outside the window.
                    views.release_sound(cx);
                }
            });
        }
    });
    let views = views.clone();
    w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let _ = views.update(cx, |views, cx| views.release_sound(cx));
        }
    });
}
