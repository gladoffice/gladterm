//! The local drives that Settings offers for a file index.
use crate::platform::files;
use std::{
    io,
    path::{Path, PathBuf},
};

/// Leave out what the given rule calls sensitive.
pub fn local(sensitive: fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    let users = std::env::home_dir().and_then(|home| home.parent().map(Path::to_owned));
    let mut paths: Vec<_> = files::local_drives()
        .into_iter()
        .map(|drive| match &users {
            // The rest of this drive belongs to the system.
            Some(users) if users.starts_with(&drive) => users.clone(),
            _ => drive,
        })
        .filter(|path| !sensitive(path))
        .collect();
    paths.sort_unstable();
    Ok(paths)
}
