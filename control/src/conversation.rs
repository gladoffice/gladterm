//! Which conversation an agent shows. A launcher notes the ID its agent
//! reports, and the desktop saves it to continue there after a restart.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    io::Read,
    path::{Path, PathBuf},
};

/// The file next to the event log with what the agent waits for right now.
pub const REQUESTS: &str = "requests.json";

/// A small file next to the event log of one launch. It holds no messages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Missing until there is something to continue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub directory: PathBuf,
}

impl Note {
    const FILE: &str = "conversation.json";

    pub fn read(events: &Path) -> Option<Self> {
        Self::load(&events.join(Self::FILE)).ok()
    }

    fn load(path: &Path) -> io::Result<Self> {
        let file = fs::File::open(path)?;
        let mut bytes = vec![];
        file.take(16 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 16 * 1024 || !bytes.trim_ascii_start().starts_with(b"{") {
            return Err(io::Error::other(
                "Invalid conversation note. Check Terminal.",
            ));
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Replace the note in one step. A reader never sees half of it.
    pub fn write(&self, events: &Path) -> io::Result<()> {
        let path = events.join(Self::FILE);
        crate::check_replace(&path)?;
        if let Err(e) = Self::load(&path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        let next = events.join(format!("{}.{}", Self::FILE, std::process::id()));
        fs::write(&next, serde_json::to_vec(self)?)?;
        fs::rename(next, path)
    }
}

/// Everything needed to continue one conversation with its own program.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Conversation {
    /// `claude`, `codex`, `opencode`, `acp:NAME` or `program`.
    pub agent: String,
    /// The entry in Settings that started it, or `acp:NAME`. Empty for a typed
    /// command.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry: String,
    /// The arguments of that entry skipped permission prompts.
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
                "program" => self.id.is_empty() && !self.launcher && plain_program(&self.argv),
                _ => {
                    self.argv.is_empty()
                        && self.acp().is_some_and(plain)
                        && self.launcher
                        && plain(&self.id)
                }
            }
    }

    pub fn same(&self, other: &Self) -> bool {
        self.agent == other.agent
            && self.id == other.id
            && self.argv == other.argv
            && (self.argv.is_empty() || self.directory == other.directory)
    }

    /// The arguments with which the original program continues.
    pub fn arguments(&self) -> [&str; 2] {
        let command = match self.agent.as_str() {
            "codex" => "resume",
            "opencode" => "--session",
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
        assert!(!conversation("claude", "ses_1").valid());
        assert!(!conversation("acp:--x", ID).valid());
        assert!(!conversation("vim", ID).valid());
        let mut relative = conversation("claude", ID);
        relative.directory = "work".into();
        assert!(!relative.valid());
    }

    #[test]
    fn upgrade_preserves_an_unusable_conversation_note() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conversation.json");
        let alpha = br#"{"id":"demo","directory":"/work"}"#;
        fs::write(&path, alpha).unwrap();
        let mut note = Note::read(dir.path()).unwrap();
        assert_eq!(note.id.as_deref(), Some("demo"));
        note.id = Some("next".into());
        note.write(dir.path()).unwrap();
        let mut data = serde_json::to_value(&note).unwrap();
        data["future"] = true.into();
        fs::write(&path, data.to_string()).unwrap();
        assert_eq!(Note::read(dir.path()), Some(note.clone()));
        for bad in [
            b"".as_slice(),
            b"broken",
            &alpha[..12],
            br#"["demo","/work"]"#,
            br#"{"directory":4}"#,
        ] {
            fs::write(&path, bad).unwrap();
            assert!(Note::read(dir.path()).is_none());
            assert!(note.write(dir.path()).is_err());
            assert_eq!(fs::read(&path).unwrap(), bad);
        }
        fs::write(&path, alpha).unwrap();
        let mut mode = path.metadata().unwrap().permissions();
        mode.set_readonly(true);
        fs::set_permissions(&path, mode).unwrap();
        assert!(note.write(dir.path()).is_err());
        assert_eq!(fs::read(&path).unwrap(), alpha);
    }

    #[test]
    fn a_note_is_replaced_whole() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Note::read(dir.path()), None);
        let mut note = Note {
            id: None,
            directory: "/tmp".into(),
        };
        for id in [None, Some(ID.to_owned())] {
            note.id = id;
            note.write(dir.path()).unwrap();
            assert_eq!(Note::read(dir.path()).as_ref(), Some(&note));
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
