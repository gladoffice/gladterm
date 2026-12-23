//! The saved conversations as a list, for the command line. The files belong
//! to the original programs and are only read.
use super::*;
use crate::chat::Harness;
use gladterm_control::Conversation;

/// Enough for the first records, which name the folder.
const HEAD: u64 = 1024 * 1024;

pub struct Saved {
    pub conversation: Conversation,
    pub transcript: Transcript,
}

impl Saved {
    /// None for a subagent or a file without a conversation.
    fn new(source: &Source) -> Option<Self> {
        let mut file = source.open().ok()?;
        let (harness, id, directory) = match source.agent {
            Agent::Claude => {
                let id = source.file.file_stem()?.to_str()?.to_owned();
                let directory = BufReader::new(file.take(HEAD))
                    .split(b'\n')
                    .map_while(Result::ok)
                    .filter_map(|line| serde_json::from_slice::<Value>(&line).ok())
                    .find_map(|row| row["cwd"].as_str().map(PathBuf::from))?;
                (Harness::Claude, id, directory)
            }
            Agent::Codex => {
                let header = codex_header(&mut file).ok()?;
                if header["source"]["subagent"] != Value::Null {
                    return None;
                }
                let directory = header["cwd"].as_str()?.into();
                (Harness::Codex, header["id"].as_str()?.into(), directory)
            }
        };
        let conversation = Conversation {
            agent: harness.program().into(),
            id,
            argv: vec![],
            directory,
            launcher: true,
        };
        conversation.valid().then(|| Self {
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

fn all(harness: Option<Harness>, cancelled: &AtomicBool) -> Vec<Source> {
    let (claude, codex) = homes();
    let claude = claude.filter(|_| harness != Some(Harness::Codex));
    let codex = codex.filter(|_| harness != Some(Harness::Claude));
    let mut report = Report::default();
    sources(claude.as_deref(), codex.as_deref(), cancelled, &mut report)
}

/// The most recently changed conversations first, read one at a time.
pub fn list<'a>(
    harness: Option<Harness>,
    root: Option<&'a Path>,
    cancelled: &AtomicBool,
) -> impl Iterator<Item = Saved> + use<'a> {
    all(harness, cancelled)
        .into_iter()
        .filter_map(|source| Saved::new(&source))
        .filter(move |saved| root.is_none_or(|root| saved.conversation.directory.starts_with(root)))
}

/// Find conversations by their exact IDs with one look at the folders.
pub fn find(ids: &[&str], cancelled: &AtomicBool) -> Vec<Saved> {
    if ids.is_empty() {
        return vec![];
    }
    all(None, cancelled)
        .into_iter()
        .filter(|source| {
            // Codex puts the date in front of the ID.
            let name = source.file.file_stem().and_then(|name| name.to_str());
            name.is_some_and(|name| ids.iter().any(|id| name.ends_with(id)))
        })
        .filter_map(|source| Saved::new(&source))
        .filter(|saved| ids.contains(&saved.conversation.id.as_str()))
        .collect()
}
