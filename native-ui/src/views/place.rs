//! Which computer the folder of Files or Git is on. A terminal of another host
//! can be in front, so the panes name their own place.
use super::{Kind, UiColors, Views, display_path, tr};
use crate::platform::ssh::mounts::{self, Mount};
use gpui::{Context, Div, Task, div, prelude::*, px, rgb};
use std::path::{Path, PathBuf};

pub(super) struct Place {
    root: PathBuf,
    /// The mounted remote folder that contains the root.
    mount: Option<String>,
    _find: Option<Task<()>>,
}

fn name(mounts: Vec<Mount>, root: &Path) -> Option<String> {
    mounts
        .into_iter()
        .filter(|mount| root.starts_with(&mount.path))
        .max_by_key(|mount| mount.path.as_os_str().len())
        .map(|mount| format!("{}  {}", mount.protocol, mount.label))
}

impl Views {
    /// Look up the mount once for each folder, only while a pane is drawn.
    pub(super) fn find_place(&mut self, cx: &mut Context<Self>) {
        if self.kind == Kind::Editor || self.place.as_ref().is_some_and(|p| p.root == self.root) {
            return;
        }
        let root = self.root.clone();
        let job = cx.background_spawn(async move { name(mounts::folders(), &root) });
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

    pub(super) fn place(&self) -> &str {
        self.place
            .as_ref()
            .and_then(|place| place.mount.as_deref())
            .unwrap_or(tr("This computer"))
    }

    /// The whole folder, which a narrow address field cuts off.
    pub(super) fn address_hint(&self) -> String {
        format!("{}  ·  {}", self.place(), display_path(&self.root))
    }

    /// At the end of a footer.
    pub(super) fn place_mark(&self, ui: UiColors) -> Div {
        div()
            .ml_auto()
            .max_w(px(220.))
            .truncate()
            .text_color(rgb(ui.link))
            .child(self.place().to_owned())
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
            })
            .into()
    };
    let find = |root: &str| name(mounts(), Path::new(root));
    assert_eq!(find("/mnt/a/inner/src").unwrap(), "SSHFS  /mnt/a/inner");
    assert_eq!(find("/mnt/a").unwrap(), "SSHFS  /mnt/a");
    assert_eq!(find("/mnt/ab"), None);
}
