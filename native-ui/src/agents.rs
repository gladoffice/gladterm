//! The agents of the New menu: terminal programs and commands for Chat over
//! ACP. The files keep only what differs from the built-in entries. Looking up
//! an entry never starts its executable.
pub mod options;

use crate::{
    i18n::{msg, tr},
    opencode_config,
    tabs::launcher::{acp, terminal},
    worker::profile::Harness,
};
use anyhow::{Context, Result, ensure};
use gladterm_control::Conversation;
use gpui::{Image, ImageFormat, SharedString};
use resvg::usvg;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, RwLock},
};

/// How an agent starts: its original program in a terminal, or Chat over ACP.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Tui,
    Acp,
}

/// An agent with everything filled in.
#[derive(Clone, Default, PartialEq)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    /// Up to 256 KiB, shared by all copies of the agent.
    pub svg: SharedString,
    pub icon: Option<Arc<Image>>,
    /// Missing in the New menu and the command palette. Its name still works.
    pub off: bool,
}

/// An agent in a file. A built-in one has only the fields that differ, so the
/// others follow later versions of GladTerm.
#[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
struct Entry {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    program: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    args: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    svg: Option<SharedString>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    off: bool,
}

impl Entry {
    fn new(kind: Kind, agent: &Agent) -> Self {
        let preset = kind.preset(&agent.id);
        let own = preset.is_none();
        let base = preset.unwrap_or_default();
        Self {
            id: agent.id.clone(),
            name: (own || agent.name != base.name).then(|| agent.name.clone()),
            program: (own || agent.program != base.program).then(|| agent.program.clone()),
            args: (own || agent.args != base.args).then(|| agent.args.clone()),
            svg: (agent.svg != base.svg).then(|| agent.svg.clone()),
            off: agent.off,
        }
    }

    fn agent(self, kind: Kind) -> Agent {
        let base = kind.preset(&self.id).unwrap_or_default();
        Agent {
            id: self.id,
            name: self.name.unwrap_or(base.name),
            program: self.program.unwrap_or(base.program),
            args: self.args.unwrap_or(base.args),
            svg: self.svg.unwrap_or(base.svg),
            icon: None,
            off: self.off,
        }
    }
}

/// How the program of a terminal started.
#[derive(Clone, Debug, PartialEq)]
pub struct Launch {
    /// The ID of its entry in the TUI tab, or `acp:ID`.
    pub entry: String,
    /// The arguments of the entry skipped permission prompts.
    pub unasked: bool,
}

impl Launch {
    /// What is known from a saved conversation.
    pub fn of(conversation: &Conversation) -> Option<Self> {
        (!conversation.entry.is_empty()).then(|| Self {
            entry: conversation.entry.clone(),
            unasked: conversation.unasked,
        })
    }

    /// Note it for a conversation that a launcher reported.
    pub fn record(&self, conversation: &mut Conversation) {
        let agent = &conversation.agent;
        if conversation.has_entry() && (self.entry == *agent || terminal::runs(&self.entry, agent))
        {
            conversation.entry.clone_from(&self.entry);
            conversation.unasked = self.unasked;
        }
    }
}

/// Tells the ACP entry of an agent from its terminal program.
pub fn acp_label(name: &str) -> String {
    match name.ends_with(" ACP") {
        true => name.into(),
        false => format!("{name} ACP"),
    }
}

impl Agent {
    /// The first argument that skips permission prompts.
    pub fn unasked(&self) -> Option<String> {
        options::unasked(terminal::family(&self.program), &self.args)
    }

    /// Whether the arguments could let it ask less than usual.
    pub fn looser(&self) -> bool {
        options::looser(&self.args)
    }

    /// The program and its arguments as in a shell.
    pub fn command_line(&self) -> String {
        shlex::try_join(
            std::iter::once(self.program.as_str()).chain(self.args.iter().map(String::as_str)),
        )
        .unwrap_or_default()
    }

    pub fn hint(&self) -> String {
        format!("{}    {}", acp_label(&self.name), self.command_line())
    }

    pub fn validate(&mut self, kind: Kind) -> Result<()> {
        self.validate_command(kind)?;
        self.icon = logo(&self.svg)?;
        Ok(())
    }

    fn validate_command(&self, kind: Kind) -> Result<()> {
        ensure!(kind.valid_id(&self.id), "ID · a–z 0–9 . _ -");
        ensure!(
            !self.name.trim().is_empty() && !self.name.contains(char::is_control),
            "{}",
            tr("Name")
        );
        ensure!(
            !self.program.is_empty()
                && !self.program.contains(char::is_control)
                && (Path::new(&self.program).is_absolute()
                    || crate::plugin_paths::valid_name(&self.program))
                && self.args.iter().all(|arg| !arg.contains('\0')),
            "{}",
            tr("Choose an executable program.")
        );
        if kind == Kind::Tui
            && let Some(option) = options::refused(terminal::family(&self.program), &self.args)
        {
            anyhow::bail!(
                "argv · {}",
                msg("Remove {}. GladTerm sets it itself for Chat.", &[&option])
            );
        }
        Ok(())
    }

    /// What to know about this command before saving it. The first value of
    /// each marks a warning.
    pub fn notes(&self, kind: Kind) -> Vec<(bool, String)> {
        let mut notes = Vec::new();
        let family = terminal::family(&self.program);
        if kind == Kind::Tui && !self.program.is_empty() && family.is_none() {
            let note = tr("GladTerm does not know this program. It has no Chat or status.");
            notes.push((true, note.into()));
        }
        if kind == Kind::Tui
            && family == Some(Harness::OpenCode.program())
            && !opencode_config::observable(&self.args)
        {
            let note = tr("OpenCode has no Chat with these arguments.");
            notes.push((true, note.into()));
        } else if kind == Kind::Tui
            && family.and_then(Harness::lookup).is_some()
            && !options::repeatable(family, &self.args)
        {
            let note = tr(
                "GladTerm does not repeat these arguments when it continues a conversation after a restart.",
            );
            notes.push((false, note.into()));
        }
        if kind == Kind::Acp
            && let Some(name) = match self.id.as_str() {
                "claude-agent-acp" => Some(Harness::Claude.title()),
                "codex-acp" => Some(Harness::Codex.title()),
                _ => None,
            }
        {
            let note = msg(
                "{} has no ACP of its own. This entry needs the separate program {}.",
                &[&name, &self.id],
            );
            notes.push((false, note));
        }
        if let Some(flag) = self.unasked() {
            let note = msg(
                "With {}, the agent runs commands without asking you.",
                &[&flag],
            );
            notes.push((true, note));
        }
        notes
    }
}

pub fn logo(source: &str) -> Result<Option<Arc<Image>>> {
    if source.trim().is_empty() {
        return Ok(None);
    }
    ensure!(source.len() <= 256 * 1024, "SVG ≤ 256 KiB");
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    let invalid =
        |e: &dyn std::fmt::Display| anyhow::anyhow!(msg("Cannot preview {}. {}", &[&"SVG", e]));
    let xml = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(source, xml).map_err(|e| invalid(&e))?;
    ensure!(
        crate::svg::ICON.holds(&document),
        invalid(&tr(
            "Image too large. Open a smaller image or inspect the source."
        ))
    );
    let tree = usvg::Tree::from_xmltree(&document, &opts).map_err(|e| invalid(&e))?;
    let size = tree.size();
    let scale = 96. / size.width().max(size.height());
    let transform = usvg::Transform::from_scale(scale, scale).post_translate(
        (96. - size.width() * scale) * 0.5,
        (96. - size.height() * scale) * 0.5,
    );
    let pixmap = crate::svg::draw(&tree, transform, (96, 96))
        .with_context(|| tr("Image too large. Open a smaller image or inspect the source."))?;
    ensure!(
        pixmap.pixels().iter().any(|p| p.alpha() > 0),
        "{}",
        msg("Cannot preview {}. {}", &[&"SVG", &tr("Image")])
    );
    Ok(Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        pixmap.encode_png()?,
    ))))
}

/// Why a file is refused names the file.
fn named(kind: Kind) -> impl Fn(anyhow::Error) -> anyhow::Error {
    move |e| anyhow::anyhow!("{} · {e:#}", kind.file())
}

type Saved = [RwLock<Result<Vec<Agent>>>; 2];

static SAVED: LazyLock<Saved> = LazyLock::new(|| Kind::ALL.map(|kind| RwLock::new(kind.load())));

impl Kind {
    pub const ALL: [Self; 2] = [Self::Tui, Self::Acp];

    pub fn file(self) -> &'static str {
        match self {
            Self::Tui => "tui.json",
            Self::Acp => "acp.json",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Tui => "TUI",
            Self::Acp => "ACP",
        }
    }

    /// Tells the entries of one agent apart.
    pub fn label(self, name: &str) -> String {
        match self {
            Self::Tui => format!("{name} TUI"),
            Self::Acp => acp_label(name),
        }
    }

    pub fn valid_id(self, id: &str) -> bool {
        crate::worker::profile::acp_name(&format!("acp:{id}")).is_some()
            && (self == Self::Tui || !matches!(id, "codex" | "claude"))
    }

    pub fn presets(self) -> Vec<Agent> {
        match self {
            Self::Tui => terminal::presets(),
            Self::Acp => acp::AGENTS.iter().map(acp::Preset::agent).collect(),
        }
    }

    /// The built-in agent as it is without changes.
    pub fn preset(self, id: &str) -> Option<Agent> {
        match self {
            Self::Tui => terminal::preset(id),
            Self::Acp => acp::AGENTS
                .iter()
                .find(|agent| agent.program == id)
                .map(acp::Preset::agent),
        }
    }

    /// Whether the user added this agent or changed more than its switch.
    pub fn changed(self, agent: &Agent) -> bool {
        let entry = Entry::new(self, agent);
        entry
            != Entry {
                id: agent.id.clone(),
                off: agent.off,
                ..Entry::default()
            }
    }

    fn path(self) -> Result<PathBuf> {
        Ok(crate::plugin_paths::config_dir()?.join(self.file()))
    }

    fn load(self) -> Result<Vec<Agent>> {
        let path = self.path()?;
        if !path.try_exists()? {
            return Ok(vec![]);
        }
        self.read(&fs::read(path)?)
    }

    /// An agent works without its logo, and the form can only repair it once
    /// the agent is there. The source stays in the file.
    fn read(self, data: &[u8]) -> Result<Vec<Agent>> {
        self.parse(data, |agent| {
            agent.validate_command(self)?;
            agent.icon = logo(&agent.svg).unwrap_or_default();
            Ok(())
        })
    }

    fn parse(self, data: &[u8], check: impl Fn(&mut Agent) -> Result<()>) -> Result<Vec<Agent>> {
        let entries: Vec<Entry> = serde_json::from_slice(data)?;
        let mut ids = HashSet::new();
        let agents = entries.into_iter().map(|entry| {
            let mut agent = entry.agent(self);
            check(&mut agent).map_err(|e| anyhow::anyhow!("{:?} · {e:#}", agent.id))?;
            ensure!(
                ids.insert(agent.id.clone()),
                "{} · {}",
                agent.id,
                tr("That name is taken. Choose a different name.")
            );
            Ok(agent)
        });
        agents.collect()
    }

    fn cell(self) -> &'static RwLock<Result<Vec<Agent>>> {
        &SAVED[self as usize]
    }

    /// Why saved agents are missing. Try again in case the file has been repaired.
    pub fn error(self) -> Option<String> {
        let mut saved = self.cell().write().unwrap();
        if saved.is_err() {
            *saved = self.load();
        }
        saved
            .as_ref()
            .err()
            .map(|e| format!("{} · {e:#}", self.file()))
    }

    /// The agents in the file. `None` without a file.
    pub fn read_again(self) -> Result<Option<Vec<Agent>>> {
        if self.path()?.try_exists()? {
            self.load().map_err(named(self)).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Use agents from `read_again`. Those in use stay without a file.
    pub fn adopt(self, agents: Option<Vec<Agent>>) {
        if let Some(agents) = agents {
            *self.cell().write().unwrap() = Ok(agents);
        }
    }

    /// Read the file again. The agents in use stay if it is missing or unusable.
    pub fn reload(self) -> Result<()> {
        self.adopt(self.read_again()?);
        Ok(())
    }

    pub fn saved(self) -> Vec<Agent> {
        let saved = self.cell().read().unwrap();
        saved.as_ref().cloned().unwrap_or_default()
    }

    fn find<T>(self, id: &str, read: impl FnOnce(usize, &Agent) -> T) -> Option<T> {
        let saved = self.cell().read().unwrap();
        let agents = saved.as_ref().ok()?;
        let at = agents.iter().position(|a| a.id == id)?;
        Some(read(at, &agents[at]))
    }

    /// The agent if the file says anything about it.
    pub fn get(self, id: &str) -> Option<Agent> {
        self.find(id, |_, agent| agent.clone())
    }

    /// The logo that the user gave this agent.
    pub fn icon(self, id: &str) -> Option<Arc<Image>> {
        self.find(id, |_, agent| agent.icon.clone())?
    }

    pub fn resolve(self, id: &str) -> Option<Agent> {
        self.get(id).or_else(|| {
            self.preset(match self {
                // `gladterm run codex --acp` records the name of the agent.
                Self::Acp => gladterm_control::acp_program(id),
                Self::Tui => id,
            })
        })
    }

    pub fn known(self, id: &str) -> bool {
        self.find(id, |_, _| ()).is_some() || self.preset(id).is_some()
    }

    pub fn name(self, id: &str) -> Option<String> {
        self.find(id, |_, agent| agent.name.clone())
            .or_else(|| Some(self.preset(id)?.name))
    }

    /// The position and name of an agent that the user added or changed.
    pub fn place(self, id: &str) -> Option<(usize, String)> {
        self.find(id, |at, agent| {
            self.changed(agent).then(|| (at, agent.name.clone()))
        })?
    }

    /// All agents: those of the user, then the built-in ones.
    pub fn entries(self) -> Vec<Agent> {
        self.merge(self.saved())
    }

    fn merge(self, saved: Vec<Agent>) -> Vec<Agent> {
        let mut presets = self.presets();
        let mut own = Vec::new();
        for agent in saved {
            match presets.iter_mut().find(|preset| preset.id == agent.id) {
                Some(preset) => *preset = agent,
                None => own.push(agent),
            }
        }
        own.extend(presets);
        own
    }

    /// Change one agent as the file has it now, or its preset. None removes its
    /// entry. Returns what was saved. Only the window thread changes the file, so
    /// two changes never overlap and nobody waits for a lock.
    pub fn update(
        self,
        id: &str,
        change: impl FnOnce(Option<Agent>) -> Result<Option<Agent>>,
    ) -> Result<Option<Agent>> {
        let mut agents = self.load().map_err(named(self))?;
        let at = agents.iter().position(|a| a.id == id);
        let entry = change(at.map(|at| agents[at].clone()).or_else(|| self.preset(id)))?;
        match (at, entry.clone()) {
            (Some(at), Some(agent)) => agents[at] = agent,
            (Some(at), None) => drop(agents.remove(at)),
            (None, Some(agent)) => agents.push(agent),
            (None, None) => {}
        }
        self.save(agents)?;
        Ok(entry)
    }

    /// Delete an agent of the user, or bring back a built-in one. That one stays
    /// on or off.
    pub fn remove(self, id: &str) -> Result<()> {
        self.update(id, |current| Ok(self.without(id, current)))?;
        Ok(())
    }

    /// What `remove` leaves of this agent.
    pub fn without(self, id: &str, current: Option<Agent>) -> Option<Agent> {
        let off = current.is_some_and(|agent| agent.off);
        self.preset(id).map(|agent| Agent { off, ..agent })
    }

    /// Show this agent in the New menu and the command palette, or leave it out.
    pub fn switch(self, id: &str, off: bool) -> Result<()> {
        self.update(
            id,
            |current| Ok(current.map(|agent| Agent { off, ..agent })),
        )?;
        Ok(())
    }

    pub fn save_source(self, text: &str) -> Result<()> {
        self.save(self.parse(text.as_bytes(), |agent| agent.validate(self))?)
    }

    fn save(self, mut agents: Vec<Agent>) -> Result<()> {
        // A built-in agent without changes needs no entry.
        agents.retain(|agent| agent.off || self.changed(agent));
        crate::theme::write(&self.path()?, &self.source(&agents)?, true)?;
        *self.cell().write().unwrap() = Ok(agents);
        Ok(())
    }

    fn source(self, agents: &[Agent]) -> Result<Vec<u8>> {
        let entries: Vec<_> = agents.iter().map(|a| Entry::new(self, a)).collect();
        Ok(serde_json::to_vec_pretty(&entries)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(kind: Kind, agents: &[Agent]) -> serde_json::Value {
        serde_json::from_slice(&kind.source(agents).unwrap()).unwrap()
    }

    #[test]
    fn reject_unknown_keys_instead_of_dropping_them_on_the_next_save() {
        let entry = r#"{"id":"test-cli","name":"Test","program":"test-cli","args":[]}"#;
        let newer = entry.replace("\"args\"", "\"env\":{},\"args\"");
        for kind in Kind::ALL {
            assert!(kind.read(format!("[{entry}]").as_bytes()).is_ok());
            let error = kind.read(format!("[{newer}]").as_bytes()).err().unwrap();
            assert!(error.to_string().contains("env"), "{error}");
            // An agent of the user has no defaults to fall back to.
            assert!(kind.read(br#"[{"id":"test-cli","name":"Test"}]"#).is_err());
            assert!(
                kind.read(br#"[{"id":"test-cli","program":"test-cli"}]"#)
                    .is_err()
            );
            assert!(kind.read(br#"[{"id":"goose"},{"id":"goose"}]"#).is_err());
        }
    }

    #[test]
    fn whole_entries_of_earlier_versions_load_unchanged() {
        let text = r#"[
            {"id":"mine","name":"Mine","program":"my-cli","args":["--acp","a b"],"svg":""},
            {"id":"agy","name":"Antigravity","program":"agy","args":["acp","--debug"]}
        ]"#;
        let agents = Kind::Acp.read(text.as_bytes()).unwrap();
        let mine = &agents[0];
        assert_eq!(
            (mine.name.as_str(), mine.program.as_str()),
            ("Mine", "my-cli")
        );
        assert_eq!(mine.args, ["--acp", "a b"]);
        assert_eq!(
            (agents[1].name.as_str(), agents[1].program.as_str()),
            ("Antigravity", "agy")
        );
        assert_eq!(agents[1].args, ["acp", "--debug"]);
        assert!(
            agents
                .iter()
                .all(|agent| !agent.off && Kind::Acp.changed(agent))
        );
        // The next save keeps the agent of the user whole.
        assert_eq!(
            stored(Kind::Acp, &agents),
            serde_json::json!([
                {"id":"mine","name":"Mine","program":"my-cli","args":["--acp","a b"]},
                {"id":"agy","args":["acp","--debug"]}
            ])
        );
    }

    #[test]
    fn a_built_in_agent_stores_only_what_differs() {
        let mut claude = Kind::Tui.preset("claude").unwrap();
        assert!(!Kind::Tui.changed(&claude));
        claude.args = vec!["--model".into(), "opus".into()];
        let args = serde_json::json!(["--model", "opus"]);
        assert!(Kind::Tui.changed(&claude));
        let file = stored(Kind::Tui, &[claude.clone()]);
        assert_eq!(file, serde_json::json!([{"id":"claude","args":args}]));
        let again = Kind::Tui.read(file.to_string().as_bytes()).unwrap();
        assert_eq!(again[0].name, "Claude Code");
        assert_eq!(
            (again[0].program.as_str(), &again[0].args),
            ("claude", &claude.args)
        );
        // Switching it off is no change of the agent.
        let mut goose = Kind::Acp.preset("goose").unwrap();
        goose.off = true;
        assert!(!Kind::Acp.changed(&goose));
        assert_eq!(
            stored(Kind::Acp, &[goose]),
            serde_json::json!([{"id":"goose","off":true}])
        );
    }

    #[test]
    fn changed_agents_keep_their_place_after_those_of_the_user() {
        let text = br#"[{"id":"codex","off":true},{"id":"opus","name":"Opus","program":"claude"}]"#;
        let list = Kind::Tui.merge(Kind::Tui.read(text).unwrap());
        let ids: Vec<_> = list.iter().take(3).map(|agent| agent.id.as_str()).collect();
        assert_eq!(ids, ["opus", "claude", "codex"]);
        assert!(list[2].off && !list[1].off);
        assert_eq!(list.len(), Kind::Tui.presets().len() + 1);
    }

    #[test]
    fn options_that_belong_to_chat_are_refused() {
        let check = |program: &str, args: &[&str]| {
            let agent = Agent {
                id: "test".into(),
                name: "Test".into(),
                program: program.into(),
                args: args.iter().map(|arg| arg.to_string()).collect(),
                ..Default::default()
            };
            (agent.validate_command(Kind::Tui), agent.notes(Kind::Tui))
        };
        let claude = if cfg!(windows) {
            r"C:\opt\claude.exe"
        } else {
            "/opt/claude"
        };
        for (program, args) in [
            ("claude", ["--settings", "x.json"]),
            (claude, ["-c", "--settings=x.json"]),
            ("codex", ["--remote", "ws://x"]),
            ("codex", ["-c", "--remote=ws://x"]),
        ] {
            let error = check(program, &args).0.unwrap_err().to_string();
            assert!(
                error.contains("--settings") || error.contains("--remote"),
                "{error}"
            );
        }
        for (program, args) in [
            ("claude", ["--model", "opus"]),
            ("claude", ["--", "--settings"]),
            ("claude", ["--setting-sources", "user"]),
            ("codex", ["--settings", "x"]),
            ("other", ["--remote", "x"]),
        ] {
            assert!(check(program, &args).0.is_ok(), "{program} {args:?}");
        }
        for (program, args, notes) in [
            ("claude", ["--model", "opus"], 0),
            ("claude", ["-c", "--dangerously-skip-permissions"], 2),
            ("codex", ["-s", "--yolo"], 2),
            ("claude", ["--permission-mode", "bypassPermissions"], 1),
            ("opencode", ["--session", "x"], 1),
            ("opencode", ["--model", "x"], 1),
            ("other", ["a", "b"], 1),
        ] {
            let (valid, found) = check(program, &args);
            assert!(valid.is_ok() && found.len() == notes, "{program} {found:?}");
        }
    }

    #[test]
    fn a_refused_logo_does_not_hide_its_agent_or_the_others() {
        let deep = "<g>".repeat(40) + &"</g>".repeat(40);
        let svg =
            format!("<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{deep}</svg>");
        let entry = |id: &str, svg: &str| {
            format!(r#"{{"id":"{id}","name":"Test","program":"test-cli","args":[],"svg":"{svg}"}}"#)
        };
        let text = format!("[{},{}]", entry("one", &svg), entry("two", ""));
        let agents = Kind::Acp.read(text.as_bytes()).unwrap();
        assert_eq!(agents.len(), 2);
        assert!(agents[0].icon.is_none() && agents[0].svg == svg);
        // Adding one says what is wrong with it.
        let check = |agent: &mut Agent| agent.validate(Kind::Acp);
        let error = Kind::Acp.parse(text.as_bytes(), check).err().unwrap();
        assert!(error.to_string().contains("SVG"), "{error}");
    }

    #[test]
    fn rasterize_a_user_logo_without_opening_external_resources() {
        let icon=logo(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 12"><rect width="32" height="12" fill="red"/></svg>"#).unwrap();
        assert!(icon.is_some());
        assert!(logo("<svg").is_err());
        assert!(logo(r#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><image href="file:///unavailable" width="12" height="12"/></svg>"#).is_err());
        assert!(logo(" ").unwrap().is_none());
    }
}
