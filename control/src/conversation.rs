//! Which conversation an agent shows. A launcher notes the ID its agent
//! reports, and the desktop saves it to continue there after a restart.
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    io::Read,
    path::{Path, PathBuf},
};

/// The file next to the event log with what the agent waits for right now.
pub const REQUESTS: &str = "requests.json";

/// The names of the Antigravity program.
pub const ANTIGRAVITY: [&str; 3] = ["agy", "antigravity", "antigravity-cli"];

/// A small file next to the event log of one launch. It holds no messages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Missing until there is something to continue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub directory: PathBuf,
    /// The configuration folder of this Claude Code, see `claude_home`. Other
    /// agents and older launchers do not name one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

/// Where a Claude Code with the variables of this process keeps its files.
pub fn claude_home() -> Option<PathBuf> {
    env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|h| h.join(".claude")))
}

impl Note {
    const FILE: &str = "conversation.json";

    pub fn read(events: &Path) -> Option<Self> {
        let file = fs::File::open(events.join(Self::FILE)).ok()?;
        serde_json::from_reader(file.take(16 * 1024)).ok()
    }

    /// Replace the note in one step. A reader never sees half of it.
    pub fn write(&self, events: &Path) -> io::Result<()> {
        let next = events.join(format!("{}.{}", Self::FILE, std::process::id()));
        fs::write(&next, serde_json::to_vec(self)?)?;
        fs::rename(next, events.join(Self::FILE))
    }
}

/// Everything needed to continue one conversation with its own program.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Conversation {
    /// `claude`, `codex`, `opencode`, `agy`, `acp:NAME` or `program`.
    pub agent: String,
    /// The entry in Settings that started it, or `acp:NAME`. Empty for a typed
    /// command.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry: String,
    /// The arguments of that entry skipped permission prompts. A `program` with
    /// this reported more than its session started with, so only a click runs it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unasked: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// What a `program` asked its terminal to run after a restart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
    pub directory: PathBuf,
    /// Started by a GladTerm launcher, which also reports events to Chat.
    pub launcher: bool,
}

impl Conversation {
    pub fn acp(&self) -> Option<&str> {
        self.agent.strip_prefix("acp:")
    }

    /// The ID becomes an argument. It must never look like an option, a path
    /// or anything but the plain ID its agent hands out.
    pub fn valid(&self) -> bool {
        self.directory.is_absolute()
            && self.directory.to_str().is_some()
            && (self.entry.is_empty() || plain(&self.entry))
            && match self.agent.as_str() {
                "claude" | "codex" => uuid(&self.id) && self.argv.is_empty(),
                "opencode" => plain(&self.id) && self.argv.is_empty(),
                // Its own lock names the conversation, without a launcher.
                "agy" => uuid(&self.id) && self.argv.is_empty() && !self.launcher,
                "program" => self.id.is_empty() && !self.launcher && plain_program(&self.argv),
                _ => {
                    self.argv.is_empty()
                        && self.acp().is_some_and(plain)
                        && self.launcher
                        && plain(&self.id)
                }
            }
    }

    /// Whether an entry of the + menu can have started it. Antigravity needs no
    /// launcher of ours.
    pub fn has_entry(&self) -> bool {
        self.launcher || self.agent == "agy"
    }

    /// Whether no other agent can have a conversation with this ID. ACP agents
    /// choose their own names, and some only count.
    pub fn unique(&self) -> bool {
        self.acp().is_none() || uuid(&self.id)
    }

    /// Whether both belong to the same agent. The command line and the desktop
    /// can name the ACP program of one differently.
    fn same_agent(&self, other: &Self) -> bool {
        match (self.acp(), other.acp()) {
            (Some(one), Some(other)) => crate::acp_program(one) == crate::acp_program(other),
            _ => self.agent == other.agent,
        }
    }

    pub fn same(&self, other: &Self) -> bool {
        self.same_agent(other)
            && self.id == other.id
            && self.argv == other.argv
            && (self.argv.is_empty() || self.directory == other.directory)
    }

    /// The arguments with which the original program continues.
    pub fn arguments(&self) -> [&str; 2] {
        let command = match self.agent.as_str() {
            "codex" => "resume",
            "opencode" => "--session",
            "agy" => "--conversation",
            _ => "--resume",
        };
        [command, &self.id]
    }
}

/// A program name or absolute path and its arguments, as in OSC 7577.
pub fn plain_program(argv: &[String]) -> bool {
    argv.first().is_some_and(|name| {
        Path::new(name).is_absolute()
            || !name.is_empty()
                && !name.starts_with(['-', '.'])
                && !name.contains(std::path::is_separator)
    }) && argv.len() <= 256
        && argv.iter().map(String::len).sum::<usize>() <= 8192
        && !argv.iter().any(|arg| arg.contains(char::is_control))
}

/// The name of a program without its folder. Windows ignores the case and finds
/// a program without its extension, so the name has neither there.
pub fn program_stem(path: &str, windows: bool) -> String {
    let separator = |c: char| c == '/' || windows && c == '\\';
    let name = path.rsplit(separator).next().unwrap_or(path);
    if !windows {
        return name.to_owned();
    }
    let name = name.to_ascii_lowercase();
    let stem = [".exe", ".cmd", ".bat", ".com"]
        .iter()
        .find_map(|extension| name.strip_suffix(extension));
    stem.unwrap_or(&name).to_owned()
}

fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn plain(id: &str) -> bool {
    id.len() <= 200
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";

    fn conversation(agent: &str, id: &str) -> Conversation {
        Conversation {
            agent: agent.into(),
            entry: String::new(),
            unasked: false,
            id: id.into(),
            argv: vec![],
            directory: crate::native("/tmp").into(),
            launcher: true,
        }
    }

    #[test]
    fn a_program_is_a_name_or_an_absolute_path() {
        let valid = |argv: &[&str]| {
            let argv = argv.iter().map(|arg| arg.to_string()).collect();
            let mut program = conversation("program", "");
            (program.launcher, program.argv) = (false, argv);
            program.valid()
        };
        assert!(valid(&["pi", "--session", "a b;$(c)", ""]));
        assert!(valid(&[&crate::native("/opt/pi")]));
        for bad in ["", "-c", "./pi", "bin/pi", "pi\n"] {
            assert!(!valid(&[bad]), "{bad:?}");
        }
        assert!(!valid(&[]) && !valid(&["pi", "\u{1b}[A"]));
        assert!(!valid(&["pi"; 257]));
    }

    #[test]
    fn a_program_has_one_name_on_windows() {
        for path in [
            "pi",
            "PI",
            "pi.cmd",
            r"C:\npm\pi.cmd",
            r"C:\tools\Pi.EXE",
            "C:/tools/pi.bat",
            r"C:\tools/pi.com",
        ] {
            assert_eq!(program_stem(path, true), "pi", "{path}");
        }
        // Only one extension goes, and only one that Windows adds itself.
        assert_eq!(program_stem("grok-1.0.34.exe", true), "grok-1.0.34");
        assert_eq!(program_stem("pi.cmd.exe", true), "pi.cmd");
        assert_eq!(program_stem("pi.ps1", true), "pi.ps1");
        for (path, name) in [
            ("/opt/pi", "pi"),
            ("/opt/Pi.cmd", "Pi.cmd"),
            (r"a\pi.exe", r"a\pi.exe"),
        ] {
            assert_eq!(program_stem(path, false), name);
        }
    }

    #[test]
    fn an_acp_agent_is_the_same_under_both_of_its_names() {
        for (name, program) in [("codex", "codex-acp"), ("claude", "claude-agent-acp")] {
            let [short, long, native] = [
                format!("acp:{name}"),
                format!("acp:{program}"),
                name.to_owned(),
            ]
            .map(|agent| conversation(&agent, ID));
            assert!(short.same(&long) && long.same(&short));
            assert!(!short.same(&native) && !native.same(&long));
        }
        assert!(!conversation("acp:codex", ID).same(&conversation("acp:claude", ID)));
    }

    #[test]
    fn only_plain_ids_become_arguments() {
        assert_eq!(conversation("claude", ID).arguments(), ["--resume", ID]);
        assert_eq!(conversation("codex", ID).arguments(), ["resume", ID]);
        let id = "ses_d55d7fb32ffeH0mDwbp267Tj9H";
        assert_eq!(conversation("opencode", id).arguments(), ["--session", id]);
        assert!(conversation("opencode", id).valid());
        for agent in ["claude", "codex", "opencode", "acp:agy"] {
            assert!(conversation(agent, ID).valid());
            let long = "a".repeat(201);
            let spaced = format!("{ID} --yolo");
            for id in [
                "", "--last", "../x", "a b", "a;b", "$(id)", "a\n", "é", &long, &spaced,
            ] {
                assert!(!conversation(agent, id).valid(), "{agent} {id:?}");
            }
        }
        assert!(conversation("acp:agy", "ses_1").valid());
        let mut agy = conversation("agy", ID);
        assert_eq!(agy.arguments(), ["--conversation", ID]);
        assert!(!agy.valid());
        agy.launcher = false;
        assert!(agy.valid());
        agy.id = "--continue".into();
        assert!(!agy.valid());
        assert!(!conversation("claude", "ses_1").valid());
        assert!(!conversation("acp:--x", ID).valid());
        assert!(!conversation("vim", ID).valid());
        let mut relative = conversation("claude", ID);
        relative.directory = "work".into();
        assert!(!relative.valid());
    }

    #[test]
    fn a_note_is_replaced_whole() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Note::read(dir.path()), None);
        let mut note = Note {
            id: None,
            directory: "/tmp".into(),
            home: Some("/home/a/.claude".into()),
        };
        for id in [None, Some(ID.to_owned())] {
            note.id = id;
            note.write(dir.path()).unwrap();
            assert_eq!(Note::read(dir.path()).as_ref(), Some(&note));
        }
        // The launch writes it again, so a damaged or foreign one never stays.
        for bad in ["", "{\"directory\":", "{\"directory\":4}"] {
            fs::write(dir.path().join(Note::FILE), bad).unwrap();
            assert_eq!(Note::read(dir.path()), None);
            note.write(dir.path()).unwrap();
            assert_eq!(Note::read(dir.path()).as_ref(), Some(&note));
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
