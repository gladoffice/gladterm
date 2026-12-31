//! Files from a file manager or `gladterm edit`. They come to the front with
//! the keyboard. Nothing here runs a file or reaches a terminal.
use super::{Kind, Tabs};
use crate::{
    i18n::{msg, tr},
    platform::{files, window},
    tabs::{control::Answer, cross_window::Landing},
    views::{Open, OpenFile},
};
use anyhow::{Result, anyhow, ensure};
use gladterm_control::commands::{Failure, FilePath, Nothing, edit::InWindow};
use gpui::{Context, Task, Window, prelude::*};
use std::{
    fs::Metadata,
    io,
    path::{Path, PathBuf},
};

/// What a selection holds, and why the first of the others cannot open.
#[derive(Debug, Default, PartialEq)]
struct Sorted {
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
    error: Option<String>,
}

/// Where a path leads and what is there. The Editor does not read a file whose
/// folder is a link. A lost network drive blocks this, so never call it on the
/// thread of the window.
pub(super) fn resolve(path: &Path) -> io::Result<(PathBuf, Metadata)> {
    let real = files::canonicalize(path)?;
    let kind = real.metadata()?;
    Ok((real, kind))
}

/// Look at the disk. A pipe or device could block the Editor.
fn sort(paths: Vec<PathBuf>) -> Sorted {
    let mut sorted = Sorted::default();
    for path in paths {
        let error = match resolve(&path) {
            Ok((real, kind)) if kind.is_dir() => {
                sorted.folders.push(real);
                continue;
            }
            Ok((real, kind)) if kind.is_file() => {
                sorted.files.push(real);
                continue;
            }
            Ok(_) => msg("Cannot open {}.", &[&path.display()]),
            Err(e) => msg("Cannot open {}. {}", &[&path.display(), &e]),
        };
        sorted.error.get_or_insert(error);
    }
    sorted
}

impl Tabs {
    /// The empty window of a desktop that starts only for some files. It never
    /// replaces the saved layout.
    pub fn for_files(
        path: String,
        project: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::blank(crate::tabs::Route::Primary(path), project, true, w, cx)
    }

    /// macOS sends addresses to the running application.
    #[cfg(target_os = "macos")]
    pub(crate) fn open_addresses(addresses: Vec<String>, cx: &mut gpui::App) {
        // From front to back, without minimized windows.
        let mut windows = cx.window_stack().unwrap_or_default();
        windows.extend(cx.windows());
        let Some(main) = windows.iter().find_map(|w| w.downcast::<Self>()) else {
            return;
        };
        let paths = addresses
            .iter()
            .filter_map(|text| gladterm_control::commands::edit::local_path(text).ok())
            .map(PathBuf::from)
            .collect();
        let _ = main.update(cx, |tabs, w, cx| {
            tabs.open_files(paths, None, w, cx).detach();
        });
    }

    pub(in crate::tabs) fn edit_command(
        &mut self,
        request: InWindow,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let InWindow::Paths {
            paths,
            activation_token,
        } = request;
        ensure!(!paths.is_empty(), Failure::usage("Name a file or folder."));
        let paths = paths.into_iter().map(|FilePath(path)| path.into());
        let opened = self.open_files(paths.collect(), activation_token, w, cx);
        let done = cx.spawn(async move |_, _| opened.await.map(|()| Nothing));
        Answer::later(done, cx)
    }

    /// The window also says what it did not open. Nobody sees what a file
    /// manager gets as an answer.
    fn open_files(
        &mut self,
        paths: Vec<PathBuf>,
        token: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let sorted = cx.background_spawn(async move { sort(paths) });
        cx.spawn_in(w, async move |tabs, cx| {
            let sorted = sorted.await;
            tabs.update_in(cx, |tabs, w, cx| {
                window::raise(token, w, cx);
                let error = match tabs.blocked(cx) {
                    Some(reason) => Some(tr(reason).to_owned()),
                    None => {
                        tabs.show_files(sorted.folders, sorted.files, w, cx);
                        sorted.error
                    }
                };
                let result = error.map_or(Ok(()), |error| Err(anyhow!(error)));
                if let Err(e) = &result {
                    tabs.show_result(e.to_string(), cx);
                }
                result
            })?
        })
    }

    /// A file that is open already keeps its place and edits. Everything else
    /// goes to a view on the screen, or to a new tab.
    fn show_files(
        &mut self,
        folders: Vec<PathBuf>,
        documents: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut new = Vec::new();
        for path in documents {
            let Some(item) = self.editor_with(&path, cx) else {
                new.push(path);
                continue;
            };
            self.file_opened(&path, cx);
            let file = OpenFile {
                root: path.parent().unwrap_or(&path).to_owned(),
                path,
                how: Open::Keep,
                location: None,
            };
            self.receive_file(item, None, file, w, cx);
        }
        if !folders.is_empty() || !new.is_empty() {
            let kind = if new.is_empty() {
                Kind::Files
            } else {
                Kind::Editor
            };
            let place = self.place_on_screen(kind);
            self.open_sorted((folders, new), place, w, cx);
        }
    }

    /// The view on the screen that was used last, or a new tab at the end.
    fn place_on_screen(&self, kind: Kind) -> Landing {
        let views = self.views_of(kind).into_iter();
        for item in views.filter(|item| self.tool_visible(item)) {
            if let Some(side) = self.docks.edge(&item) {
                return Landing::Dock(side, item, None);
            }
            if let Some((&key, _)) = self.tools.iter().find(|(_, tool)| **tool == item) {
                return Landing::Pane(key, None);
            }
        }
        Landing::Tab(usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_files_open_without_what_cannot() {
        let home = tempfile::tempdir().unwrap();
        let home = files::canonicalize(home.path()).unwrap();
        let (folder, file) = (home.join("a folder"), home.join("50% 文件.txt"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, "").unwrap();
        files::symlink(&file, home.join("link")).unwrap();
        let missing = home.join("missing");
        let paths = vec![folder.clone(), missing, file.clone(), home.join("link")];
        let sorted = sort(paths);
        assert_eq!(sorted.folders, [folder]);
        assert_eq!(sorted.files, [file.clone(), file]);
        assert!(sorted.error.unwrap().contains("missing"));
        #[cfg(unix)]
        assert!(sort(vec!["/dev/null".into()]).error.is_some());
    }
}
