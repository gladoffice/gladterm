//! The saved conversations as a list, for the command line. The files belong
//! to the original programs and are only read.
use super::*;
use gladterm_control::Conversation;

/// The first records name the folder. The first one past this is the last to
/// read for it.
const HEAD: u64 = 1024 * 1024;

pub struct Saved {
    pub agent: Agent,
    pub conversation: Conversation,
    pub transcript: Transcript,
}

impl Saved {
    /// None for a subagent or a file without a conversation.
    fn new(source: &Source) -> Option<Self> {
        let (agent, id, directory) = match source.agent {
            Agent::Claude => {
                let id = source.file.file_stem()?.to_str()?.to_owned();
                let mut directory = None;
                let mut start = 0;
                let never = AtomicBool::new(false);
                // The first message can hold several megabytes of pictures.
                let visit = |next, line: Option<&[u8]>| {
                    directory = line
                        .and_then(|line| gladterm_control::json::parse::<Value>(line).ok())
                        .and_then(|row| row["cwd"].as_str().map(PathBuf::from));
                    let more = directory.is_none() && start < HEAD;
                    start = next;
                    more
                };
                source.open().ok()?.newer(0, &never, visit).ok()?;
                (source.agent.program().to_owned(), id, directory?)
            }
            Agent::Codex => {
                let header = codex_header(&mut source.open().ok()?).ok()?;
                if header["source"]["subagent"] != Value::Null {
                    return None;
                }
                let directory = header["cwd"].as_str()?.into();
                let id = header["id"].as_str()?.into();
                (source.agent.program().to_owned(), id, directory)
            }
            // Only Chat over ACP continues these.
            Agent::OpenCode | Agent::Antigravity => {
                let known = source.known.as_ref().filter(|known| !known.subagent)?;
                let agent = format!("acp:{}", source.agent.program());
                (
                    agent,
                    source.session()?.into(),
                    known.folders.first()?.clone(),
                )
            }
        };
        let conversation = Conversation {
            agent,
            entry: String::new(),
            unasked: false,
            id,
            argv: vec![],
            directory,
            launcher: true,
        };
        conversation.valid().then(|| Self {
            agent: source.agent,
            conversation,
            transcript: Transcript::Saved(source.clone()),
        })
    }

    pub fn info(&self, cancelled: &AtomicBool) -> Info {
        let reader = Reader::whole(self.transcript.clone());
        let mut info = reader.info(cancelled).unwrap_or_default();
        if info.title.is_none()
            && let Ok(page) = reader.newer(0, cancelled)
        {
            // Without a title the first prompt says what it is about.
            let prompt = page.entries.iter().find(|entry| entry.role == Role::User);
            info.title = prompt.map(|entry| excerpt(&entry.text, 0));
        }
        info
    }
}

/// The most recently changed conversations first, read one at a time. Also
/// tells why those of an agent are missing.
pub fn list(
    agent: Option<Agent>,
    root: Option<&Path>,
    cancelled: &AtomicBool,
) -> (impl Iterator<Item = Saved> + use<>, Option<Problem>) {
    let homes = Homes::new();
    let homes = match agent {
        Some(agent) => homes.only(agent),
        None => homes,
    };
    list_in(&homes, root, cancelled)
}

pub(super) fn list_in(
    homes: &Homes,
    root: Option<&Path>,
    cancelled: &AtomicBool,
) -> (impl Iterator<Item = Saved> + use<>, Option<Problem>) {
    let mut report = Report::default();
    let roots = root.map(places);
    let list = sources(homes, cancelled, &mut report)
        .into_iter()
        .filter_map(|source| Saved::new(&source))
        .filter(move |saved| {
            let folder = &saved.conversation.directory;
            roots.as_ref().is_none_or(|roots| within(folder, roots))
        });
    (list, report.problem)
}

/// The messages in this transcript of Antigravity. There is no file before the
/// first message, such as after `/new`.
pub fn antigravity(log: &Path) -> Option<Transcript> {
    if log
        .symlink_metadata()
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return Some(Transcript::Held(Arc::default()));
    }
    let root = log.ancestors().nth(4)?;
    Some(Transcript::Saved(Source {
        agent: Agent::Antigravity,
        root: root.into(),
        file: log.strip_prefix(root).ok()?.into(),
        modified: SystemTime::UNIX_EPOCH,
        known: None,
    }))
}

/// Find conversations by their exact IDs with one look at the folders.
pub fn find(ids: &[&str], cancelled: &AtomicBool) -> Vec<Saved> {
    find_in(&Homes::new(), ids, cancelled)
}

pub(super) fn find_in(homes: &Homes, ids: &[&str], cancelled: &AtomicBool) -> Vec<Saved> {
    if ids.is_empty() {
        return vec![];
    }
    sources(homes, cancelled, &mut Report::default())
        .into_iter()
        .filter(|source| {
            // Codex puts the date in front of the ID.
            let name = source.name();
            ids.iter().any(|id| name.ends_with(id))
        })
        .filter_map(|source| Saved::new(&source))
        .filter(|saved| ids.contains(&saved.conversation.id.as_str()))
        .collect()
}
