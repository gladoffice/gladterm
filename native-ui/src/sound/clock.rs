//! The time in a sound or a video. The sound device moves it on in steps, and
//! pictures need the time between them.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// The clock stops this long after the last sound.
const AHEAD: Duration = Duration::from_millis(200);
/// Smaller differences only change the speed a little.
const APART: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default)]
struct State {
    at: Duration,
    /// When it was `at`, unless the clock stands.
    since: Option<Instant>,
    /// It needs no sound to go on.
    free: bool,
}

#[derive(Debug, Default)]
pub struct Clock(Mutex<State>);

impl State {
    fn read(&self, now: Instant) -> Duration {
        let Some(since) = self.since else {
            return self.at;
        };
        let passed = now.saturating_duration_since(since);
        self.at + if self.free { passed } else { passed.min(AHEAD) }
    }

    fn hear(&mut self, at: Duration, now: Instant) {
        // The device says so before the first sound arrives there.
        if self.since.is_none() && at <= self.at {
            return;
        }
        let shown = self.read(now);
        let at = if self.since.is_none() || shown.abs_diff(at) > APART {
            at
        } else if at > shown {
            shown + (at - shown) / 10
        } else {
            shown - (shown - at) / 10
        };
        (self.at, self.since) = (at, Some(now));
    }
}

impl Clock {
    pub fn new(at: Duration) -> Self {
        Self(Mutex::new(State {
            at,
            ..State::default()
        }))
    }

    pub fn now(&self) -> Duration {
        self.0.lock().unwrap().read(Instant::now())
    }

    /// What is heard at this moment.
    pub fn hear(&self, at: Duration) {
        self.0.lock().unwrap().hear(at, Instant::now());
    }

    /// Go on without any sound.
    pub fn run(&self) {
        let mut state = self.0.lock().unwrap();
        let now = Instant::now();
        *state = State {
            at: state.read(now),
            since: Some(now),
            free: true,
        };
    }
}

#[test]
fn the_clock_follows_the_sound_without_jumps() {
    let ms = Duration::from_millis;
    let start = Instant::now();
    let mut state = State {
        at: ms(5_000),
        ..State::default()
    };
    // Nothing was heard yet.
    state.hear(ms(5_000), start);
    assert_eq!(state.read(start + ms(900)), ms(5_000));
    let mut last = ms(5_000);
    for step in 1..200_u64 {
        // The device reports steps of 50 ms, up to 20 ms late.
        let now = start + ms(1_000 + step * 50);
        state.hear(ms(5_000 + step * 50 - step % 3 * 10), now);
        for part in 0..5 {
            let shown = state.read(now + ms(part * 10));
            let step = shown.checked_sub(last).unwrap();
            assert!(step <= ms(60), "{step:?}");
            last = shown;
        }
    }
    assert!(last.abs_diff(ms(5_000 + 199 * 50 + 40)) < ms(25));
    // It waits for a sound that stalls, and follows one that jumps.
    let now = start + ms(1_000 + 199 * 50);
    assert_eq!(state.read(now + ms(9_000)), state.read(now + ms(200)));
    state.hear(ms(90_000), now + ms(9_000));
    assert_eq!(state.read(now + ms(9_010)), ms(90_010));
}

#[test]
fn a_clock_without_sound_runs_from_where_it_stands() {
    let clock = Clock::new(Duration::from_secs(7));
    assert_eq!(clock.now(), Duration::from_secs(7));
    clock.run();
    std::thread::sleep(Duration::from_millis(20));
    let now = clock.now();
    assert!(now >= Duration::from_millis(7_020), "{now:?}");
}
