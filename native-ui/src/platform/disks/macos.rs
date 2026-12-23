//! The local volumes that Settings offers for a file index.
use crate::platform::files;
use std::{
    io,
    path::{Path, PathBuf},
};

/// Leave out what the given rule calls sensitive.
pub fn local(sensitive: fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    let mut paths: Vec<_> = files::mounts()?
        .into_iter()
        .filter(|mount| mount.local && mount.path.starts_with("/Volumes"))
        .map(|mount| mount.path)
        .filter(|path| !sensitive(path))
        .collect();
    // The startup disk keeps the system on a separate, read-only volume.
    paths.push("/Users".into());
    paths.sort_unstable();
    Ok(paths)
}
