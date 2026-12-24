//! Play animated pictures with one timer for the next frame. Only drawing
//! starts it, so a picture that nobody sees costs nothing.
use gpui::{App, Context, RenderImage, Task, Window};
use std::{
    num::NonZeroU32,
    time::{Duration, Instant},
};

/// Longer without a drawing, and the picture was out of sight.
const HIDDEN: Duration = Duration::from_secs(1);

/// Where one animation is. It rests while it is not drawn.
#[derive(Debug, Default)]
pub(super) struct Playback {
    index: usize,
    /// When this frame appeared, unless the picture rests.
    since: Option<Instant>,
    /// Finished rounds.
    rounds: u32,
}

/// Browsers show a frame that asks for up to 10 ms for 100 ms.
fn delay(image: &RenderImage, index: usize) -> Duration {
    let delay = Duration::from(image.delay(index));
    if delay <= Duration::from_millis(10) {
        Duration::from_millis(100)
    } else {
        delay
    }
}

/// Whether animations play in this window.
pub(super) fn plays(w: &Window, cx: &App) -> bool {
    w.is_window_active() && !cx.reduce_motion()
}

impl Playback {
    /// The frame to draw now and the time until the next one. An animation
    /// without `rounds` never ends. Others stay on their last frame.
    pub(super) fn frame(
        &mut self,
        image: &RenderImage,
        rounds: Option<NonZeroU32>,
        now: Instant,
        plays: bool,
    ) -> (usize, Option<Duration>) {
        let ended = |played| rounds.is_some_and(|rounds| played >= rounds.get());
        let count = image.frame_count();
        if count < 2 || !plays || ended(self.rounds) {
            self.since = None;
            return (self.index, None);
        }
        let mut passed = self
            .since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        if passed > delay(image, self.index) + HIDDEN {
            passed = Duration::ZERO;
        }
        loop {
            let delay = delay(image, self.index);
            if passed < delay {
                self.since = Some(now - passed);
                return (self.index, Some(delay - passed));
            }
            passed -= delay;
            if self.index + 1 < count {
                self.index += 1;
                continue;
            }
            self.rounds = self.rounds.saturating_add(1);
            if ended(self.rounds) {
                self.since = None;
                return (self.index, None);
            }
            self.index = 0;
        }
    }
}

/// Draw the view again when the next frame is due. Keep the task while the
/// picture is shown.
pub(super) fn wake<T: 'static>(delay: Duration, cx: &Context<T>) -> Task<()> {
    let timer = cx.background_executor().timer(delay);
    cx.spawn(async move |this, cx| {
        timer.await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Frame, RgbaImage};

    fn picture(delays: &[u32]) -> RenderImage {
        let frame = |ms: &u32| {
            Frame::from_parts(
                RgbaImage::new(1, 1),
                0,
                0,
                Delay::from_numer_denom_ms(*ms, 1),
            )
        };
        RenderImage::new(delays.iter().map(frame).collect::<Vec<_>>())
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn the_timer_waits_for_the_next_frame() {
        let image = picture(&[200, 50]);
        let start = Instant::now();
        let mut playback = Playback::default();
        let mut at = |time| playback.frame(&image, None, start + ms(time), true);
        assert_eq!(at(0), (0, Some(ms(200))));
        assert_eq!(at(150), (0, Some(ms(50))));
        assert_eq!(at(210), (1, Some(ms(40))));
        // A late drawing skips what is over and keeps the rhythm.
        assert_eq!(at(460), (1, Some(ms(40))));
        let still = Playback::default().frame(&picture(&[200]), None, start, true);
        assert_eq!(still, (0, None));
    }

    #[test]
    fn very_short_frames_last_as_long_as_in_browsers() {
        let image = picture(&[0, 10, 20]);
        let start = Instant::now();
        let mut playback = Playback::default();
        let mut at = |time| playback.frame(&image, None, start + ms(time), true);
        assert_eq!(at(0), (0, Some(ms(100))));
        assert_eq!(at(100), (1, Some(ms(100))));
        assert_eq!(at(200), (2, Some(ms(20))));
    }

    #[test]
    fn a_finite_animation_ends_on_its_last_frame() {
        let image = picture(&[100, 100]);
        let start = Instant::now();
        let mut playback = Playback::default();
        let mut at = |time| playback.frame(&image, NonZeroU32::new(2), start + ms(time), true);
        for (time, index) in [(0, 0), (100, 1), (200, 0), (300, 1)] {
            assert_eq!(at(time), (index, Some(ms(100))));
        }
        assert_eq!(at(400), (1, None));
        assert_eq!(at(5000), (1, None));
    }

    #[test]
    fn an_animation_rests_while_it_does_not_play_or_is_out_of_sight() {
        let image = picture(&[100, 100]);
        let start = Instant::now();
        let mut playback = Playback::default();
        let mut at = |time, plays| playback.frame(&image, None, start + ms(time), plays);
        at(0, true);
        assert_eq!(at(100, true), (1, Some(ms(100))));
        // An inactive window or reduced motion.
        assert_eq!(at(150, false), (1, None));
        assert_eq!(at(450, true), (1, Some(ms(100))));
        // Another tab covered the picture for a minute.
        assert_eq!(at(60_450, true), (1, Some(ms(100))));
    }
}
