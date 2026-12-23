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
    _find: Option<Task<()>>,
}

fn host(mounts: Vec<Mount>, root: &Path) -> Option<String> {
    mounts
        .into_iter()
        .filter(|mount| root.starts_with(&mount.path))
        .max_by_key(|mount| mount.path.as_os_str().len())
        .map(|mount| mount.host)
}

impl Views {
    /// Look up the mount once for each folder, only while a pane is drawn.
    pub(super) fn find_place(&mut self, cx: &mut Context<Self>) {
        if self.kind == Kind::Editor || self.place.as_ref().is_some_and(|p| p.root == self.root) {
            return;
        }
        let root = self.root.clone();
        let job = cx.background_spawn(async move { host(mounts::folders(), &root) });
        self.place = Some(Place {
            root: self.root.clone(),
            mount: None,
            _find: Some(cx.spawn(async move |this, cx| {
                if let Some(mount) = job.await {
                    let _ = this.update(cx, |v, cx| {
                        if let Some(place) = &mut v.place {
                            place.mount = Some(mount);
                        }
                        cx.notify();
                    });
                }
            })),
        });
    }

    pub(super) fn remote(&self) -> bool {
        self.mount().is_some()
    }

    pub(super) fn place(&self) -> &str {
        self.mount().unwrap_or(tr("This computer"))
    }

    fn mount(&self) -> Option<&str> {
        self.place.as_ref()?.mount.as_deref()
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
