//! End this process after a time unless the alarm is set again.
use std::time::Duration;

/// A clock that also runs while the computer sleeps, unlike an alarm.
#[cfg(unix)]
pub fn clock() -> Duration {
    // The monotonic clock of macOS counts sleep, that of Linux does not.
    #[cfg(target_os = "linux")]
    const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;
    #[cfg(not(target_os = "linux"))]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is valid for the call, and both systems have this clock.
    let result = unsafe { libc::clock_gettime(CLOCK, &mut now) };
    assert_eq!(result, 0, "The system has no clock.");
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

/// The performance counter behind `Instant` counts sleep on Windows.
#[cfg(windows)]
pub fn clock() -> Duration {
    static START: std::sync::LazyLock<std::time::Instant> =
        std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed()
}

#[cfg(unix)]
pub fn alarm(seconds: u32) {
    // SAFETY: alarm has no pointer arguments. No other timer is installed in
    // the dedicated processes that use it.
    unsafe { libc::alarm(seconds) };
}

#[cfg(windows)]
pub fn alarm(seconds: u32) {
    use std::{
        sync::{Condvar, Mutex, Once},
        thread,
        time::Instant,
    };
    static DEADLINE: Mutex<Option<Instant>> = Mutex::new(None);
    static CHANGED: Condvar = Condvar::new();
    static WATCH: Once = Once::new();
    *DEADLINE.lock().unwrap() =
        (seconds > 0).then(|| Instant::now() + Duration::from_secs(seconds.into()));
    CHANGED.notify_one();
    WATCH.call_once(|| {
        thread::spawn(|| {
            let mut deadline = DEADLINE.lock().unwrap();
            loop {
                deadline = match *deadline {
                    None => CHANGED.wait(deadline).unwrap(),
                    Some(at) => {
                        let left = at.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            std::process::exit(1);
                        }
                        CHANGED.wait_timeout(deadline, left).unwrap().0
                    }
                };
            }
        });
    });
}
