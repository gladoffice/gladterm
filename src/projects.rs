//! The repository of a folder, for the groups in Sessions. A folder can be on a
//! mount that does not answer, so a few threads of their own look for it.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// An older answer is still used while a thread looks again.
const FRESH: Duration = Duration::from_secs(30);
/// How long a list waits for folders that nobody asked about before.
const PATIENCE: Duration = Duration::from_millis(200);
/// Mounts that do not answer can hold no more threads than this.
const THREADS: usize = 4;

struct Known {
    since: Instant,
    /// Whether a thread looks for it or will.
    pending: bool,
    root: Option<Option<PathBuf>>,
}

#[derive(Default)]
struct State {
    known: HashMap<PathBuf, Known>,
    queue: Vec<PathBuf>,
    threads: usize,
}

#[derive(Clone, Default)]
pub struct Projects(Arc<Mutex<State>>);

/// The same rule as Files: the nearest folder with `.git`, which is a file in a
/// linked worktree or a submodule.
fn repository(folder: &Path) -> Option<PathBuf> {
    let found = |dir: &&Path| {
        let entry = dir.join(".git").symlink_metadata();
        entry.is_ok_and(|entry| entry.is_dir() || entry.is_file())
    };
    folder.ancestors().find(found).map(Path::to_owned)
}

impl Projects {
    /// Find the repositories of these folders and forget all others. One that
    /// takes too long is missing now and there the next time.
    pub async fn find(&self, folders: HashSet<PathBuf>) -> HashMap<PathBuf, PathBuf> {
        self.request(&folders);
        while self.waits(&folders) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let state = self.0.lock().unwrap();
        folders
            .into_iter()
            .filter_map(|folder| {
                let root = state.known.get(&folder)?.root.clone()??;
                Some((folder, root))
            })
            .collect()
    }

    fn request(&self, folders: &HashSet<PathBuf>) {
        let mut guard = self.0.lock().unwrap();
        let state = &mut *guard;
        state
            .known
            .retain(|folder, known| known.pending || folders.contains(folder));
        let now = Instant::now();
        for folder in folders {
            let known = state.known.entry(folder.clone()).or_insert(Known {
                since: now,
                pending: false,
                root: None,
            });
            let old = known.root.is_none() || known.since.elapsed() > FRESH;
            if old && !known.pending {
                known.pending = true;
                known.since = now;
                state.queue.push(folder.clone());
            }
        }
        for _ in state.threads..THREADS.min(state.threads + state.queue.len()) {
            state.threads += 1;
            let projects = self.clone();
            tokio::task::spawn_blocking(move || projects.work());
        }
    }

    fn work(&self) {
        let mut state = self.0.lock().unwrap();
        while let Some(folder) = state.queue.pop() {
            drop(state);
            let root = repository(&folder);
            state = self.0.lock().unwrap();
            let known = Known {
                since: Instant::now(),
                pending: false,
                root: Some(root),
            };
            state.known.insert(folder, known);
        }
        state.threads -= 1;
    }

    /// Only a folder without any answer is worth a short wait, and only once.
    fn waits(&self, folders: &HashSet<PathBuf>) -> bool {
        let state = self.0.lock().unwrap();
        folders.iter().any(|folder| {
            let known = state.known.get(folder);
            known.is_some_and(|known| known.root.is_none() && known.since.elapsed() < PATIENCE)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn set<const N: usize>(folders: [&PathBuf; N]) -> HashSet<PathBuf> {
        folders.into_iter().cloned().collect()
    }

    #[tokio::test]
    async fn the_nearest_repository_is_the_project_and_is_read_once() {
        let home = tempfile::tempdir().unwrap();
        let shop = home.path().join("shop");
        let source = shop.join("src/deep");
        let parts = shop.join("vendor/parts");
        let plain = home.path().join("notes");
        for dir in [&shop.join(".git"), &source, &parts, &plain] {
            fs::create_dir_all(dir).unwrap();
        }
        // A linked worktree or a submodule has a file.
        fs::write(parts.join(".git"), "gitdir: elsewhere").unwrap();

        let projects = Projects::default();
        let all = set([&source, &parts, &plain]);
        let found = projects.find(all.clone()).await;
        assert_eq!(found[&source], shop);
        assert_eq!(found[&parts], parts);
        assert!(!found.contains_key(&plain));

        // The second list reads no folder.
        fs::remove_dir(shop.join(".git")).unwrap();
        assert_eq!(projects.find(all).await[&source], shop);
        // A folder that nobody is in any more is forgotten and read again.
        projects.find(set([&plain])).await;
        assert!(!projects.find(set([&source])).await.contains_key(&source));
    }

    #[tokio::test]
    async fn a_folder_that_does_not_answer_delays_one_list_only() {
        let projects = Projects::default();
        let dead = PathBuf::from("/dead");
        // As if every thread waited for a mount.
        projects.0.lock().unwrap().threads = THREADS;
        let start = Instant::now();
        assert!(projects.find(set([&dead])).await.is_empty());
        assert!(start.elapsed() >= PATIENCE);
        assert!(!projects.waits(&set([&dead])));
        assert_eq!(projects.0.lock().unwrap().queue.len(), 1);
        assert!(projects.find(set([&dead])).await.is_empty());
        assert_eq!(projects.0.lock().unwrap().queue.len(), 1);
    }
}
