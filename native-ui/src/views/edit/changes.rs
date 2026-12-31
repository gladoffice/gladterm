//! Compare the unsaved rope with the staged blob in memory. A split editor
//! shares one cancellable job and one cached index entry across its views.
use super::{
    Buffer, Views,
    shared::{Document, Update},
};
use crate::{platform::process, views::data::git};
use gpui::{AppContext, Context, Task};
use similar::{DiffTag, TextDiff};
use std::{
    ffi::OsString,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

// This budget applies only to optional gutter decoration. In particular,
// opening or editing a larger file never materializes the rope as a String.
const MAX_BYTES: usize = 1024 * 1024;
const MAX_ROWS: usize = 32_768;

pub(super) type GutterChanges = Arc<[(Range<usize>, usize)]>;

#[derive(Default)]
pub(super) struct Changes {
    cached: Option<Baseline>,
    task: Option<Task<()>>,
    decorated: bool,
}

#[derive(Clone)]
struct Baseline {
    path: PathBuf,
    loaded: Instant,
    text: Option<Arc<str>>,
}

fn indexed(path: &Path) -> Option<Arc<str>> {
    let dir = path.parent()?;
    if !dir.ancestors().any(|d| d.join(".git").exists()) {
        return None;
    }
    let mut spec = OsString::from(":./");
    spec.push(path.file_name()?);
    let mut cmd = git::git(dir);
    cmd.args(["cat-file", "blob"]).arg(spec);
    let (bytes, truncated) =
        git::run_limited(&mut cmd, false, MAX_BYTES, process::PATIENCE).ok()?;
    if truncated || bytes.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()?;
    // For a file in Git LFS, the index has only its pointer.
    if text.starts_with(git::LFS_POINTER) && git::is_pointer(&text.lines().collect::<Vec<_>>()) {
        return None;
    }
    (text.lines().take(MAX_ROWS + 1).count() <= MAX_ROWS)
        .then(|| Arc::from(text.replace("\r\n", "\n")))
}

fn compare(old: &str, text: &crop::Rope) -> GutterChanges {
    if text == old {
        return Arc::default();
    }
    let draft = text.to_string().replace("\r\n", "\n");
    let limit = Duration::from_millis(75);
    let start = Instant::now();
    let diff = TextDiff::configure().timeout(limit).diff_lines(old, &draft);
    if start.elapsed() >= limit {
        return Arc::default();
    }
    diff.ops()
        .iter()
        .filter(|op| op.tag() != DiffTag::Equal)
        .map(|op| (op.new_range(), op.old_range().len()))
        .collect()
}

impl Document {
    pub(super) fn schedule_changes(
        self: &Rc<Self>,
        path: &Path,
        buffer: &Buffer,
        refresh: bool,
        cx: &mut Context<Views>,
    ) {
        if self.original.borrow().page.is_some() {
            return;
        }
        let Buffer::Code(draft) = buffer else { return };
        let text = draft.read(cx).file().clone();
        let mut state = self.changes.borrow_mut();
        if text.byte_len() > MAX_BYTES || text.line_len() > MAX_ROWS {
            if state.decorated {
                self.emit(Update::Changes(Arc::default()), cx);
            }
            *state = Changes::default();
            return;
        }
        // A keystroke can replace the pending refresh before its timer fires.
        // Invalidate now so that the replacement cannot reuse the old index.
        if refresh {
            state.cached = None;
        }
        let cached = state
            .cached
            .as_ref()
            .filter(|b| b.path == path && b.loaded.elapsed() < Duration::from_secs(5))
            .cloned();
        if cached.as_ref().is_some_and(|b| b.text.is_none()) {
            return;
        }
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let path = path.to_owned();
        let job = cx.background_spawn(async move {
            async_io::Timer::after(Duration::from_millis(180)).await;
            process::cancelable(flag, || {
                if process::load_canceled() {
                    return None;
                }
                let base = cached.unwrap_or_else(|| Baseline {
                    text: indexed(&path),
                    path,
                    loaded: Instant::now(),
                });
                let marks = base
                    .text
                    .as_ref()
                    .map(|old| compare(old, &text))
                    .unwrap_or_default();
                Some((base, marks))
            })
        });
        let document = Rc::downgrade(self);
        state.task = Some(cx.spawn(async move |_, cx| {
            let _cancel = cancel;
            let Some((base, marks)) = job.await else {
                return;
            };
            let Some(document) = document.upgrade() else {
                return;
            };
            let mut state = document.changes.borrow_mut();
            state.cached = Some(base);
            if state.decorated || !marks.is_empty() {
                state.decorated = !marks.is_empty();
                drop(state);
                cx.update(|cx| document.emit(Update::Changes(marks), cx));
            }
        }));
    }
}

impl Views {
    pub(in crate::views) fn refresh_git_changes(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.file.as_deref()
            && let Some(edit) = self.document_at(path)
        {
            edit.document.schedule_changes(path, &edit.buffer, true, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn compares_an_unsaved_draft_to_the_index_not_head_or_the_saved_file() {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        fs::create_dir(root.join("src")).unwrap();
        let file = root.join("src/draft [1].rs");
        fs::write(&file, "first\nold\nsecond\nremoved\nlast\n").unwrap();
        for args in [["init", "-q"], ["add", "."]] {
            assert!(
                Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        fs::write(&file, "saved version\n").unwrap();
        let baseline = indexed(&file).unwrap();
        let draft = crop::Rope::from("new\r\nfirst\r\nchanged\r\nsecond\r\nlast\r\n");
        assert_eq!(
            &*compare(&baseline, &draft),
            &[(0..1, 0), (2..3, 1), (4..4, 1)]
        );
        assert_eq!(fs::read_to_string(file).unwrap(), "saved version\n");
        assert!(indexed(&root.join("unknown.rs")).is_none());
        let pointer = format!("{}\noid sha256:{:064}\nsize 4\n", git::LFS_POINTER, 0);
        fs::write(root.join("table.csv"), pointer).unwrap();
        let add = ["add", "table.csv"];
        let added = Command::new("git").current_dir(root).args(add).status();
        assert!(added.unwrap().success());
        assert!(indexed(&root.join("table.csv")).is_none());
    }
}
