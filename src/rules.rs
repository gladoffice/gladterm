//! Screen rules that tell what a coding agent is doing. Display only.
//!
//! The rule format, the names and extents of the regions, the limits and the
//! order of rules follow src/detect/manifest.rs in herdr, commit fc0f99a5
//! (https://github.com/herdrdev/herdr, Apache License 2.0, copy in
//! vendor/herdr/LICENSE). GladTerm changed it: this version compiles while it
//! validates, stops at the first match, merges several files by rule ID and
//! reports a screen without a match as unknown instead of idle.
use crate::overview::State;
use regex_automata::meta::Regex;
use serde::Deserialize;
use std::{cell::OnceCell, path::PathBuf};

/// The newest `min_engine_version` this file implements.
pub const ENGINE: u32 = 3;

const MAX_RULES: usize = 128;
const MAX_DEPTH: usize = 8;
const MAX_GATES: usize = 512;
const MAX_GATE_MATCHERS: usize = 32;
const MAX_MATCHERS: usize = 1024;
const MAX_MATCHER_CHARS: usize = 512;

/// What a session shows. Taken on the PTY thread and matched elsewhere.
#[derive(Default)]
pub struct Look {
    pub seq: u64,
    /// Rows of the live screen without trailing spaces, never the scrollback.
    pub text: String,
    /// The title from OSC 0 or 2.
    pub title: String,
    /// The latest OSC 9;4 after "9;".
    pub progress: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    id: String,
    version: Option<String>,
    min_engine_version: Option<u32>,
    #[serde(rename = "updated_at")]
    _updated: Option<String>,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    rules: Vec<RuleText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleText {
    id: String,
    state: Option<Kind>,
    #[serde(default)]
    priority: i32,
    region: Option<String>,
    #[serde(default)]
    visible_idle: bool,
    #[serde(default)]
    visible_blocker: bool,
    #[serde(default)]
    visible_working: bool,
    #[serde(default)]
    skip_state_update: bool,
    // The fields of GateText. Serde cannot flatten and reject unknown fields.
    #[serde(default)]
    all: Vec<GateText>,
    #[serde(default)]
    any: Vec<GateText>,
    #[serde(default)]
    not: Vec<GateText>,
    #[serde(default)]
    contains: Vec<String>,
    #[serde(default)]
    regex: Vec<String>,
    #[serde(default)]
    line_regex: Vec<String>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
#[derive(Default)]
struct GateText {
    all: Vec<GateText>,
    any: Vec<GateText>,
    not: Vec<GateText>,
    contains: Vec<String>,
    regex: Vec<String>,
    line_regex: Vec<String>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Idle,
    Working,
    Blocked,
    Unknown,
}

/// The file a rule came from. A later one replaces rules of an earlier one.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    Herdr(&'static str),
    GladTerm(&'static str),
    User(PathBuf),
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Herdr(name) => write!(f, "vendor/herdr/{name}.toml"),
            Self::GladTerm(name) => write!(f, "src/rules/{name}.toml"),
            Self::User(path) => path.display().fmt(f),
        }
    }
}

pub struct Rule {
    pub id: String,
    pub state: State,
    pub priority: i32,
    pub region: String,
    /// The screen hides the state. Keep the previous one.
    pub skip: bool,
    pub origin: Origin,
    part: Region,
    gate: Gate,
}

#[derive(Default)]
pub struct Rules {
    pub rules: Vec<Rule>,
    /// The version of each file that has one.
    pub versions: Vec<(Origin, String)>,
}

impl Rules {
    /// Add a file, or change nothing and explain why.
    pub fn merge(&mut self, text: &str, id: &str, origin: Origin) -> Result<(), String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if file.id != id && !file.aliases.iter().any(|alias| alias == id) {
            return Err(format!("id {:?} does not match {id:?}", file.id));
        }
        if let Some(version) = file.min_engine_version.filter(|v| *v > ENGINE) {
            return Err(format!(
                "min_engine_version {version} is newer than {ENGINE}"
            ));
        }
        if file.rules.is_empty() {
            return Err("no rules".into());
        }
        let mut budget = Budget::default();
        let mut added = Vec::new();
        for text in file.rules {
            let id = text.id.clone();
            let rule = Rule::new(text, file.min_engine_version, origin.clone(), &mut budget)
                .map_err(|e| format!("rule {id:?}: {e}"))?;
            added.push(rule);
        }
        let new = added
            .iter()
            .filter(|rule| !self.rules.iter().any(|old| old.id == rule.id))
            .count();
        if self.rules.len() + new > MAX_RULES {
            return Err(format!("more than {MAX_RULES} rules"));
        }
        for rule in added {
            match self.rules.iter_mut().find(|old| old.id == rule.id) {
                Some(old) => *old = rule,
                None => self.rules.push(rule),
            }
        }
        // Between equal priorities the first rule wins, so keep their order.
        self.rules
            .sort_by_key(|rule| std::cmp::Reverse(rule.priority));
        if let Some(version) = file.version {
            self.versions.push((origin, version));
        }
        Ok(())
    }

    pub fn find(&self, look: &Look) -> Option<&Rule> {
        // Most rules of a file read the same few regions.
        let mut parts: Vec<(Region, Part)> = Vec::new();
        self.rules.iter().find(|rule| {
            let i = parts
                .iter()
                .position(|(region, _)| *region == rule.part)
                .unwrap_or_else(|| {
                    let text = rule.part.cut(look);
                    let lower = OnceCell::new();
                    parts.push((rule.part, Part { text, lower }));
                    parts.len() - 1
                });
            rule.gate.matches(&parts[i].1)
        })
    }
}

impl Rule {
    fn new(
        text: RuleText,
        engine: Option<u32>,
        origin: Origin,
        budget: &mut Budget,
    ) -> Result<Self, String> {
        if text.id.trim().is_empty() {
            return Err("empty id".into());
        }
        if text.skip_state_update
            && (text.state != Some(Kind::Unknown)
                || text.visible_idle
                || text.visible_blocker
                || text.visible_working)
        {
            return Err("skip_state_update needs state = \"unknown\" and no visible_ field".into());
        }
        let region = text.region.unwrap_or_else(|| "whole_recent".into());
        let region = region.trim().to_owned();
        let part = Region::named(&region).ok_or_else(|| format!("unknown region {region:?}"))?;
        if matches!(part, Region::TopFilled(_)) && engine.is_some_and(|version| version < 3) {
            return Err(format!("{region} needs min_engine_version 3"));
        }
        let gate = GateText {
            all: text.all,
            any: text.any,
            not: text.not,
            contains: text.contains,
            regex: text.regex,
            line_regex: text.line_regex,
        };
        Ok(Self {
            id: text.id,
            state: match text.state {
                Some(Kind::Idle) => State::Ready,
                Some(Kind::Working) => State::Working,
                // The rules do not tell an approval from another question.
                Some(Kind::Blocked) => State::Blocked,
                Some(Kind::Unknown) | None => State::Unknown,
            },
            priority: text.priority,
            region,
            skip: text.skip_state_update,
            origin,
            part,
            gate: Gate::new(gate, 0, false, budget)?,
        })
    }
}

#[derive(Default)]
struct Budget {
    gates: usize,
    matchers: usize,
}

struct Gate {
    all: Vec<Gate>,
    any: Vec<Gate>,
    not: Vec<Gate>,
    contains: Vec<String>,
    regex: Vec<Regex>,
    line_regex: Vec<Regex>,
}

/// Part of a look, with its lowercase form once a rule needs it.
struct Part<'a> {
    text: &'a str,
    lower: OnceCell<String>,
}

fn regexes(patterns: Vec<String>) -> Result<Vec<Regex>, String> {
    // Patterns are short. Bound what one with large repetitions can compile to.
    let config = Regex::config()
        .nfa_size_limit(Some(1024 * 1024))
        .hybrid_cache_capacity(256 * 1024);
    let build = |pattern: String| {
        Regex::builder()
            .configure(config.clone())
            .build(&pattern)
            .map_err(|e| match e.syntax_error() {
                Some(e) => e.to_string(),
                None => format!("{e} in {pattern:?}"),
            })
    };
    patterns.into_iter().map(build).collect()
}

impl Gate {
    /// A `not` gate may consist of further `not` gates. All others need
    /// something to look for.
    fn new(
        text: GateText,
        depth: usize,
        negated: bool,
        budget: &mut Budget,
    ) -> Result<Self, String> {
        let own = text.contains.len() + text.regex.len() + text.line_regex.len();
        budget.gates += 1;
        budget.matchers += own;
        if depth > MAX_DEPTH {
            return Err(format!("gates nested deeper than {MAX_DEPTH}"));
        }
        if budget.gates > MAX_GATES {
            return Err(format!("more than {MAX_GATES} gates in the file"));
        }
        if own > MAX_GATE_MATCHERS {
            return Err(format!("more than {MAX_GATE_MATCHERS} matchers in a gate"));
        }
        if budget.matchers > MAX_MATCHERS {
            return Err(format!("more than {MAX_MATCHERS} matchers in the file"));
        }
        let long = |s: &String| s.chars().count() > MAX_MATCHER_CHARS;
        if text.contains.iter().any(long)
            || text.regex.iter().any(long)
            || text.line_regex.iter().any(long)
        {
            return Err(format!(
                "matcher longer than {MAX_MATCHER_CHARS} characters"
            ));
        }
        if own == 0
            && text.all.is_empty()
            && text.any.is_empty()
            && !(negated && !text.not.is_empty())
        {
            return Err("gate without a matcher".into());
        }
        let mut nested = |gates: Vec<GateText>, negated| {
            gates
                .into_iter()
                .map(|gate| Self::new(gate, depth + 1, negated, budget))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(Self {
            all: nested(text.all, false)?,
            any: nested(text.any, false)?,
            not: nested(text.not, true)?,
            contains: text.contains.iter().map(|s| s.to_lowercase()).collect(),
            regex: regexes(text.regex)?,
            line_regex: regexes(text.line_regex)?,
        })
    }

    fn matches(&self, part: &Part) -> bool {
        let text = part.text;
        self.contains.iter().all(|needle| {
            part.lower
                .get_or_init(|| text.to_lowercase())
                .contains(needle)
        }) && self.regex.iter().all(|r| r.is_match(text))
            && self
                .line_regex
                .iter()
                .all(|r| text.lines().any(|line| r.is_match(line)))
            && self.all.iter().all(|gate| gate.matches(part))
            && (self.any.is_empty() || self.any.iter().any(|gate| gate.matches(part)))
            && !self.not.iter().any(|gate| gate.matches(part))
    }
}

/// Which part of a look a rule reads. A prompt line starts with "›" and an
/// answer block with a mark, as in Codex. A box has a rule above and below.
#[derive(Clone, Copy, PartialEq)]
enum Region {
    Whole,
    AfterPrompt,
    BeforePrompt,
    WithoutPrompt,
    PromptBlock,
    AfterPromptBlock,
    BoxBody,
    AboveBox,
    LineAboveBox,
    AfterRule,
    Title,
    Progress,
    Bottom(usize),
    BottomFilled(usize),
    TopFilled(usize),
}

impl Region {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "whole_recent" => Self::Whole,
            "after_last_prompt_marker" => Self::AfterPrompt,
            "before_current_prompt_marker" => Self::BeforePrompt,
            "whole_recent_without_current_prompt_marker" => Self::WithoutPrompt,
            "current_prompt_block_marker" => Self::PromptBlock,
            "after_current_prompt_block_marker" => Self::AfterPromptBlock,
            "prompt_box_body" => Self::BoxBody,
            "above_prompt_box" => Self::AboveBox,
            "last_non_empty_above_prompt_box" => Self::LineAboveBox,
            "after_last_horizontal_rule" => Self::AfterRule,
            "osc_title" => Self::Title,
            "osc_progress" => Self::Progress,
            _ => {
                let (name, count) = name.strip_suffix(')')?.split_once('(')?;
                let lines = count.parse().ok()?;
                match name {
                    "bottom_lines" => Self::Bottom(lines),
                    "bottom_non_empty_lines" => Self::BottomFilled(lines),
                    "top_non_empty_lines"
                        if (1..=u16::MAX.into()).contains(&lines) && lines.to_string() == count =>
                    {
                        Self::TopFilled(lines)
                    }
                    _ => return None,
                }
            }
        })
    }

    fn cut(self, look: &Look) -> &str {
        let text = look.text.as_str();
        match self {
            Self::Whole => return text,
            Self::Title => return &look.title,
            Self::Progress => return &look.progress,
            _ => {}
        }
        let lines: Vec<&str> = text.lines().collect();
        // Every line is a slice of the text.
        let start = |i: usize| {
            lines
                .get(i)
                .map_or(text.len(), |s| s.as_ptr() as usize - text.as_ptr() as usize)
        };
        let filled = |i: &usize| !lines[*i].trim().is_empty();
        let last_prompt = || lines.iter().rposition(|s| *s == "›" || s.starts_with("› "));
        // An answer below a prompt line makes it part of the conversation.
        let prompt = || last_prompt().filter(|i| !lines[i + 1..].iter().any(|s| block(s)));
        let last_block = || lines[..prompt()?].iter().rposition(|s| block(s));
        let bottom_rule = || lines.iter().rposition(|s| horizontal_rule(s));
        let top_rule = || {
            lines[..bottom_rule()?]
                .iter()
                .rposition(|s| horizontal_rule(s))
        };
        match self {
            Self::Whole | Self::Title | Self::Progress => unreachable!(),
            Self::AfterPrompt => last_prompt().map_or(text, |i| &text[start(i + 1)..]),
            Self::BeforePrompt => prompt().map_or(text, |i| &text[..start(i)]),
            Self::WithoutPrompt => prompt().map_or(text, |_| ""),
            Self::PromptBlock => last_block().map_or("", |i| lines[i]),
            Self::AfterPromptBlock => last_block().map_or("", |i| &text[start(i)..]),
            Self::BoxBody => top_rule().map_or("", |i| {
                &text[start(i + 1)..bottom_rule().map_or(text.len(), start)]
            }),
            Self::AboveBox => top_rule().map_or(text, |i| &text[..start(i)]),
            Self::LineAboveBox => (0..top_rule().unwrap_or(lines.len()))
                .rev()
                .find(filled)
                .map_or("", |i| lines[i]),
            Self::AfterRule => bottom_rule().map_or(text, |i| &text[start(i + 1)..]),
            Self::Bottom(n) => &text[start(lines.len().saturating_sub(n))..],
            Self::BottomFilled(n) => (0..lines.len())
                .rev()
                .filter(filled)
                .take(n)
                .last()
                .map_or("", |i| &text[start(i)..]),
            Self::TopFilled(n) => (0..lines.len())
                .filter(filled)
                .take(n)
                .last()
                .map_or("", |i| &text[..start(i + 1)]),
        }
    }
}

fn block(line: &str) -> bool {
    line.starts_with(['•', '■', '✗', '✓'])
}

/// A line of "─", with a label after it when at least three come first.
fn horizontal_rule(line: &str) -> bool {
    let line = line.trim();
    let label = line.trim_start_matches('─');
    let bars = (line.len() - label.len()) / '─'.len_utf8();
    bars >= 3 || bars > 0 && label.trim().is_empty()
}

#[cfg(test)]
#[path = "rules/tests.rs"]
mod tests;
