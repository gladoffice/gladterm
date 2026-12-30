//! Recognize coding agents and follow their state on screen when they send no
//! events. This runs only while somebody asks for the overview. The result is
//! for display. It never permits, sends or answers anything.
use crate::{
    overview::State,
    rules::{Look, Origin, Rule, Rules},
    session::{Foreground, Session},
    startup::config_dir,
};
use std::{
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, Weak},
    thread,
    time::{Duration, Instant, SystemTime},
};
use tokio::time::sleep;

/// A screen that keeps changing is read again after this time.
const INTERVAL: Duration = Duration::from_secs(1);

#[derive(PartialEq, Debug)]
pub struct Agent {
    /// The name the desktop has a logo for.
    pub name: &'static str,
    /// The ID in rule files, also the name of our own and the user's file.
    pub id: &'static str,
    file: &'static str,
    programs: &'static [&'static str],
    rules: Option<&'static str>,
}

macro_rules! agents {
    ($($name:literal $id:literal $file:literal [$($program:literal),*])+) => {
        pub const AGENTS: &[Agent] = &[$(Agent {
            name: $name,
            id: $id,
            file: $file,
            programs: &[$($program),*],
            rules: Some(include_str!(concat!("../vendor/herdr/", $file, ".toml"))),
        }),+];
    };
}

// Agents with screen rules: name, rule ID, file in vendor/herdr and other names
// of the program.
agents! {
    "agy" "agy" "antigravity" ["antigravity", "antigravity-cli"]
    "amp" "amp" "amp" ["amp-local"]
    "claude" "claude" "claude" ["claude-code"]
    "cline" "cline" "cline" [".cline"]
    "codex" "codex" "codex" []
    "copilot" "copilot" "github-copilot" ["github-copilot", "ghcs"]
    "cursor-agent" "cursor" "cursor" []
    "devin" "devin" "devin" ["devin-cli"]
    "droid" "droid" "droid" []
    "gemini" "gemini" "gemini" []
    "grok" "grok" "grok" ["grok-build"]
    "hermes" "hermes" "hermes" ["hermes-agent"]
    "kilo" "kilo" "kilo" ["kilo-code"]
    "kimi" "kimi" "kimi" ["kimi-code"]
    "kiro-cli" "kiro" "kiro" ["kiro"]
    "letta" "letta" "letta" ["letta-code"]
    "maki" "maki" "maki" []
    "muse" "muse" "muse" ["muse-code", "muse-cli", "muse-bin"]
    "opencode" "opencode" "opencode" ["opencode2", "open-code"]
    "pi" "pi" "pi" []
    "qodercli" "qodercli" "qodercli" ["qoderclicn", "qoder", "qodercn"]
    "qwen" "qwen" "qwen" ["qwen-code"]
}

/// Our additions to the upstream rules, by rule ID.
const ADDITIONS: &[(&str, &str)] = &[
    ("agy", include_str!("rules/agy.toml")),
    ("cline", include_str!("rules/cline.toml")),
    ("codex", include_str!("rules/codex.toml")),
    ("gemini", include_str!("rules/gemini.toml")),
    ("kilo", include_str!("rules/kilo.toml")),
    ("letta", include_str!("rules/letta.toml")),
];

const fn plain(name: &'static str, programs: &'static [&'static str]) -> Agent {
    Agent {
        name,
        id: name,
        file: "",
        programs,
        rules: None,
    }
}

/// Agents of the New menu without screen rules, with the names of their
/// terminal programs. Without one, only a path below proves the agent.
const OTHERS: &[Agent] = &[
    plain("auggie", &["auggie"]),
    plain("autohand", &["autohand", "autohand-code"]),
    plain("bob", &[]),
    plain("code-acp", &[]),
    plain("codebuddy", &["codebuddy", "codebuddy-code"]),
    plain("cortex", &[]),
    plain("crow-cli", &["crow-cli", "crow-agent"]),
    plain("deepagents-acp", &["deepagents-code"]),
    plain("dimcode", &["dimcode"]),
    plain("dirac", &[]),
    plain("dsh", &[]),
    plain("duo-linux-x64", &["duo-linux-x64"]),
    plain("fast-agent-acp", &["fast-agent", "fast-agent-mcp"]),
    plain("freehand", &["freehand"]),
    plain("goose", &[]),
    plain("junie", &["junie"]),
    plain("kimchi", &["kimchi"]),
    plain("minion-code", &["minion-code"]),
    plain("nova", &[]),
    plain("pool-linux-amd64", &["pool-linux-amd64"]),
    plain("sigit-linux-amd64", &["sigit", "sigit-linux-amd64"]),
    plain("stakpak", &["stakpak"]),
    plain("vibe-acp", &[]),
    plain("vtcode", &["vtcode"]),
];

/// Scripts whose name is unclear or shared with other programs: the command,
/// the end of the path it links to and the agent.
const SCRIPTS: &[(&str, &str, &str)] = &[
    ("ah", "/autohand-cli/dist/index.js", "autohand"),
    ("bob", "/@ibm/bob/dist/bob.js", "bob"),
    (
        "cbc",
        "/@tencent-ai/codebuddy-code/bin/codebuddy",
        "codebuddy",
    ),
    (
        "compass",
        "/@compass-ai/nova/scripts/bin-wrapper.mjs",
        "nova",
    ),
    ("dcode", "/deepagents-code/bin/dcode", "deepagents-acp"),
    (
        "deepagents",
        "/deepagents-cli/dist/cli.js",
        "deepagents-acp",
    ),
    ("dim", "/dimcode/bin/dim.mjs", "dimcode"),
    ("dirac", "/dirac-cli/dist/cli.mjs", "dirac"),
    ("dsh", "/@deepseek-ai/dsh/lib/bin.js", "dsh"),
    (
        "duo",
        "/@gitlab/duo-cli/dist/version-guard.cjs",
        "duo-linux-x64",
    ),
    ("kimi", "/@moonshot-ai/kimi-code/dist/main.mjs", "kimi"),
    ("mcode", "/@minimax-ai/code/cli.js", "code-acp"),
    ("mcode", "/minion-code/bin/mcode", "minion-code"),
    ("nova", "/@compass-ai/nova/scripts/bin-wrapper.mjs", "nova"),
    (
        "pi",
        "/@earendil-works/pi-coding-agent/dist/bundle/cli.js",
        "pi",
    ),
    ("pi", "/@earendil-works/pi-coding-agent/dist/cli.js", "pi"),
    ("qwen", "/@qwen-code/qwen-code/cli-entry.js", "qwen"),
    ("qwen", "/@qwen-code/qwen-code/dist/index.js", "qwen"),
    ("vibe", "/mistral-vibe/bin/vibe", "vibe-acp"),
];

/// Native programs with a shared name: the name, which is also the agent, and
/// a folder that only its own installer uses.
const FOLDERS: &[(&str, &str)] = &[
    ("cortex", "/.local/share/cortex/"),
    ("goose", "/Cellar/block-goose-cli/"),
];

fn agent(name: &str) -> Option<&'static Agent> {
    AGENTS.iter().chain(OTHERS).find(|agent| agent.name == name)
}

/// Whether this agent is only known by name.
pub fn without_rules(name: &str) -> bool {
    OTHERS.iter().any(|agent| agent.name == name)
}

fn named(program: &str) -> Option<&'static Agent> {
    let program = program
        .trim_end_matches(".js")
        .trim_end_matches(".mjs")
        .trim_end_matches(".cjs");
    // Some installers link to a versioned file such as grok-1.0.34.
    let matches = |name: &str| {
        program.strip_prefix(name).is_some_and(|rest| {
            rest.is_empty()
                || rest
                    .strip_prefix('-')
                    .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        })
    };
    AGENTS
        .iter()
        .find(|agent| matches(agent.name) || agent.programs.iter().any(|name| matches(name)))
        .or_else(|| {
            OTHERS
                .iter()
                .find(|agent| agent.programs.iter().any(|name| matches(name)))
        })
}

fn script(path: &str, link: impl FnOnce(&str) -> Option<&'static Agent>) -> Option<&'static Agent> {
    #[cfg(windows)]
    let path = &path.replace('\\', "/");
    let command = basename(path);
    named(command).or_else(|| packaged(path)).or_else(|| {
        // Package managers link the command to the script. Follow the link only
        // for a command in the table.
        let linked = path.starts_with('/') && SCRIPTS.iter().any(|(name, ..)| *name == command);
        linked.then(|| link(path))?
    })
}

fn packaged(path: &str) -> Option<&'static Agent> {
    // Cursor has a folder for each version. Its command is also called agent.
    if path.contains("/cursor-agent/versions/") {
        return agent("cursor-agent");
    }
    let (.., name) = SCRIPTS.iter().find(|(_, end, _)| path.ends_with(end))?;
    agent(name)
}

/// The agent that these arguments start, for a process that hides its file from
/// us. Cursor does that soon after its start, but anybody can read its arguments.
pub fn hidden(arguments: &[Vec<u8>]) -> Option<&'static str> {
    let mut arguments = arguments
        .iter()
        .map(|arg| std::str::from_utf8(arg).unwrap_or_default());
    let agent = named(basename(arguments.next()?))
        .or_else(|| packaged(arguments.find(|arg| !arg.starts_with('-'))?))?;
    Some(agent.name)
}

/// The agent whose script this link leads to. It can wait for a dead mount.
pub fn follow(link: &str) -> Option<&'static Agent> {
    packaged(fs::canonicalize(link).ok()?.to_str()?)
}

#[cfg(unix)]
fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(windows)]
fn basename(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Whether a new terminal gets a token for OSC 7577. Codex hides its program,
/// folder and files from us as soon as it finds one, which breaks Chat. So no
/// shell gets a token either, because somebody can start Codex in it.
pub fn may_report(argv: &[String]) -> bool {
    // The + menu starts agents through our own program.
    let program = match argv {
        [_, flag, program, ..] if flag == "--internal-agent" => program,
        [program, ..] => program,
        [] => return false,
    };
    named(basename(program)).is_some_and(|agent| agent.id != "codex")
}

/// Recognize an agent by its executable, or by the script that Node.js, Bun,
/// Python or a shell runs. The arguments never leave this function, except the
/// path of a script that `link` has to `follow`.
pub fn identify(
    program: &str,
    arguments: impl FnOnce() -> Option<Vec<Vec<u8>>>,
    executable: impl FnOnce() -> Option<PathBuf>,
    link: impl FnOnce(&str) -> Option<&'static Agent>,
) -> Option<&'static Agent> {
    if let Some(agent) = named(program) {
        return Some(agent);
    }
    if let Some((name, folder)) = FOLDERS.iter().find(|(name, _)| *name == program) {
        return executable()?
            .to_str()?
            .contains(folder)
            .then(|| agent(name))?;
    }
    // The Python of Homebrew and python.org is an application bundle on macOS.
    let python = program.starts_with("python") || program == "Python";
    let shell = matches!(program, "sh" | "dash" | "bash" | "zsh");
    if !python && !shell && !matches!(program, "node" | "nodejs" | "bun") {
        return None;
    }
    let arguments = arguments()?;
    let mut arguments = arguments
        .iter()
        .map(|arg| std::str::from_utf8(arg).unwrap_or_default());
    // Wrappers can start Node.js under the name of the agent.
    if let Some(agent) = named(basename(arguments.next()?)) {
        return Some(agent);
    }
    while let Some(argument) = arguments.next() {
        let script = match argument {
            "--" => arguments.next()?,
            // The installer of Hermes starts it with a short program.
            "-c" if python => {
                return arguments
                    .next()?
                    .contains("from hermes_cli.main import main")
                    .then(|| named("hermes"))?;
            }
            "-c" | "-e" | "-p" | "-m" | "--eval" | "--print" => return None,
            "-r"
            | "--require"
            | "--loader"
            | "--import"
            | "--experimental-loader"
            | "--inspect-port"
            | "--rcfile"
            | "-W"
            | "-X"
            | "-o" => {
                arguments.next();
                continue;
            }
            // Shells take commands after joined options such as -lc too.
            option
                if shell
                    && option
                        .strip_prefix('-')
                        .is_some_and(|flags| !flags.starts_with('-') && flags.contains('c')) =>
            {
                return None;
            }
            option if option.starts_with('-') => continue,
            script => script,
        };
        return self::script(script, link);
    }
    None
}

/// The rules of one agent, compiled while a session runs it.
struct Loaded {
    rules: Rules,
    stamp: Option<(SystemTime, u64)>,
    /// Why the user's file was ignored.
    warning: Option<String>,
}

fn user_file(agent: &Agent) -> Option<PathBuf> {
    Some(
        config_dir()?
            .join("agent-rules")
            .join(format!("{}.toml", agent.id)),
    )
}

impl Loaded {
    fn bundled(agent: &Agent) -> Rules {
        let mut rules = Rules::default();
        // Tests load every bundled file.
        rules
            .merge(
                agent.rules.unwrap_or_default(),
                agent.id,
                Origin::Herdr(agent.file),
            )
            .unwrap();
        if let Some((_, text)) = ADDITIONS.iter().find(|(id, _)| *id == agent.id) {
            rules
                .merge(text, agent.id, Origin::GladTerm(agent.id))
                .unwrap();
        }
        rules
    }

    fn get(agent: &'static Agent) -> Arc<Self> {
        type Cache = Vec<(&'static str, Weak<Loaded>)>;
        static CACHE: Mutex<Cache> = Mutex::new(Vec::new());
        let path = user_file(agent);
        let file = path.as_ref().map(|path| path.metadata());
        let stamp = match &file {
            Some(Ok(meta)) => meta.modified().ok().map(|time| (time, meta.len())),
            _ => None,
        };
        let mut cache = CACHE.lock().unwrap();
        cache.retain(|(_, rules)| rules.strong_count() > 0);
        if let Some(rules) = cache
            .iter()
            .find(|(id, _)| *id == agent.id)
            .and_then(|(_, rules)| rules.upgrade())
            && rules.stamp == stamp
        {
            return rules;
        }
        let mut rules = Self::bundled(agent);
        let mut warning = None;
        if let (Some(path), Some(file)) = (path, file) {
            let result = match file {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.to_string()),
                Ok(meta) if !meta.is_file() || meta.len() > 256 * 1024 => {
                    Err("Use a regular file of up to 256 KiB.".into())
                }
                Ok(_) => fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| rules.merge(&text, agent.id, Origin::User(path.clone()))),
            };
            if let Err(e) = result {
                let text = format!("Ignored {}: {}", path.display(), e.trim_end());
                eprintln!("{text}");
                warning = Some(text);
            }
        }
        let rules = Arc::new(Self {
            rules,
            stamp,
            warning,
        });
        cache.retain(|(id, _)| *id != agent.id);
        cache.push((agent.id, Arc::downgrade(&rules)));
        rules
    }
}

type Notice = Option<(u64, State)>;

/// What the rules last said about one agent process.
struct Verdict {
    seq: u64,
    state: State,
    /// The agent worked since it was last ready.
    worked: bool,
    notice: Notice,
    /// The last notice that came from the program itself.
    reported: Notice,
    rules: Option<Arc<Loaded>>,
}

impl Default for Verdict {
    fn default() -> Self {
        Self {
            seq: 0,
            state: State::Unknown,
            worked: false,
            notice: None,
            reported: None,
            rules: None,
        }
    }
}

impl Verdict {
    fn report(&mut self, reported: Notice) {
        if reported != self.reported {
            self.reported = reported;
            self.notice = reported;
        }
    }

    fn apply(&mut self, seq: u64, rule: Option<&Rule>) {
        // Two overviews can finish out of order.
        if seq < self.seq || rule.is_some_and(|rule| rule.skip) {
            return;
        }
        self.seq = seq;
        let state = rule.map_or(State::Unknown, |rule| rule.state);
        if state != self.state {
            let turn_over = state == State::Ready && std::mem::take(&mut self.worked);
            if state == State::Blocked || turn_over {
                self.notice = Some((seq, state));
            }
        }
        self.worked |= state == State::Working;
        self.state = state;
    }

    fn status(&self) -> (State, Notice) {
        let notice = self
            .notice
            .filter(|(_, state)| *state != State::Blocked || self.state == State::Blocked);
        (self.state, notice)
    }
}

/// The program a session ran at the last overview.
pub struct Watch {
    job: Foreground,
    since: Instant,
    /// Empty while a thread follows a link.
    agent: Arc<OnceLock<Option<&'static Agent>>>,
    seq: u64,
    read: Option<Instant>,
    verdict: Arc<Mutex<Verdict>>,
}

/// Work for a thread that serves no PTY.
pub struct Check {
    pub agent: &'static Agent,
    verdict: Arc<Mutex<Verdict>>,
    look: Option<Look>,
    reported: Notice,
}

impl Session {
    pub fn agent(&self, job: Foreground) -> Option<&'static Agent> {
        let mut watch = self.watch.borrow_mut();
        if watch.as_ref().is_none_or(|watch| watch.job != job) {
            let found = Arc::new(OnceLock::new());
            let mut waits = false;
            let agent = identify(
                &job.program,
                || crate::process::arguments(job.group),
                || crate::process::executable(job.group),
                |link| {
                    waits = true;
                    let (link, found) = (link.to_owned(), found.clone());
                    thread::spawn(move || found.set(follow(&link)));
                    None
                },
            );
            if !waits {
                let _ = found.set(agent);
            }
            *watch = Some(Watch {
                agent: found,
                since: Instant::now(),
                job,
                seq: 0,
                read: None,
                verdict: Arc::default(),
            });
        }
        let agent = watch.as_ref().unwrap().agent.get().copied();
        if agent == Some(None) {
            // A title from the shell must not speak for the next agent.
            self.forget_title();
        }
        agent.flatten()
    }

    /// Wait a moment until `agent` knows. Only a dead mount takes longer, and
    /// then only the first request about it waits.
    pub async fn recognize(&self) {
        if self.exit.borrow().is_some() {
            return;
        }
        if let Some(job) = self.foreground() {
            self.agent(job);
        }
        while self.watch.borrow().as_ref().is_some_and(|watch| {
            watch.agent.get().is_none() && watch.since.elapsed() < Duration::from_millis(250)
        }) {
            sleep(Duration::from_millis(5)).await;
        }
    }

    /// Take the screen if it changed since the last look and enough time went
    /// by. `now` skips the wait.
    pub fn check(&self, now: bool, reported: Notice) -> Option<Check> {
        let mut watch = self.watch.borrow_mut();
        let watch = watch.as_mut()?;
        // Without rules there is no reason to read the screen.
        let agent = (*watch.agent.get()?).filter(|agent| agent.rules.is_some())?;
        let seq = self.revision();
        let due = watch.seq != seq && watch.read.is_none_or(|at| at.elapsed() >= INTERVAL);
        let look = (now || due).then(|| self.look()).flatten();
        if look.is_some() {
            watch.seq = seq;
            watch.read = Some(Instant::now());
        }
        Some(Check {
            agent,
            verdict: watch.verdict.clone(),
            look,
            reported,
        })
    }
}

impl Check {
    pub fn run(&self) -> (State, Notice) {
        // This can wait for a file, so nobody may need the verdict meanwhile.
        let rules = self.look.is_some().then(|| Loaded::get(self.agent));
        let mut verdict = self.verdict.lock().unwrap();
        verdict.rules = rules.or(verdict.rules.take());
        self.judge(&mut verdict)
    }

    /// Use the rules from the last `run`, or the bundled ones before the first.
    pub fn run_loaded(&self) -> (State, Notice) {
        let mut verdict = self.verdict.lock().unwrap();
        verdict.rules.get_or_insert_with(|| {
            Arc::new(Loaded {
                rules: Loaded::bundled(self.agent),
                stamp: None,
                warning: None,
            })
        });
        self.judge(&mut verdict)
    }

    fn judge(&self, verdict: &mut Verdict) -> (State, Notice) {
        verdict.report(self.reported);
        if let Some(look) = &self.look
            && let Some(rules) = verdict.rules.clone()
        {
            verdict.apply(look.seq, rules.rules.find(look));
        }
        verdict.status()
    }

    /// Which rule speaks for the screen. Text only on request.
    pub fn explain(&self, screen: bool) -> serde_json::Value {
        let rules = Loaded::get(self.agent);
        let rule = self.look.as_ref().and_then(|look| rules.rules.find(look));
        let mut reply = serde_json::json!({
            "rule": rule.map(|rule| serde_json::json!({
                "id": rule.id,
                "file": rule.origin.to_string(),
                "priority": rule.priority,
                "region": rule.region,
                "state": rule.state,
                "keeps_state": rule.skip,
            })),
            "versions": rules.rules.versions.iter()
                .map(|(origin, version)| (origin.to_string(), version.clone().into()))
                .collect::<serde_json::Map<_, _>>(),
            "user_file": user_file(self.agent),
            "warning": rules.warning,
        });
        if screen && let Some(look) = &self.look {
            reply["screen"] = serde_json::json!({
                "text": look.text, "title": look.title, "progress": look.progress,
            });
        }
        reply
    }
}

#[cfg(test)]
#[path = "agents/tests.rs"]
mod tests;
