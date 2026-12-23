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
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant, SystemTime},
};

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
    rules: &'static str,
}

macro_rules! agents {
    ($($name:literal $id:literal $file:literal [$($program:literal),*])+) => {
        pub const AGENTS: &[Agent] = &[$(Agent {
            name: $name,
            id: $id,
            file: $file,
            programs: &[$($program),*],
            rules: include_str!(concat!("../vendor/herdr/", $file, ".toml")),
        }),+];
    };
}

// Name, rule ID, file in vendor/herdr and other names of the program.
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
];

/// Entry points whose file name does not tell the program.
const PACKAGES: &[(&str, &str)] = &[
    ("/@earendil-works/pi-coding-agent/dist/cli.js", "pi"),
    ("/@earendil-works/pi-coding-agent/dist/bundle/cli.js", "pi"),
    ("/@moonshot-ai/kimi-code/dist/main.mjs", "kimi"),
    ("/@qwen-code/qwen-code/dist/index.js", "qwen"),
];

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
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Recognize an agent by its executable, or by the script that Node.js, Bun,
/// Python or a shell runs. The arguments never leave this function.
pub fn identify(
    program: &str,
    arguments: impl FnOnce() -> Option<Vec<Vec<u8>>>,
) -> Option<&'static Agent> {
    if let Some(agent) = named(program) {
        return Some(agent);
    }
    let python = program.starts_with("python");
    if !python
        && !matches!(
            program,
            "node" | "nodejs" | "bun" | "sh" | "dash" | "bash" | "zsh"
        )
    {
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
            option if option.starts_with('-') => continue,
            script => script,
        };
        return named(basename(script)).or_else(|| {
            let (_, name) = PACKAGES.iter().find(|(path, _)| script.ends_with(path))?;
            named(name)
        });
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
            .merge(agent.rules, agent.id, Origin::Herdr(agent.file))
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
    agent: Option<&'static Agent>,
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
            *watch = Some(Watch {
                agent: identify(&job.program, || crate::process::arguments(job.group)),
                job,
                seq: 0,
                read: None,
                verdict: Arc::default(),
            });
        }
        let agent = watch.as_ref().unwrap().agent;
        if agent.is_none() {
            // A title from the shell must not speak for the next agent.
            self.forget_title();
        }
        agent
    }

    /// Take the screen if it changed since the last look and enough time went
    /// by. `now` skips the wait.
    pub fn check(&self, now: bool, reported: Notice) -> Option<Check> {
        let mut watch = self.watch.borrow_mut();
        let watch = watch.as_mut()?;
        let agent = watch.agent?;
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
        let mut verdict = self.verdict.lock().unwrap();
        verdict.report(self.reported);
        if let Some(look) = &self.look {
            let rules = Loaded::get(self.agent);
            verdict.apply(look.seq, rules.rules.find(look));
            verdict.rules = Some(rules);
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
