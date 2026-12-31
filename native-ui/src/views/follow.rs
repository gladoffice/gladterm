//! While Git or Editor is on the screen, it follows the disk, also without
//! Files. A hidden pane watches nothing and looks again when it is shown.
use super::{Views, directory::missing_above};
use crate::platform::files::watch::{self, Changes};
use gpui::{AppContext, Context, Task};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) struct Follower {
    /// The project folder, and what the pane shows of it.
    place: (PathBuf, PathBuf),
    nudge: async_channel::Sender<Changes>,
    _task: Task<()>,
}

/// The least time between checks. A log can grow all the time.
pub(super) const PAUSE: Duration = Duration::from_millis(250);
pub(super) const LONG_PAUSE: Duration = Duration::from_secs(1);

/// What a pane does about a change.
pub(super) enum Step {
    Done,
    /// It is loading, perhaps the state before the change. Ask again.
    Later,
    /// Wait for the check, and at least this long before the next one.
    Check(Task<()>, Duration),
}

/// The folders to watch. Each vanishes and returns inside another one of them.
/// The project folder is always there too: on Windows a watch below it alone
/// would keep other programs from renaming it.
type Folders = fn(&Path, &Path) -> HashSet<PathBuf>;

impl Follower {
    /// Follow another place, or nothing. `check` also learns whether this is the
    /// report that the new watch works.
    pub fn set(
        current: &mut Option<Self>,
        place: Option<(PathBuf, PathBuf)>,
        folders: Folders,
        check: fn(&mut Views, &Changes, bool, &mut Context<Views>) -> Step,
        cx: &mut Context<Views>,
    ) {
        if current.as_ref().map(|follower| &follower.place) == place.as_ref() {
            return;
        }
        *current = place.map(|place| {
            let (nudge, received) = async_channel::bounded(2);
            Self {
                place: place.clone(),
                nudge: nudge.clone(),
                _task: cx.spawn(async move |this, cx| {
                    let (paths, subscriptions) = async_channel::unbounded();
                    let _monitor = cx.background_spawn(watch::monitor(subscriptions, nudge));
                    let (mut subscribe, mut works) = (true, false);
                    loop {
                        if subscribe {
                            // Also try again what could not be watched before.
                            let (top, inner) = place.clone();
                            let find = async move { folders(&top, &inner) };
                            let _ = paths.try_send(cx.background_spawn(find).await);
                        }
                        let Ok(changes) = received.recv().await else {
                            return;
                        };
                        subscribe = !changes.subscription;
                        if changes.subscription && changes.directories.is_empty() {
                            continue;
                        }
                        let first = changes.subscription && !works;
                        works |= first;
                        let mut started;
                        let least = loop {
                            started = Instant::now();
                            match this.update(cx, |v, cx| check(v, &changes, first, cx)) {
                                Err(_) => return,
                                Ok(Step::Done) => break PAUSE,
                                Ok(Step::Check(task, least)) => {
                                    task.await;
                                    break least;
                                }
                                Ok(Step::Later) => {}
                            }
                            async_io::Timer::after(PAUSE).await;
                        };
                        // Keep a slow disk from using a core while it changes.
                        let pause = (started.elapsed() * 4).clamp(least, Duration::from_secs(5));
                        async_io::Timer::after(pause).await;
                    }
                }),
            }
        });
    }

    /// Check again because of something that this watch does not see.
    pub fn nudge(&self) {
        // With a full queue, the check that waits finds this change too.
        let _ = self.nudge.try_send(Changes::default());
    }
}

/// The project folder. While it is missing, also those where it can return.
pub(super) fn project(top: &Path) -> HashSet<PathBuf> {
    let mut folders = HashSet::from([top.to_owned()]);
    if !top.is_dir() {
        folders.extend(missing_above(top));
    }
    folders
}
