//! End this process after a time unless the alarm is set again.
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
        time::{Duration, Instant},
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
