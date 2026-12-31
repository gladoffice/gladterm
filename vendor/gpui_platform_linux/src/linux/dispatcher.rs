// Modified by GladTerm. More background threads start while all of them hang. See NOTICE.md.
use calloop::{
    EventLoop, PostAction,
    channel::{self, Sender},
    timer::TimeoutAction,
};
use gpui_util::ResultExt;

use std::{
    io,
    mem::MaybeUninit,
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicIsize, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

use gpui::{
    PlatformDispatcher, Priority, PriorityQueueReceiver, PriorityQueueSender, RunnableVariant,
    profiler,
};

struct TimerAfter {
    duration: Duration,
    runnable: RunnableVariant,
}

pub(crate) struct LinuxDispatcher {
    main_sender: PriorityQueueCalloopSender<RunnableVariant>,
    timer_sender: Sender<TimerAfter>,
    background: Arc<Pool<RunnableVariant>>,
    main_thread_id: thread::ThreadId,
}

const MIN_THREADS: usize = 2;
/// Added threads count too. macOS has a similar limit.
const MAX_THREADS: usize = 64;
/// How long work waits while no thread takes any, before another one starts.
const STALL: Duration = Duration::from_millis(100);
/// How long all work finds a free thread before the added ones end.
const SPARE: Duration = Duration::from_secs(10);

/// Added by GladTerm. The threads for background work. A call can hang for as long
/// as a network folder does not answer. When that holds all threads, the terminals
/// wait too, so `watch` adds more. While work moves on, it adds none.
struct Pool<T> {
    /// `None` asks one thread to end.
    sender: PriorityQueueSender<Option<T>>,
    load: Arc<Load>,
    watcher: OnceLock<thread::Thread>,
}

struct Load {
    /// Threads that wait for work, minus work that waits for a thread.
    free: AtomicIsize,
    /// Counts up with everything that a thread takes.
    taken: AtomicUsize,
    threads: AtomicUsize,
    least: usize,
}

impl<T: Send + 'static> Pool<T> {
    fn new(least: usize, run: fn(T)) -> Arc<Self> {
        let (sender, receiver) = PriorityQueueReceiver::new();
        let load = Arc::new(Load {
            free: AtomicIsize::new(0),
            taken: AtomicUsize::new(0),
            threads: AtomicUsize::new(0),
            least,
        });
        for _ in 0..least {
            start(&receiver, &load, run).unwrap();
        }
        let pool = Arc::new(Self {
            sender,
            load: load.clone(),
            watcher: OnceLock::new(),
        });
        let weak = Arc::downgrade(&pool);
        let watcher = thread::Builder::new()
            .name("Pool".to_owned())
            .spawn(move || watch(&weak, &receiver, &load, run))
            .unwrap();
        let _ = pool.watcher.set(watcher.thread().clone());
        pool
    }

    fn send(&self, priority: Priority, work: Option<T>) {
        self.sender
            .send(priority, work)
            .unwrap_or_else(|_| panic!("blocking sender returned without value"));
        // Exactly the work without a free thread wakes the watcher. If that comes
        // early, its next `park` returns at once.
        if self.load.free.fetch_sub(1, Relaxed) <= 0
            && let Some(watcher) = self.watcher.get()
        {
            watcher.unpark();
        }
    }
}

impl<T> Drop for Pool<T> {
    fn drop(&mut self) {
        // The watcher finds the pool gone and ends.
        if let Some(watcher) = self.watcher.get() {
            watcher.unpark();
        }
    }
}

impl Load {
    /// Whether this thread can end. On Linux that would kill its children that
    /// asked for a signal at the end of their parent, such as a running `ssh`.
    fn end(&self) -> bool {
        std::fs::read("/proc/thread-self/children").is_ok_and(|children| children.is_empty())
            && self
                .threads
                .fetch_update(Relaxed, Relaxed, |n| (n > self.least).then(|| n - 1))
                .is_ok()
    }
}

fn start<T: Send + 'static>(
    receiver: &PriorityQueueReceiver<Option<T>>,
    load: &Arc<Load>,
    run: fn(T),
) -> io::Result<()> {
    let (mut receiver, own) = (receiver.clone(), load.clone());
    let i = load.threads.fetch_add(1, Relaxed);
    let started = thread::Builder::new()
        .name(format!("Worker-{i}"))
        .spawn(move || {
            loop {
                own.free.fetch_add(1, Relaxed);
                let Ok(work) = receiver.pop() else { return };
                own.taken.fetch_add(1, Relaxed);
                match work {
                    Some(work) => run(work),
                    None if own.end() => return,
                    None => {}
                }
            }
        });
    if started.is_err() {
        load.threads.fetch_sub(1, Relaxed);
    }
    started.map(drop)
}

/// Sleep until work finds no free thread. Then look every `STALL` until it does.
fn watch<T: Send + 'static>(
    pool: &Weak<Pool<T>>,
    receiver: &PriorityQueueReceiver<Option<T>>,
    load: &Arc<Load>,
    run: fn(T),
) {
    loop {
        let since = Instant::now();
        if load.threads.load(Relaxed) > load.least {
            thread::park_timeout(SPARE);
        } else {
            thread::park();
        }
        let spare = since.elapsed() >= SPARE;
        while load.free.load(Relaxed) < 0 {
            let taken = load.taken.load(Relaxed);
            thread::sleep(STALL);
            if load.free.load(Relaxed) < 0
                && load.taken.load(Relaxed) == taken
                && load.threads.load(Relaxed) < MAX_THREADS
            {
                start(receiver, load, run).log_err();
            }
        }
        let Some(pool) = pool.upgrade() else { return };
        if spare {
            let added = load.threads.load(Relaxed) - load.least;
            let free = load.free.load(Relaxed).max(0) as usize;
            for _ in 0..added.min(free) {
                pool.send(Priority::Low, None);
            }
        }
    }
}

impl LinuxDispatcher {
    pub fn new(main_sender: PriorityQueueCalloopSender<RunnableVariant>) -> Self {
        let thread_count =
            std::thread::available_parallelism().map_or(MIN_THREADS, |i| i.get().max(MIN_THREADS));
        let background = Pool::new(thread_count, |runnable: RunnableVariant| {
            let location = runnable.metadata().location;
            let spawned = runnable.metadata().spawned;
            profiler::update_running_task(spawned, location);
            runnable.run();
            profiler::save_task_timing();
        });

        let (timer_sender, timer_channel) = calloop::channel::channel::<TimerAfter>();
        std::thread::Builder::new()
            .name("Timer".to_owned())
            .spawn(move || {
                let mut event_loop: EventLoop<()> =
                    EventLoop::try_new().expect("Failed to initialize timer loop!");

                let handle = event_loop.handle();
                let timer_handle = event_loop.handle();
                let signal = event_loop.get_signal();
                handle
                    .insert_source(timer_channel, move |e, _, _| {
                        // The dispatcher owning the sender is gone; timers already
                        // scheduled would run tasks nothing can observe.
                        if let channel::Event::Closed = e {
                            signal.stop();
                        }
                        if let channel::Event::Msg(timer) = e {
                            let mut runnable = Some(timer.runnable);
                            timer_handle
                                .insert_source(
                                    calloop::timer::Timer::from_duration(timer.duration),
                                    move |_, _, _| {
                                        if let Some(runnable) = runnable.take() {
                                            let location = runnable.metadata().location;
                                            let spawned = runnable.metadata().spawned;
                                            profiler::update_running_task(spawned, location);
                                            runnable.run();
                                            profiler::save_task_timing();
                                        }
                                        TimeoutAction::Drop
                                    },
                                )
                                .expect("Failed to start timer");
                        }
                    })
                    .expect("Failed to start timer thread");

                event_loop.run(None, &mut (), |_| {}).log_err();
            })
            .unwrap();

        Self {
            main_sender,
            timer_sender,
            background,
            main_thread_id: thread::current().id(),
        }
    }
}

impl PlatformDispatcher for LinuxDispatcher {
    fn is_main_thread(&self) -> bool {
        thread::current().id() == self.main_thread_id
    }

    fn dispatch(&self, runnable: RunnableVariant, priority: Priority) {
        self.background.send(priority, Some(runnable));
    }

    fn dispatch_on_main_thread(&self, runnable: RunnableVariant, priority: Priority) {
        self.main_sender
            .send(priority, runnable)
            .unwrap_or_else(|runnable| {
                // NOTE: Runnable may wrap a Future that is !Send.
                //
                // This is usually safe because we only poll it on the main thread.
                // However if the send fails, we know that:
                // 1. main_receiver has been dropped (which implies the app is shutting down)
                // 2. we are on a background thread.
                // It is not safe to drop something !Send on the wrong thread, and
                // the app will exit soon anyway, so we must forget the runnable.
                std::mem::forget(runnable);
            });
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        if let Err(err) = self.timer_sender.send(TimerAfter { duration, runnable }) {
            // The timer thread has shut down. Dropping a scheduled runnable cancels its task
            // and makes the next poll of any awaiter panic. Leaking leaves the task pending,
            // which is acceptable during shutdown.
            std::mem::forget(err);
        }
    }

    fn spawn_realtime(&self, f: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(move || {
            // SAFETY: always safe to call
            let thread_id = unsafe { libc::pthread_self() };

            let policy = libc::SCHED_FIFO;
            let sched_priority = 65;

            // SAFETY: all sched_param members are valid when initialized to zero.
            let mut sched_param =
                unsafe { MaybeUninit::<libc::sched_param>::zeroed().assume_init() };
            sched_param.sched_priority = sched_priority;
            // SAFETY: sched_param is a valid initialized structure
            let result = unsafe { libc::pthread_setschedparam(thread_id, policy, &sched_param) };
            if result != 0 {
                log::warn!("failed to set realtime thread priority");
            }

            f();
        });
    }
}

pub struct PriorityQueueCalloopSender<T> {
    sender: PriorityQueueSender<T>,
    ping: calloop::ping::Ping,
}

impl<T> PriorityQueueCalloopSender<T> {
    fn new(tx: PriorityQueueSender<T>, ping: calloop::ping::Ping) -> Self {
        Self { sender: tx, ping }
    }

    fn send(&self, priority: Priority, item: T) -> Result<(), gpui::queue::SendError<T>> {
        let res = self.sender.send(priority, item);
        if res.is_ok() {
            self.ping.ping();
        }
        res
    }
}

impl<T> Drop for PriorityQueueCalloopSender<T> {
    fn drop(&mut self) {
        self.ping.ping();
    }
}

pub struct PriorityQueueCalloopReceiver<T> {
    receiver: PriorityQueueReceiver<T>,
    source: calloop::ping::PingSource,
    ping: calloop::ping::Ping,
}

impl<T> PriorityQueueCalloopReceiver<T> {
    pub fn new() -> (PriorityQueueCalloopSender<T>, Self) {
        let (ping, source) = calloop::ping::make_ping().expect("Failed to create a Ping.");

        let (tx, rx) = PriorityQueueReceiver::new();

        (
            PriorityQueueCalloopSender::new(tx, ping.clone()),
            Self {
                receiver: rx,
                source,
                ping,
            },
        )
    }
}

use calloop::channel::Event;

#[derive(Debug)]
pub struct ChannelError(calloop::ping::PingError);

impl std::fmt::Display for ChannelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl std::error::Error for ChannelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl<T> calloop::EventSource for PriorityQueueCalloopReceiver<T> {
    type Event = Event<T>;
    type Metadata = ();
    type Ret = ();
    type Error = ChannelError;

    fn process_events<F>(
        &mut self,
        readiness: calloop::Readiness,
        token: calloop::Token,
        mut callback: F,
    ) -> Result<calloop::PostAction, Self::Error>
    where
        F: FnMut(Self::Event, &mut Self::Metadata) -> Self::Ret,
    {
        let mut clear_readiness = false;
        let mut disconnected = false;

        let action = self
            .source
            .process_events(readiness, token, |(), &mut ()| {
                let mut is_empty = true;

                let receiver = self.receiver.clone();
                for runnable in receiver.try_iter() {
                    match runnable {
                        Ok(r) => {
                            callback(Event::Msg(r), &mut ());
                            is_empty = false;
                        }
                        Err(_) => {
                            disconnected = true;
                        }
                    }
                }

                if disconnected {
                    callback(Event::Closed, &mut ());
                }

                if is_empty {
                    clear_readiness = true;
                }
            })
            .map_err(ChannelError)?;

        if disconnected {
            Ok(PostAction::Remove)
        } else if clear_readiness {
            Ok(action)
        } else {
            // Re-notify the ping source so we can try again.
            self.ping.ping();
            Ok(PostAction::Continue)
        }
    }

    fn register(
        &mut self,
        poll: &mut calloop::Poll,
        token_factory: &mut calloop::TokenFactory,
    ) -> calloop::Result<()> {
        self.source.register(poll, token_factory)
    }

    fn reregister(
        &mut self,
        poll: &mut calloop::Poll,
        token_factory: &mut calloop::TokenFactory,
    ) -> calloop::Result<()> {
        self.source.reregister(poll, token_factory)
    }

    fn unregister(&mut self, poll: &mut calloop::Poll) -> calloop::Result<()> {
        self.source.unregister(poll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Work = Box<dyn FnOnce() + Send>;

    fn wait(what: &str, done: impl Fn() -> bool) {
        let since = Instant::now();
        while !done() {
            assert!(since.elapsed() < 3 * SPARE, "{what}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn hanging_work_gets_more_threads_for_a_while() {
        let pool = Pool::new(2, |work: Work| work());
        let threads = || pool.load.threads.load(Relaxed);
        let done = Arc::new(AtomicUsize::new(0));
        let send = |work: Work| pool.send(Priority::Medium, Some(work));
        let count = || {
            let done = done.clone();
            Box::new(move || {
                done.fetch_add(1, Relaxed);
            })
        };

        // Work that moves on needs no more threads, however much of it waits.
        for _ in 0..1000 {
            let count = count();
            send(Box::new(move || {
                thread::sleep(Duration::from_millis(2));
                count();
            }));
        }
        wait("the burst", || done.load(Relaxed) == 1000);
        // A busy computer can stop both threads for a moment.
        assert!(threads() < 5, "{}", threads());

        // Nobody sends anything after the last one.
        let (answer, hang) = std::sync::mpsc::channel::<()>();
        let hang = Arc::new(std::sync::Mutex::new(hang));
        for _ in 0..5 {
            let hang = hang.clone();
            send(Box::new(move || {
                let _ = hang.lock().unwrap().recv();
            }));
        }
        send(count());
        wait("work beside five hanging calls", || {
            done.load(Relaxed) == 1001
        });
        assert!(threads() > 5);

        // All calls return, and only the first threads stay.
        drop(answer);
        wait("the added threads to end", || threads() == 2);
        send(count());
        wait("work afterwards", || done.load(Relaxed) == 1002);
    }

    #[test]
    fn hanging_work_stops_at_the_limit_and_loses_nothing() {
        let pool = Pool::new(2, |work: Work| work());
        let done = Arc::new(AtomicUsize::new(0));
        let (answer, hang) = std::sync::mpsc::channel::<()>();
        let hang = Arc::new(std::sync::Mutex::new(hang));
        for _ in 0..MAX_THREADS + 6 {
            let (hang, done) = (hang.clone(), done.clone());
            let work = move || {
                let _ = hang.lock().unwrap().recv();
                done.fetch_add(1, Relaxed);
            };
            pool.send(Priority::Medium, Some(Box::new(work)));
        }
        wait("all threads", || {
            pool.load.threads.load(Relaxed) == MAX_THREADS
        });
        thread::sleep(3 * STALL);
        assert_eq!(pool.load.threads.load(Relaxed), MAX_THREADS);
        assert_eq!(done.load(Relaxed), 0);
        drop(answer);
        wait("all work", || done.load(Relaxed) == MAX_THREADS + 6);

        // Closing the pool ends its threads.
        let load = Arc::downgrade(&pool.load);
        drop(pool);
        wait("the end", || load.strong_count() == 0);
    }

    #[test]
    fn calloop_works() {
        let mut event_loop = calloop::EventLoop::try_new().unwrap();
        let handle = event_loop.handle();

        let (tx, rx) = PriorityQueueCalloopReceiver::new();

        struct Data {
            got_msg: bool,
            got_closed: bool,
        }

        let mut data = Data {
            got_msg: false,
            got_closed: false,
        };

        let _channel_token = handle
            .insert_source(rx, move |evt, &mut (), data: &mut Data| match evt {
                Event::Msg(()) => {
                    data.got_msg = true;
                }

                Event::Closed => {
                    data.got_closed = true;
                }
            })
            .unwrap();

        // nothing is sent, nothing is received
        event_loop
            .dispatch(Some(::std::time::Duration::ZERO), &mut data)
            .unwrap();

        assert!(!data.got_msg);
        assert!(!data.got_closed);
        // a message is send

        tx.send(Priority::Medium, ()).unwrap();
        event_loop
            .dispatch(Some(::std::time::Duration::ZERO), &mut data)
            .unwrap();

        assert!(data.got_msg);
        assert!(!data.got_closed);

        // the sender is dropped
        drop(tx);
        event_loop
            .dispatch(Some(::std::time::Duration::ZERO), &mut data)
            .unwrap();

        assert!(data.got_msg);
        assert!(data.got_closed);
    }
}
