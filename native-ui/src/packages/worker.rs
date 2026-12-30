//! One Lua state on one thread for each plugin that has been visible. It sleeps
//! between calls and keeps only the newest context of each place.
use super::{
    Package, Place,
    events::Event,
    open_file,
    program::{LINES, Message, Program},
    read,
    saved::{self, Saved},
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
    cell::RefCell,
    collections::{HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    num::NonZeroU32,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, Weak,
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
/// Other events that wait for it.
const NEWS: usize = 32;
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
        /// The pane and session that the tree is about.
        about: (Option<u64>, Option<u64>),
        tree: Option<Arc<Node>>,
        /// Those that no earlier tree used.
        files: Vec<(SharedString, Drawing)>,
    },
    /// `on` ran, so every view can differ now.
    Heard,
    /// The thread has ended.
    Failed(String),
}

enum Job {
    View(Slot, Context),
    Event(Event),
    Messages(VecDeque<Message>),
}

#[derive(Default)]
struct Queue {
    views: Vec<(Slot, Context)>,
    /// What the user did, and the results of that.
    clicks: VecDeque<Event>,
    /// Commands whose results come later.
    orders: usize,
    news: VecDeque<Event>,
    /// What its own program wrote.
    messages: VecDeque<Message>,
    /// The last of these was one of `messages`.
    talked: bool,
    /// The last job was one of `news` or `messages`. A view goes next, so that a flood of
    /// them cannot stop the drawing.
    heard: bool,
}

#[derive(Default)]
struct Mailbox {
    queue: Mutex<Queue>,
    changed: Condvar,
    /// Its program can go on writing.
    room: Condvar,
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
            if queue.views.is_empty()
                && queue.clicks.is_empty()
                && queue.news.is_empty()
                && queue.messages.is_empty()
            {
                queue = self.changed.wait(queue).unwrap();
                continue;
            }
            let pause = last.map_or(Duration::ZERO, |last| PAUSE.saturating_sub(last.elapsed()));
            if !pause.is_zero() {
                queue = self.changed.wait_timeout(queue, pause).unwrap().0;
                continue;
            }
            *last = Some(Instant::now());
            if let Some(event) = queue.clicks.pop_front() {
                return Some(Job::Event(event));
            }
            let turn = queue.views.is_empty() || !queue.heard;
            // Neither of them can hold up the other.
            if turn && !queue.messages.is_empty() && (queue.news.is_empty() || !queue.talked) {
                (queue.heard, queue.talked) = (true, true);
                self.room.notify_one();
                return Some(Job::Messages(std::mem::take(&mut queue.messages)));
            }
            if turn && let Some(event) = queue.news.pop_front() {
                (queue.heard, queue.talked) = (true, false);
                return Some(Job::Event(event));
            }
            queue.heard = false;
            let (slot, context) = queue.views.remove(0);
            return Some(Job::View(slot, context));
        }
    }

    /// Wait until the plugin has room for this. Returns whether it still runs.
    fn deliver(&self, message: Message) -> bool {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if self.stopped.load(Ordering::Relaxed) {
                return false;
            }
            if queue.messages.len() < LINES {
                break;
            }
            queue = self.room.wait(queue).unwrap();
        }
        queue.messages.push_back(message);
        self.changed.notify_one();
        true
    }

    fn stop(&self) {
        // Its threads look at this with the lock held before they sleep.
        let _queue = self.queue.lock();
        self.stopped.store(true, Ordering::Relaxed);
        self.changed.notify_one();
        self.room.notify_one();
    }
}

/// The window's end. Dropping it stops the plugin, also in the middle of a call.
pub(super) struct Worker(Arc<Mailbox>);

impl Worker {
    /// `allowed` is the copy whose program may run.
    pub fn start(
        package: Package,
        allowed: Option<String>,
        replies: async_channel::Sender<Reply>,
    ) -> std::io::Result<Self> {
        let mailbox = Arc::<Mailbox>::default();
        let mine = mailbox.clone();
        thread::Builder::new()
            .name("gladterm-plugin".into())
            .spawn(move || {
                let result = run(&package, allowed.as_deref(), &mine, &replies);
                mine.stop();
                if let Err(e) = result {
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

    /// Forget the question for a place that nobody sees. Returns whether it
    /// still waited.
    pub fn withdraw(&self, slot: Slot) -> bool {
        let mut queue = self.0.queue.lock().unwrap();
        let before = queue.views.len();
        queue.views.retain(|(other, _)| *other != slot);
        queue.views.len() < before
    }

    pub fn click(&self, button: &str) {
        let mut queue = self.0.queue.lock().unwrap();
        if queue.clicks.len() < CLICKS {
            queue.clicks.push_back(Event::click(button));
        }
        self.0.changed.notify_one();
    }

    /// Something happened. Only the newest of a kind counts for each session.
    pub fn hear(&self, event: Event) {
        let mut queue = self.0.queue.lock().unwrap();
        queue.news.retain(|old| !event.replaces(old));
        if queue.news.len() == NEWS {
            queue.news.pop_front();
        }
        queue.news.push_back(event);
        self.0.changed.notify_one();
    }

    /// Room for the result of one more command, unless too many run or their
    /// results still wait.
    pub fn answers(&self) -> Option<Answers> {
        let mut queue = self.0.queue.lock().unwrap();
        if queue.orders + queue.clicks.len() >= CLICKS {
            return None;
        }
        queue.orders += 1;
        Some(Answers(Arc::downgrade(&self.0)))
    }
}

/// Where the result of a command goes. A plugin that stopped or was read again
/// meanwhile does not get it.
pub(super) struct Answers(Weak<Mailbox>);

impl Answers {
    pub fn send(self, result: Event) {
        if let Some(mailbox) = self.0.upgrade() {
            mailbox.queue.lock().unwrap().clicks.push_back(result);
            mailbox.changed.notify_one();
        }
    }
}

impl Drop for Answers {
    fn drop(&mut self) {
        if let Some(mailbox) = self.0.upgrade() {
            mailbox.queue.lock().unwrap().orders -= 1;
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.0.stop();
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

fn run(
    package: &Package,
    allowed: Option<&str>,
    mailbox: &Arc<Mailbox>,
    replies: &async_channel::Sender<Reply>,
) -> Result<()> {
    let mut budget = Budget::default();
    let start = busy();
    let file = open_file(&package.folder, "main.lua")?;
    let (script, env) = Script::read(file, "main.lua", "view", mailbox.stopped.clone())?;
    let on: Option<Function> = env
        .raw_get("on")
        .map_err(|_| Error::runtime("Define on as a function"))?;
    if on.is_none() && !package.events.is_empty() {
        return Err(Error::runtime("Define on(event) for the events"));
    }
    if on.is_none() && !package.program.is_empty() {
        return Err(Error::runtime("Define on(event) for the program"));
    }
    let id = package.folder.file_name().and_then(|name| name.to_str());
    let saved = Saved::open(saved::path(id.unwrap_or_default())?);
    env.raw_set("saved", saved.table(&script.lua)?)?;
    // The last owner of this is Lua, so the program ends with it.
    let program = Rc::new(RefCell::new(None));
    if let Some(allowed) = allowed.filter(|_| !package.program.is_empty()) {
        let inbox = mailbox.clone();
        let deliver = move |message| inbox.deliver(message);
        let started = Program::start(package, allowed, &mailbox.stopped, deliver);
        program.replace(Some(started.map_err(Error::runtime)?));
        let running = program.clone();
        let send = script.lua.create_function(move |_, message: mlua::Value| {
            running
                .borrow()
                .as_ref()
                .map_or(Ok(false), |program: &Program| program.send(&message))
        })?;
        let table = script.lua.create_table()?;
        table.raw_set("send", send)?;
        env.raw_set("program", table)?;
    }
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
            Job::Event(event) => {
                if let Some(on) = &on {
                    script.run::<()>(on, event.table(&script.lua)?)?;
                }
                budget.spend(busy() - start, Instant::now())?;
                Reply::Heard
            }
            Job::Messages(messages) => {
                for message in messages {
                    match message {
                        Message::Line(data) => {
                            if let Some(on) = &on {
                                let event = Event::program(data).table(&script.lua)?;
                                script.run::<()>(on, event)?;
                            }
                        }
                        Message::End(reason) => {
                            if let Some(program) = program.take() {
                                program.end(reason).map_err(Error::runtime)?;
                            }
                        }
                    }
                }
                budget.spend(busy() - start, Instant::now())?;
                Reply::Heard
            }
            Job::View(slot, context) => {
                let input = table(&script, slot.0, &context)?;
                let value = script.run(&script.entry, input)?;
                let tree = tree::read(value, &script.lua, context.pane)?;
                budget.spend(busy() - start, Instant::now())?;
                // Clicks in these reach what is behind them.
                if matches!(slot.0, Place::Corner | Place::TabContent)
                    && tree.as_ref().is_some_and(|node| !node.passive())
                {
                    return Err(Error::runtime(format!(
                        "Use only images and text in {}",
                        slot.0.name()
                    )));
                }
                let most = usize::from(slot.0.part().is_some());
                if tree.as_ref().is_some_and(|node| node.originals() > most) {
                    return Err(Error::runtime(
                        "Use original once, and only in a part that the plugin replaces",
                    ));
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
                    about: (context.pane, context.session),
                    tree: tree.map(Arc::new),
                    files,
                }
            }
        };
        saved.write()?;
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
    #[cfg(unix)]
    use crate::packages::installer;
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
                replaces: vec![],
                program: vec![],
                shown: None,
                refresh: None,
                themes: vec![],
                events: vec![],
                files: files.iter().map(|(name, _)| (*name).into()).collect(),
            };
            let (sender, replies) = async_channel::unbounded();
            Self {
                worker: Worker::start(package, None, sender).unwrap(),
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
            let Reply::View {
                slot, tree, files, ..
            } = plugin.reply()
            else {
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
        thread::sleep(PAUSE * 10);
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
        plugin.worker.click("more");
        plugin.worker.view(here(), context("ready"));
        assert!(matches!(plugin.reply(), Reply::Heard));
        let Reply::View { tree, .. } = plugin.reply() else {
            panic!("No view");
        };
        assert!(format!("{tree:?}").contains("Pressed 1"));
    }

    /// What `on` gets, as text.
    const LISTENER: &str = "
        local last = 'nothing'
        function on(event)
            local names = {}
            for name in pairs(event) do names[#names + 1] = name end
            table.sort(names)
            last = ''
            for _, name in ipairs(names) do
                local value = event[name]
                if type(value) == 'table' then value = 'text=' .. value.text end
                last = last .. name .. '=' .. tostring(value) .. ' '
            end
        end
        function view() return {kind='text', text=last} end";

    impl Plugin {
        /// The text of the next view.
        fn text(&self) -> String {
            self.worker.view(here(), context("ready"));
            loop {
                match self.reply() {
                    Reply::View { tree, .. } => match tree.as_deref() {
                        Some(Node::Text { text, .. }) => return text.trim_end().to_owned(),
                        other => panic!("{other:?}"),
                    },
                    Reply::Heard => {}
                    Reply::Failed(error) => panic!("{error}"),
                }
            }
        }
    }

    #[test]
    fn results_and_changes_reach_lua() {
        let plugin = Plugin::start(LISTENER, &[]);
        let answers = || plugin.worker.answers().unwrap();
        let late = answers();
        let output = serde_json::json!({"text":"done", "first":null});
        answers().send(Event::result(Some("read"), "terminal read", Ok(output)));
        assert_eq!(
            plugin.text(),
            "command=terminal read id=read kind=result ok=true value=text=done"
        );
        let refused = gladterm_control::commands::Failure::denied("The user denied this.");
        answers().send(Event::result(None, "tab close", Err(refused)));
        assert_eq!(
            plugin.text(),
            "command=tab close error=The user denied this. kind=result ok=false"
        );
        plugin.worker.hear(Event::focused(4, Some(6)));
        assert_eq!(plugin.text(), "kind=pane.focused pane=4 session=6");
        plugin.worker.hear(Event::theme(true));
        assert_eq!(plugin.text(), "dark=true kind=theme.changed");
        // A plugin that was read again gets no result of the old one.
        drop(plugin.worker);
        late.send(Event::click("late"));
    }

    #[test]
    fn commands_that_run_or_wait_have_a_limit() {
        let mailbox = Arc::<Mailbox>::default();
        let worker = Worker(mailbox.clone());
        let mut running: Vec<_> = (0..CLICKS).map(|_| worker.answers().unwrap()).collect();
        assert!(worker.answers().is_none());
        // A result that waits for the plugin still takes the room.
        running.pop().unwrap().send(Event::click("a"));
        assert!(worker.answers().is_none());
        assert!(mailbox.next(&mut None).is_some());
        // So does a command until it ends, also without a result.
        running.push(worker.answers().unwrap());
        assert!(worker.answers().is_none());
        running.clear();
        assert!(worker.answers().is_some());
        assert_eq!(mailbox.queue.lock().unwrap().orders, 0);
    }

    #[test]
    fn a_tool_of_the_agent_reaches_lua() {
        use crate::worker::calls::kind;
        let plugin = Plugin::start(LISTENER, &[]);
        let mut old = context("working");
        (old.session, old.agent) = (Some(5), Some("claude".into()));
        assert_eq!(Event::tool(None, &old), None);
        let mut new = old.clone();
        new.tool = Some(kind("Bash", None).word());
        plugin.worker.hear(Event::tool(Some(&old), &new).unwrap());
        assert_eq!(
            plugin.text(),
            "agent=claude kind=agent.tool pane=1 session=5 tool=command"
        );
        assert_eq!(Event::tool(Some(&new), &new), None);
        plugin.worker.hear(Event::tool(Some(&new), &old).unwrap());
        assert_eq!(
            plugin.text(),
            "agent=claude kind=agent.tool pane=1 session=5"
        );
        // The dock turned to another agent, whose tool did not end.
        let mut other = old.clone();
        other.session = Some(6);
        assert_eq!(Event::tool(Some(&new), &other), None);
    }

    /// The lines are those of `src/commands/events.rs`.
    #[cfg(unix)]
    #[test]
    fn changes_of_the_service_reach_lua() {
        use std::io::{BufRead, BufReader, Write};
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("control");
        let listener = gladterm_control::UnixListener::bind(&path).unwrap();
        let service = thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            assert_eq!(line.trim_end(), r#"{"op":"changes"}"#);
            for line in [
                r#"{"instance":"a"}"#,
                r#"{"agent":"codex","name":"agent.status","notice":null,"previous":"working","session":4,"status":"ready","time":1.5}"#,
                r#"{"directory":"/secret","name":"session.directory","session":4,"time":1.5}"#,
                r#"{"exit_code":3,"name":"command.finished","session":4,"time":1.5}"#,
            ] {
                writeln!(client, "{line}").unwrap();
            }
        });
        let (send, events) = async_channel::bounded(8);
        let (first, second) = async_io::block_on(futures_lite::future::or(
            async {
                super::super::events::follow(path.to_str().unwrap().into(), true, send).await;
                unreachable!()
            },
            async { (events.recv().await.unwrap(), events.recv().await.unwrap()) },
        ));
        service.join().unwrap();
        let plugin = Plugin::start(LISTENER, &[]);
        plugin.worker.hear(first);
        assert_eq!(
            plugin.text(),
            "agent=codex kind=agent.status previous=working session=4 status=ready"
        );
        plugin.worker.hear(second);
        assert_eq!(plugin.text(), "exit_code=3 kind=command.finished session=4");
    }

    #[test]
    fn a_flood_of_events_leaves_room_for_views_and_clicks() {
        let mailbox = Arc::<Mailbox>::default();
        let worker = Worker(mailbox.clone());
        for session in 0..100 {
            worker.hear(Event::focused(1, Some(session)));
            worker.hear(Event::focused(2, Some(session)));
        }
        worker.view(here(), context("ready"));
        worker.click("a");
        let next = || mailbox.next(&mut None).unwrap();
        assert!(matches!(next(), Job::Event(e) if e == Event::click("a")));
        // Of each session only the newest, and of those the last ones.
        assert!(matches!(next(), Job::Event(e) if e == Event::focused(2, Some(68))));
        assert!(matches!(next(), Job::View(..)));
        for session in 69..100 {
            assert!(matches!(next(), Job::Event(e) if e == Event::focused(2, Some(session))));
        }
        assert!(mailbox.queue.lock().unwrap().news.is_empty());
    }

    #[test]
    fn nothing_waits_for_a_place_that_is_out_of_sight() {
        let mailbox = Arc::<Mailbox>::default();
        let worker = Worker(mailbox.clone());
        let slot = |i| (Place::Tab, EntityId::from(i));
        // The user runs through fifty tabs.
        for i in 0..50 {
            worker.view(slot(i), context("ready"));
            assert!(i == 0 || worker.withdraw(slot(i - 1)));
        }
        assert!(!worker.withdraw(slot(3)));
        let next = mailbox.next(&mut None).unwrap();
        assert!(matches!(next, Job::View(shown, _) if shown == slot(49)));
        assert!(mailbox.queue.lock().unwrap().views.is_empty());
    }

    #[test]
    fn subscribed_events_need_a_function() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("main.lua"), "function view() end").unwrap();
        let package = Package {
            folder: dir.path().into(),
            name: "Test".into(),
            version: "1".into(),
            places: vec![Place::Status],
            replaces: vec![],
            program: vec![],
            shown: None,
            refresh: None,
            themes: vec![],
            events: vec![crate::packages::events::Kind::ThemeChanged],
            files: vec![],
        };
        let (sender, replies) = async_channel::unbounded();
        let _worker = Worker::start(package, None, sender).unwrap();
        let reply = replies.recv_blocking().unwrap();
        assert!(matches!(reply, Reply::Failed(e) if e.contains("for the events")));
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
        let worker = Worker::start(package.clone(), None, sender).unwrap();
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
                    Reply::Heard => unreachable!(),
                }
            }
        }
        assert_eq!(files, 4);
    }

    /// A plugin whose program is this shell script.
    #[cfg(unix)]
    fn with_program(script: &str, lua: &str, allow: bool) -> Plugin {
        let mut plugin = Plugin::start("function view() end", &[]);
        let folder = plugin.folder();
        fs::create_dir(&folder).unwrap();
        let manifest = "id = 'test'\nname = 'Test'\nversion = '1'\napi = 0
            places = ['status']\nprogram = ['sh', 'run.sh']";
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        fs::write(folder.join("main.lua"), lua).unwrap();
        fs::write(folder.join("run.sh"), script).unwrap();
        let (package, copy) = installer::inspected(plugin._dir.path(), "test").unwrap();
        let allowed = allow.then(|| installer::digest(&copy));
        let (sender, replies) = async_channel::unbounded();
        plugin.worker = Worker::start(package, allowed, sender).unwrap();
        plugin.replies = replies;
        plugin
    }

    /// Draws how many messages came and the last one.
    #[cfg(unix)]
    const ECHO: &str = "local n, last = 0, 'none'
        function on(event) n = n + 1 last = event.data.text end
        function view()
            local sent = program and program.send({text = 'hello'})
            return {kind = 'text', text = n .. ' ' .. last .. ' ' .. tostring(sent)}
        end";

    #[cfg(unix)]
    impl Plugin {
        fn folder(&self) -> std::path::PathBuf {
            self._dir.path().join("test")
        }

        /// What it draws now.
        fn drawn(&self) -> std::result::Result<String, String> {
            self.worker.view(here(), context("ready"));
            loop {
                match self.reply() {
                    Reply::View { tree, .. } => match tree.as_deref() {
                        Some(Node::Text { text, .. }) => return Ok(text.to_string()),
                        _ => panic!("no text"),
                    },
                    Reply::Heard => {}
                    Reply::Failed(error) => return Err(error),
                }
            }
        }

        fn until(&self, wanted: impl Fn(&std::result::Result<String, String>) -> bool) {
            let start = Instant::now();
            loop {
                let text = self.drawn();
                if wanted(&text) {
                    return;
                }
                assert!(
                    text.is_ok() && start.elapsed() < Duration::from_secs(20),
                    "{text:?}"
                );
            }
        }
    }

    #[cfg(unix)]
    fn runs(pid: &str) -> bool {
        let status = std::process::Command::new("kill")
            .args(["-0", pid])
            .output();
        status.unwrap().status.success()
    }

    #[cfg(unix)]
    #[test]
    fn a_program_runs_only_if_its_very_files_are_allowed() {
        let script = "touch started; exec cat";
        let plugin = with_program(script, ECHO, false);
        assert_eq!(plugin.drawn().unwrap(), "0 none nil");
        thread::sleep(Duration::from_millis(200));
        assert!(!plugin.folder().join("started").exists());

        let plugin = with_program(script, ECHO, true);
        assert_eq!(plugin.drawn().unwrap(), "0 none true");
        plugin.until(|text| text.as_ref().is_ok_and(|text| text.ends_with("hello true")));

        let folder = plugin.folder();
        let (package, copy) = installer::inspected(plugin._dir.path(), "test").unwrap();
        // Python would import this, and the plugin was read before it came.
        fs::write(folder.join("json.py"), "").unwrap();
        let (sender, replies) = async_channel::unbounded();
        let _worker = Worker::start(package, Some(installer::digest(&copy)), sender).unwrap();
        let failed = replies.recv_blocking().unwrap();
        assert!(matches!(failed, Reply::Failed(e) if e.contains("files changed")));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_ends_with_its_plugin_and_never_starts_again() {
        // It ignores polite signals and the end of its input, like its child.
        let script = "trap '' TERM HUP INT; sleep 60 & echo $! > child
            echo $$ > parent; while :; do sleep 1; done";
        let plugin = with_program(script, ECHO, true);
        plugin.until(|_| plugin.folder().join("parent").exists());
        let pid = |name| fs::read_to_string(plugin.folder().join(name)).unwrap();
        let pids = [pid("parent"), pid("child")].map(|pid| pid.trim().to_owned());
        assert!(pids.iter().all(|pid| runs(pid)));
        drop(plugin.worker);
        let start = Instant::now();
        while pids.iter().any(|pid| runs(pid)) {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(20));
        }

        // A good end is no failure, and nothing starts it again.
        let plugin = with_program("echo x >> starts", ECHO, true);
        plugin.until(|text| text.as_ref().is_ok_and(|text| text.ends_with("false")));
        thread::sleep(Duration::from_millis(300));
        assert!(plugin.drawn().is_ok());
        let starts = fs::read_to_string(plugin.folder().join("starts")).unwrap();
        assert_eq!(starts, "x\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_that_stopped_starts_no_program() {
        let plugin = with_program("touch started", ECHO, false);
        let (package, copy) = installer::inspected(plugin._dir.path(), "test").unwrap();
        let copy = installer::digest(&copy);
        let started = Program::start(&package, &copy, &AtomicBool::new(true), |_| true);
        assert!(started.is_err_and(|e| e.contains("stopped")));
    }

    #[cfg(unix)]
    #[test]
    fn a_hostile_program_only_stops_its_plugin() {
        for (script, error) in [
            ("echo 'it broke' >&2; exit 3", "exit status: 3. it broke"),
            // Its child keeps the output open.
            ("sleep 60 & exit 5", "exit status: 5"),
            ("echo no", "has to be JSON"),
            ("yes | tr -d '\\n'", "64 KiB"),
            ("exec >&-; sleep 60", "closed its output"),
            (
                "yes | head -c 9000000 >&2; echo done >&2; exit 4",
                "exit status: 4. done",
            ),
        ] {
            let plugin = with_program(script, ECHO, true);
            plugin.until(|text| text.as_ref().is_err_and(|text| text.contains(error)));
        }
        // Too many messages wait on their side, and ours are refused.
        let flood = "while :; do echo '{\"text\":\"flood\"}'; done";
        let long = ECHO.replace("'hello'", "string.rep('a', 60000)");
        let plugin = with_program(flood, &long, true);
        plugin.until(|text| text.as_ref().is_ok_and(|text| text.contains("flood")));
        plugin.until(|text| text.as_ref().is_ok_and(|text| text.ends_with("false")));
        let queue = plugin.worker.0.queue.lock().unwrap();
        assert!(queue.messages.len() <= LINES);
    }
}
