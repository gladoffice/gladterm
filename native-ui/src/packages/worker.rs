//! One Lua state on one thread for each plugin that has been visible. It sleeps
//! between calls and keeps only the newest context of each place.
use super::{
    Package, Place, open_file, read,
    tree::{self, Node},
};
use crate::{
    theme::file_icons::is_safe,
    views::{ImageFailure, frames, swap_channels},
    worker::lua::script::{Script, busy},
};
use gpui::{EntityId, RenderImage, SharedString};
use mlua::{Error, Function, Result, Table};
use std::{
    collections::{HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    num::NonZeroU32,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// At most ten calls in a second.
const PAUSE: Duration = Duration::from_millis(100);
/// Processor time of Lua within `WINDOW`. A plugin that uses more is stopped.
const BUDGET: Duration = Duration::from_secs(1);
const WINDOW: Duration = Duration::from_secs(10);
/// Clicks that wait for a slow plugin.
const CLICKS: usize = 8;
const MAX_FILE: u64 = 1024 * 1024;
const MAX_ICON: u64 = 64 * 1024;
const MAX_ICONS: u64 = 256 * 1024;
/// All frames of all images of one plugin.
const MAX_DECODED: u64 = 16 * 1024 * 1024;

/// A place in one window or pane.
pub(super) type Slot = (Place, EntityId);

/// What `view` gets. It never holds commands, paths or text of a program.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Context {
    pub width: u32,
    pub height: u32,
    pub dark: bool,
    pub language: &'static str,
    pub pane: Option<u64>,
    pub session: Option<u64>,
    pub agent: Option<String>,
    pub status: &'static str,
    pub certain: bool,
    pub tool: Option<&'static str>,
}

/// A file of the package, ready to draw.
#[derive(Clone)]
pub(super) enum Drawing {
    Image {
        image: Arc<RenderImage>,
        rounds: Option<NonZeroU32>,
    },
    /// GPUI keeps drawings by name, so the name follows from the content.
    Icon(SharedString, Arc<[u8]>),
}

pub(super) enum Reply {
    View {
        slot: Slot,
        tree: Option<Arc<Node>>,
        /// Those that no earlier tree used.
        files: Vec<(SharedString, Drawing)>,
    },
    /// `on` ran, so every view can differ now.
    Clicked,
    /// The thread has ended.
    Failed(String),
}

enum Job {
    View(Slot, Context),
    Click(String),
}

#[derive(Default)]
struct Queue {
    views: Vec<(Slot, Context)>,
    clicks: VecDeque<String>,
}

#[derive(Default)]
struct Mailbox {
    queue: Mutex<Queue>,
    changed: Condvar,
    stopped: Arc<AtomicBool>,
}

impl Mailbox {
    /// Sleep until there is work and it may start. Without work this waits for
    /// no time at all.
    fn next(&self, last: &mut Option<Instant>) -> Option<Job> {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if self.stopped.load(Ordering::Relaxed) {
                return None;
            }
            if queue.views.is_empty() && queue.clicks.is_empty() {
                queue = self.changed.wait(queue).unwrap();
                continue;
            }
            let pause = last.map_or(Duration::ZERO, |last| PAUSE.saturating_sub(last.elapsed()));
            if !pause.is_zero() {
                queue = self.changed.wait_timeout(queue, pause).unwrap().0;
                continue;
            }
            *last = Some(Instant::now());
            return Some(match queue.clicks.pop_front() {
                Some(button) => Job::Click(button),
                None => {
                    let (slot, context) = queue.views.remove(0);
                    Job::View(slot, context)
                }
            });
        }
    }
}

/// The window's end. Dropping it stops the plugin, also in the middle of a call.
pub(super) struct Worker(Arc<Mailbox>);

impl Worker {
    pub fn start(package: Package, replies: async_channel::Sender<Reply>) -> std::io::Result<Self> {
        let mailbox = Arc::<Mailbox>::default();
        let mine = mailbox.clone();
        thread::Builder::new()
            .name("gladterm-plugin".into())
            .spawn(move || {
                if let Err(e) = run(&package, &mine, &replies) {
                    // Leave out where in the interpreter it happened.
                    let text = e.to_string();
                    let text = text.split("\nstack traceback:").next().unwrap_or_default();
                    let text = text.chars().take(512).collect();
                    let _ = replies.send_blocking(Reply::Failed(text));
                }
            })?;
        Ok(Self(mailbox))
    }

    /// Ask for the view of a place. This replaces an older question.
    pub fn view(&self, slot: Slot, context: Context) {
        let mut queue = self.0.queue.lock().unwrap();
        match queue.views.iter_mut().find(|(other, _)| *other == slot) {
            Some((_, old)) => *old = context,
            None => queue.views.push((slot, context)),
        }
        self.0.changed.notify_one();
    }

    pub fn click(&self, button: String) {
        let mut queue = self.0.queue.lock().unwrap();
        if queue.clicks.len() < CLICKS {
            queue.clicks.push_back(button);
        }
        self.0.changed.notify_one();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // The thread looks at this with the lock held before it sleeps.
        let _queue = self.0.queue.lock();
        self.0.stopped.store(true, Ordering::Relaxed);
        self.0.changed.notify_one();
    }
}

/// The processor time of the last calls.
#[derive(Default)]
struct Budget(VecDeque<(Instant, Duration)>);

impl Budget {
    fn spend(&mut self, time: Duration, now: Instant) -> Result<()> {
        self.0.push_back((now, time));
        while self
            .0
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) >= WINDOW)
        {
            self.0.pop_front();
        }
        if self.0.iter().map(|(_, time)| *time).sum::<Duration>() >= BUDGET {
            return Err(Error::runtime(
                "Stopped after 1 second of processor time within 10 seconds",
            ));
        }
        Ok(())
    }
}

fn run(package: &Package, mailbox: &Mailbox, replies: &async_channel::Sender<Reply>) -> Result<()> {
    let mut budget = Budget::default();
    let start = busy();
    let file = open_file(&package.folder, "main.lua")?;
    let (script, env) = Script::read(file, "main.lua", "view", mailbox.stopped.clone())?;
    let on: Option<Function> = env
        .raw_get("on")
        .map_err(|_| Error::runtime("Define on as a function"))?;
    budget.spend(busy() - start, Instant::now())?;
    let mut files = Files {
        package,
        known: HashSet::new(),
        decoded: 0,
        icons: 0,
    };
    let mut last = None;
    while let Some(job) = mailbox.next(&mut last) {
        let start = busy();
        let reply = match job {
            Job::Click(id) => {
                let event = script.lua.create_table()?;
                event.raw_set("kind", "click")?;
                event.raw_set("id", id)?;
                if let Some(on) = &on {
                    script.run::<()>(on, event)?;
                }
                budget.spend(busy() - start, Instant::now())?;
                Reply::Clicked
            }
            Job::View(slot, context) => {
                let input = table(&script, slot.0, &context)?;
                let value = script.run(&script.entry, input)?;
                let tree = tree::read(value, &script.lua)?;
                budget.spend(busy() - start, Instant::now())?;
                if slot.0 == Place::Corner && tree.as_ref().is_some_and(|node| !node.passive()) {
                    return Err(Error::runtime("Use only images and text in corner"));
                }
                if on.is_none() && tree.as_ref().is_some_and(|tree| !tree.buttons().is_empty()) {
                    return Err(Error::runtime("Define on(event) for the buttons"));
                }
                let files = match &tree {
                    Some(tree) => files.load(tree).map_err(Error::runtime)?,
                    None => vec![],
                };
                Reply::View {
                    slot,
                    tree: tree.map(Arc::new),
                    files,
                }
            }
        };
        if replies.send_blocking(reply).is_err() {
            break;
        }
    }
    Ok(())
}

fn table(script: &Script, place: Place, context: &Context) -> Result<Table> {
    let table = script.lua.create_table()?;
    table.raw_set("place", place.name())?;
    table.raw_set("width", context.width)?;
    table.raw_set("height", context.height)?;
    table.raw_set("dark", context.dark)?;
    table.raw_set("language", context.language)?;
    table.raw_set("pane", context.pane)?;
    table.raw_set("session", context.session)?;
    table.raw_set("agent", context.agent.as_deref())?;
    table.raw_set("status", context.status)?;
    table.raw_set("certain", context.certain)?;
    table.raw_set("tool", context.tool)?;
    Ok(table)
}

struct Files<'a> {
    package: &'a Package,
    known: HashSet<SharedString>,
    decoded: u64,
    icons: u64,
}

impl Files<'_> {
    /// Read and decode the files that a tree uses for the first time.
    fn load(&mut self, tree: &Node) -> std::result::Result<Vec<(SharedString, Drawing)>, String> {
        let mut loaded = Vec::new();
        for file in tree.images() {
            if self.is_new(file)? {
                loaded.push((file.clone(), self.image(file)?));
            }
        }
        for file in tree.icons() {
            if self.is_new(file)? {
                loaded.push((file.clone(), self.icon(file)?));
            }
        }
        // The same file cannot be both, because one is an SVG and the other not.
        Ok(loaded)
    }

    fn is_new(&mut self, file: &SharedString) -> std::result::Result<bool, String> {
        if self.package.files.iter().any(|known| *known == **file) {
            Ok(self.known.insert(file.clone()))
        } else {
            Err(format!("The plugin has no file {file:?}"))
        }
    }

    fn image(&mut self, file: &str) -> std::result::Result<Drawing, String> {
        let bytes = read(&self.package.folder, file, MAX_FILE)?;
        let left = MAX_DECODED - self.decoded;
        let (mut frames, rounds) = frames(&bytes, left)
            .unwrap_or(Err(ImageFailure::Invalid))
            .map_err(|failure| match failure {
                ImageFailure::TooLarge => {
                    format!("{file}: The images of a plugin can take 16 MiB once decoded")
                }
                ImageFailure::Invalid => format!("{file}: Use a PNG, GIF, WebP or JPEG image"),
            })?;
        let size = |frame: &image::Frame| frame.buffer().as_raw().len() as u64;
        self.decoded += frames.iter().map(size).sum::<u64>();
        swap_channels(&mut frames);
        Ok(Drawing::Image {
            image: Arc::new(RenderImage::new(frames)),
            rounds,
        })
    }

    fn icon(&mut self, file: &str) -> std::result::Result<Drawing, String> {
        let bytes = read(&self.package.folder, file, MAX_ICON)?;
        if !std::str::from_utf8(&bytes).is_ok_and(is_safe) {
            return Err(format!("{file}: Use a simple SVG without images"));
        }
        // The window itself turns icons into pixels.
        self.icons += bytes.len() as u64;
        if self.icons > MAX_ICONS {
            return Err("The icons of a plugin can take 256 KiB".into());
        }
        let mut hash = DefaultHasher::new();
        bytes.hash(&mut hash);
        let name = format!("plugin/{:x}", hash.finish()).into();
        Ok(Drawing::Icon(name, bytes.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn context(status: &'static str) -> Context {
        Context {
            width: 200,
            height: 96,
            dark: true,
            language: "en",
            pane: Some(1),
            session: None,
            agent: None,
            status,
            certain: true,
            tool: None,
        }
    }

    fn here() -> Slot {
        (Place::Status, EntityId::from(1))
    }

    type File<'a> = (&'a str, &'a [u8]);

    struct Plugin {
        worker: Worker,
        replies: async_channel::Receiver<Reply>,
        _dir: tempfile::TempDir,
    }

    impl Plugin {
        fn start(source: &str, files: &[File]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join("main.lua"), source).unwrap();
            for (name, bytes) in files {
                fs::write(dir.path().join(name), bytes).unwrap();
            }
            let package = Package {
                folder: dir.path().into(),
                name: "Test".into(),
                version: "1".into(),
                places: vec![Place::Status],
                refresh: None,
                themes: vec![],
                files: files.iter().map(|(name, _)| (*name).into()).collect(),
            };
            let (sender, replies) = async_channel::unbounded();
            Self {
                worker: Worker::start(package, sender).unwrap(),
                replies,
                _dir: dir,
            }
        }

        fn reply(&self) -> Reply {
            self.replies.recv_blocking().unwrap()
        }

        fn error(&self) -> String {
            self.worker.view(here(), context("ready"));
            match self.reply() {
                Reply::Failed(error) => error,
                _ => panic!("It still runs"),
            }
        }
    }

    fn png(side: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let image = image::RgbaImage::new(side, side);
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn every_hostile_plugin_stops_with_a_reason() {
        let picture = "function view() return {kind='image', file='a.png', label='A'} end";
        let icon = "function view() return {kind='icon', file='a.svg'} end";
        let large = png(2049);
        let noise = vec![7; MAX_FILE as usize + 1];
        let linked = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><image href="/etc/passwd"/></svg>"#;
        let cases: &[(&str, &[File], &str)] = &[
            ("while true do end", &[], "execution limit"),
            (
                "function view() while true do end end",
                &[],
                "execution limit",
            ),
            (
                "function view() return string.rep('x', 1e9) end",
                &[],
                "memory",
            ),
            (
                "function view() local t = {} for i = 1, 1e9 do t[i] = {i} end end",
                &[],
                "memory",
            ),
            ("function view() return 3 end", &[], "node or nil"),
            (
                "function view() error('broken on purpose') end",
                &[],
                "broken on purpose",
            ),
            ("view = 3", &[], "Define function view"),
            ("on = 3 function view() end", &[], "Define on"),
            (
                "function view() return {kind='button', id='a', text='A'} end",
                &[],
                "on(event)",
            ),
            ("function view() return os.time() end", &[], "nil value"),
            (picture, &[], "no file"),
            (picture, &[("a.png", b"not an image")], "Use a PNG"),
            (picture, &[("a.png", &large)], "16 MiB"),
            (picture, &[("a.png", &noise)], "Shorten"),
            (icon, &[("a.svg", b"<svg")], "simple SVG"),
            (icon, &[("a.svg", linked)], "simple SVG"),
            (
                "function view() return {kind='icon', file='../a.svg'} end",
                &[],
                "no file",
            ),
        ];
        for (source, files, expected) in cases {
            let error = Plugin::start(source, files).error();
            assert!(error.contains(expected), "{source}: {error}");
        }
    }

    #[test]
    fn the_images_of_a_plugin_share_one_limit() {
        let image = png(1200);
        let source = "function view() return {kind='row', children={
            {kind='image', file='a.png', label='A'}, {kind='image', file='b.png', label='B'},
            {kind='image', file='c.png', label='C'}}} end";
        let files: Vec<_> = ["a.png", "b.png", "c.png"].map(|n| (n, &image[..])).into();
        assert!(Plugin::start(source, &files).error().contains("c.png"));
    }

    #[test]
    fn the_context_reaches_lua_and_files_come_once() {
        let plugin = Plugin::start(
            "function view(ctx)
                assert(ctx.tool == nil and ctx.certain and ctx.pane == 1)
                return {kind='column', children={
                    {kind='text', text=ctx.place .. ' ' .. ctx.status .. ' ' .. ctx.width},
                    {kind='image', file='a.png', label='A'}}}
            end",
            &[("a.png", &png(2))],
        );
        for (status, count) in [("ready", 1), ("working", 0)] {
            plugin.worker.view(here(), context(status));
            let Reply::View { slot, tree, files } = plugin.reply() else {
                panic!("No view");
            };
            assert_eq!((slot, files.len()), (here(), count));
            let text = format!("{:?}", tree.unwrap());
            assert!(text.contains(&format!("status {status} 200")), "{text}");
        }
    }

    #[test]
    fn only_the_newest_context_counts_and_calls_are_rare() {
        let plugin = Plugin::start(
            "calls = 0 function view(ctx) calls = calls + 1
            return {kind='text', text=calls .. ' ' .. ctx.status} end",
            &[],
        );
        let start = Instant::now();
        let mut last = String::new();
        let mut replies = 0;
        // Far more changes than calls.
        while start.elapsed() < Duration::from_millis(450) {
            for status in ["working", "ready"] {
                plugin.worker.view(here(), context(status));
            }
            thread::sleep(Duration::from_millis(2));
            while let Ok(Reply::View { tree, .. }) = plugin.replies.try_recv() {
                last = format!("{:?}", tree.unwrap());
                replies += 1;
            }
        }
        assert!((1..=6).contains(&replies), "{replies}");
        assert!(last.contains(&format!("{replies} ")), "{last}");
        // Without a question nothing runs.
        thread::sleep(PAUSE * 2);
        while plugin.replies.try_recv().is_ok() {}
        thread::sleep(PAUSE * 3);
        assert!(plugin.replies.is_empty());
    }

    #[test]
    fn corner_rejects_controls_inside_groups() {
        let plugin = Plugin::start(
            "function view(c) return {kind='row', children={{kind='copy', text=c.place}}} end",
            &[],
        );
        plugin
            .worker
            .view((Place::Corner, here().1), context("ready"));
        assert!(matches!(plugin.reply(), Reply::Failed(e) if e.contains("only images and text")));
    }

    #[test]
    fn a_click_runs_before_the_next_view() {
        let plugin = Plugin::start(
            "local n = 0
            function on(event) assert(event.kind == 'click' and event.id == 'more') n = n + 1 end
            function view() return {kind='button', id='more', text='Pressed ' .. n} end",
            &[],
        );
        plugin.worker.click("more".into());
        plugin.worker.view(here(), context("ready"));
        assert!(matches!(plugin.reply(), Reply::Clicked));
        let Reply::View { tree, .. } = plugin.reply() else {
            panic!("No view");
        };
        assert!(format!("{tree:?}").contains("Pressed 1"));
    }

    #[test]
    fn a_busy_plugin_uses_up_its_budget() {
        let mut budget = Budget::default();
        let start = Instant::now();
        let call = Duration::from_millis(90);
        for i in 0..11 {
            assert!(budget.spend(call, start + PAUSE * i).is_ok(), "{i}");
        }
        assert!(budget.spend(call, start + PAUSE * 11).is_err());
        // The same work spread over a longer time is fine.
        let mut budget = Budget::default();
        for i in 0..50 {
            assert!(
                budget
                    .spend(call, start + Duration::from_secs(1) * i)
                    .is_ok()
            );
        }
    }

    #[test]
    fn dropping_the_worker_ends_the_thread() {
        for source in [
            "function view() end",
            "function view() while true do end end",
        ] {
            let plugin = Plugin::start(source, &[]);
            plugin.worker.view(here(), context("ready"));
            drop(plugin.worker);
            // The channel closes with the thread.
            while plugin.replies.recv_blocking().is_ok() {}
        }
    }

    #[test]
    fn the_example_draws_every_state_in_every_place() {
        let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins");
        let package = super::super::open(&plugins, "blob").unwrap();
        let (sender, replies) = async_channel::unbounded();
        let worker = Worker::start(package.clone(), sender).unwrap();
        let mut files = 0;
        for place in package.places {
            for status in ["unknown", "ready", "working", "approval", "completed"] {
                let mut context = context(status);
                context.agent = Some("claude".into());
                context.tool = (status == "working").then_some("read");
                worker.view((place, EntityId::from(1)), context);
                match replies.recv_blocking().unwrap() {
                    Reply::View {
                        tree, files: new, ..
                    } => {
                        assert!(tree.is_some(), "{place:?} {status}");
                        files += new.len();
                    }
                    Reply::Failed(error) => panic!("{error}"),
                    Reply::Clicked => unreachable!(),
                }
            }
        }
        assert_eq!(files, 4);
    }
}
