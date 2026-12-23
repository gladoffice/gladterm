//! `gladterm layout`
use super::{Answer, Order};
use crate::tabs::{
    Tabs,
    workspace::portable::{Layouts, Wish},
};
use anyhow::{Context as _, Result, bail, ensure};
use gladterm_control::{
    commands::{
        Failure, FilePath, Nothing,
        layout::{InWindow, LayoutContent, LayoutEntry, LayoutList, SavedLayout},
    },
    permission::Level,
};
use gpui::{AppContext, Context, Window};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const LARGEST: u64 = 4 * 1024 * 1024;

fn folder() -> Result<PathBuf> {
    Ok(crate::plugin_paths::config_dir()?.join("layouts"))
}

/// A named layout. Its path never appears in messages.
fn named(name: &str) -> Result<PathBuf> {
    ensure!(
        crate::plugin_paths::valid_name(name) && name.len() <= 64,
        Failure::usage(
            "Use a name of up to 64 letters, digits, dots, hyphens and underscores that starts with a letter or a digit."
        )
    );
    Ok(folder()?.join(format!("{name}.json")))
}

enum Place {
    Name(String),
    File(PathBuf),
}

impl Place {
    fn choose(name: Option<String>, file: Option<FilePath>) -> Result<Option<Self>> {
        Ok(match (name, file) {
            (Some(_), Some(_)) => {
                return Err(Failure::usage("Use a name or --file, not both.").into());
            }
            (Some(name), None) => {
                named(&name)?;
                Some(Self::Name(name))
            }
            (None, Some(file)) => Some(Self::File(file.0.into())),
            (None, None) => None,
        })
    }

    fn needed(name: Option<String>, file: Option<FilePath>) -> Result<Self> {
        Self::choose(name, file)?
            .ok_or_else(|| Failure::usage("Give a name from layout list or --file FILE.").into())
    }

    fn missing(&self) -> Failure {
        Failure::missing(match self {
            Self::Name(name) => format!("No layout {name:?}. See layout list."),
            Self::File(_) => "This file does not exist.".into(),
        })
    }

    fn path(&self) -> Result<PathBuf> {
        match self {
            Self::Name(name) => named(name),
            Self::File(path) => Ok(path.clone()),
        }
    }

    fn read(&self) -> Result<Layouts> {
        read(&self.path()?).map_err(|e| {
            let missing = e
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == ErrorKind::NotFound);
            if missing { self.missing().into() } else { e }
        })
    }

    fn write(&self, data: &[u8], replace: bool) -> Result<()> {
        let path = self.path()?;
        let dir = path.parent().context("Choose a file in a folder.")?;
        if matches!(self, Self::Name(_)) {
            fs::create_dir_all(dir)?;
        }
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(data)?;
        file.write_all(b"\n")?;
        if replace {
            file.persist(path)?;
            return Ok(());
        }
        match file.persist_noclobber(path) {
            Ok(_) => Ok(()),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                bail!("It exists already. Use --replace to overwrite it.")
            }
            Err(e) => Err(e.error.into()),
        }
    }
}

fn read(path: &Path) -> Result<Layouts> {
    // Opening a pipe or a device could wait forever.
    ensure!(fs::metadata(path)?.is_file(), "Choose a regular file.");
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(LARGEST + 1)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 <= LARGEST,
        "This file is too large for a layout."
    );
    Layouts::parse(&data)
}

fn list() -> Result<LayoutList> {
    let entries = match fs::read_dir(folder()?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(LayoutList { layouts: vec![] }),
        Err(e) => return Err(e.into()),
    };
    let mut layouts = Vec::new();
    for entry in entries {
        let entry = entry?;
        let file = entry.file_name();
        let Some(name) = file.to_str().and_then(|name| name.strip_suffix(".json")) else {
            continue;
        };
        if named(name).is_err() {
            continue;
        }
        let time = entry.metadata().and_then(|meta| meta.modified()).ok();
        let layout = read(&entry.path()).ok();
        layouts.push(LayoutEntry {
            name: name.to_owned(),
            saved: time
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|time| time.as_secs()),
            windows: layout.as_ref().map(Layouts::windows),
            panes: layout.as_ref().map(Layouts::panes),
        });
    }
    layouts.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(LayoutList { layouts })
}

impl Tabs {
    pub(super) fn layout_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Save {
                name,
                file,
                all,
                replace,
            } => {
                let place = Place::choose(name, file)?;
                ensure!(
                    place.is_some() || !replace,
                    Failure::usage("Use --replace with a name or --file.")
                );
                // The window writes with the user's rights, not the caller's. The
                // permission for --replace is already checked.
                let permit = (!replace && matches!(place, Some(Place::File(_))))
                    .then(|| self.permit(order, Level::Input, None, w, cx))
                    .transpose()?;
                let layouts = self.describe_layouts(all, w, cx)?;
                let work = cx.spawn(async move |_, cx| {
                    if let Some(permit) = permit {
                        permit.await?;
                    }
                    let (layouts, omitted) = layouts.await?;
                    let (windows, panes) = (layouts.windows(), layouts.panes());
                    let mut layout = Some(layouts.json()?);
                    let (mut name, mut file) = (None, None);
                    if let Some(place) = place {
                        let data = layout.take().unwrap();
                        let place = cx
                            .background_spawn(async move {
                                place.write(format!("{data:#}").as_bytes(), replace)?;
                                Ok::<_, anyhow::Error>(place)
                            })
                            .await?;
                        match place {
                            Place::Name(text) => name = Some(text),
                            Place::File(path) => file = Some(path.to_string_lossy().into_owned()),
                        }
                    }
                    Ok(SavedLayout {
                        name,
                        file,
                        windows,
                        panes,
                        omitted,
                        layout,
                    })
                });
                Answer::later(work, cx)
            }
            InWindow::List {} => Answer::background(async { list() }, cx),
            InWindow::Show { name, file } => {
                let place = Place::needed(name, file)?;
                let permit = matches!(place, Place::File(_))
                    .then(|| self.permit(order, Level::Read, None, w, cx))
                    .transpose()?;
                let work = cx.spawn(async move |_, cx| {
                    if let Some(permit) = permit {
                        permit.await?;
                    }
                    cx.background_spawn(async move {
                        Ok(LayoutContent {
                            layout: place.read()?.json()?,
                        })
                    })
                    .await
                });
                Answer::later(work, cx)
            }
            InWindow::Restore {
                name,
                file,
                dry_run,
                only,
                here,
                replace,
            } => {
                let place = Place::needed(name, file)?;
                let wish = Wish {
                    dry_run,
                    only,
                    here: here || replace,
                    replace,
                    focus: order.focus,
                };
                // A dry run needs no permission itself, but it shows what is in the file.
                let permit = (dry_run && matches!(place, Place::File(_)))
                    .then(|| self.permit(order, Level::Read, None, w, cx))
                    .transpose()?;
                let work = cx.spawn_in(w, async move |tabs, cx| {
                    if let Some(permit) = permit {
                        permit.await?;
                    }
                    let layouts = cx.background_spawn(async move { place.read() }).await?;
                    tabs.update_in(cx, |tabs, w, cx| tabs.restore_layouts(layouts, wish, w, cx))??
                        .await
                });
                Answer::later(work, cx)
            }
            InWindow::Delete { name } => {
                let path = named(&name)?;
                Answer::background(
                    async move {
                        fs::remove_file(path).map_err(|e| {
                            if e.kind() == ErrorKind::NotFound {
                                Place::Name(name).missing().into()
                            } else {
                                anyhow::Error::from(e)
                            }
                        })?;
                        Ok(Nothing)
                    },
                    cx,
                )
            }
            InWindow::Reset { yes } => {
                ensure!(
                    yes,
                    Failure::usage(
                        "This removes splits, other tabs and views from the window. Add --yes to confirm."
                    )
                );
                let sidebar = cx.global::<crate::theme::Preferences>().default_sidebar;
                self.reset_layout(sidebar, w, cx)?;
                Answer::now(Nothing)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_name_is_never_a_path() {
        assert!(named("Work-2.a").is_ok());
        for bad in ["", "../x", "a/b", ".x", "-x", "a b", &"a".repeat(65)] {
            assert!(named(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_file_is_replaced_only_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let place = Place::File(dir.path().join("a.json"));
        place.write(b"1", false).unwrap();
        assert!(place.write(b"2", false).is_err());
        place.write(b"3", true).unwrap();
        assert_eq!(fs::read(place.path().unwrap()).unwrap(), b"3\n");
        let missing = Place::File(dir.path().join("b.json")).read().err().unwrap();
        assert_eq!(
            missing.downcast::<Failure>().unwrap().code,
            gladterm_control::commands::Code::Missing
        );
    }
}
