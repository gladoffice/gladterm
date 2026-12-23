//! Which computer the folder of Files or Git is on. A terminal of another host
//! can be in front, so the panes name their own place.
use super::{Kind, Views, tr};
use crate::platform::ssh::mounts::{self, Mount};
use gpui::{AppContext, Context, Task};
use std::path::{Path, PathBuf};

pub(super) struct Place {
    root: PathBuf,
    /// The host of the mounted remote folder that contains the root.
    mount: Option<String>,
    known: bool,
    /// A mount may have come or gone since.
    stale: bool,
    find: Option<Task<()>>,
}

fn host(mounts: Vec<Mount>, root: &Path) -> Option<String> {
    mounts
        .into_iter()
        .filter(|mount| root.starts_with(&mount.path))
        .max_by_key(|mount| mount.path.as_os_str().len())
        .map(|mount| mount.host)
}

impl Views {
    /// Look up the mount for a new folder, after Refresh and when the pane comes
    /// back. The last answer for the same folder stays until the next one.
    pub(super) fn find_place(&mut self, cx: &mut Context<Self>) {
        if self.kind == Kind::Editor {
            return;
        }
        let last = self.place.take().filter(|place| place.root == self.root);
        let (mount, known) = match last {
            Some(place) if place.find.is_some() || !place.stale => {
                self.place = Some(place);
                return;
            }
            Some(place) => (place.mount, place.known),
            None => (None, false),
        };
        let root = self.root.clone();
        let job = cx.background_spawn(async move { host(mounts::folders(), &root) });
        self.place = Some(Place {
            root: self.root.clone(),
            mount,
            known,
            stale: false,
            find: Some(cx.spawn(async move |this, cx| {
                let mount = job.await;
                let _ = this.update(cx, |v, cx| {
                    if let Some(place) = &mut v.place {
                        place.find = None;
                        place.known = true;
                        place.mount = mount;
                        cx.notify();
                    }
                });
            })),
        });
    }

    pub(super) fn recheck_place(&mut self) {
        if let Some(place) = &mut self.place {
            place.stale = true;
        }
    }

    pub(super) fn remote(&self) -> bool {
        self.place.as_ref().is_some_and(|p| p.mount.is_some())
    }

    /// The computer, once it is known.
    pub(super) fn place(&self) -> Option<&str> {
        let place = self.place.as_ref().filter(|place| place.known)?;
        Some(place.mount.as_deref().unwrap_or(tr("This computer")))
    }
}

#[test]
fn a_folder_belongs_to_the_closest_mount() {
    let mounts = || {
        ["/mnt/a", "/mnt/a/inner"]
            .map(|path| Mount {
                path: path.into(),
                protocol: "SSHFS",
                label: path.into(),
                host: path[5..].into(),
            })
            .into()
    };
    let find = |root: &str| host(mounts(), Path::new(root));
    assert_eq!(find("/mnt/a/inner/src").unwrap(), "a/inner");
    assert_eq!(find("/mnt/a").unwrap(), "a");
    assert_eq!(find("/mnt/ab"), None);
}
