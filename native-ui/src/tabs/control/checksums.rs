//! `gladterm file checksum` and `gladterm file verify-checksums`. They run in
//! the background.
use super::theme::export_target;
use crate::{
    checksums::{self, Algorithm, Entry, folder_of, gather, of_file, read_list},
    views::control::{existing_folder, listed, unavailable},
};
use gladterm_control::commands::{
    Code, Failure,
    file::{Checksums, FileChecksums, Verdict, Verification, VerifiedFile},
};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::atomic::AtomicU64,
};

/// Without a name, SHA-256.
pub(super) fn algorithms(names: &[String]) -> Result<Vec<Algorithm>, Failure> {
    let mut found = Vec::new();
    for name in names {
        let one = Algorithm::named(name).ok_or_else(|| {
            let known: Vec<_> = Algorithm::ALL.iter().map(|one| one.name()).collect();
            Failure::usage(format!(
                "Unknown algorithm {name:?}. Use one of {}.",
                known.join(", ")
            ))
        })?;
        if !found.contains(&one) {
            found.push(one);
        }
    }
    if found.is_empty() {
        found.push(Algorithm::Sha256);
    }
    Ok(found)
}

/// `gather` leaves out links and devices, but nobody may miss one that they named.
fn chosen(paths: &[PathBuf]) -> Result<Vec<PathBuf>, Failure> {
    let real = paths.iter().map(|path| {
        let real = listed(path)?;
        let info = real.symlink_metadata()?;
        if info.is_file() || info.is_dir() {
            return Ok(real);
        }
        Err(Failure::usage(format!(
            "{} is no regular file or folder. Links are not followed.",
            path.display()
        )))
    });
    real.collect()
}

/// `save` is the file for the list and whether it may replace another one.
pub(super) fn calculate(
    paths: &[PathBuf],
    algorithms: &[Algorithm],
    save: Option<(PathBuf, bool)>,
) -> Result<Checksums, Failure> {
    let paths = chosen(paths)?;
    let mut folder = folder_of(&paths).ok_or_else(|| Failure::usage("Choose files or folders."))?;
    // Refuse before the long work.
    let (save, old) = match save {
        Some((path, replace)) => {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(Failure::usage("--save needs the name of a file."));
            };
            let path = existing_folder(parent)?.join(name);
            let old = checksums::previous_list(&path)?;
            export_target(&path, replace)?;
            (Some((path, replace)), old)
        }
        None => (None, None),
    };
    let mut items = gather(folder, &paths)?;
    // The list cannot name itself, whatever its spelling.
    if let Some(old) = old {
        items.retain(|item| item.path != old);
    }
    if items.is_empty() {
        return Err(Failure::new(
            Code::Failed,
            "There are no regular files. Links are not followed.",
        ));
    }
    let bytes = AtomicU64::new(0);
    let mut entries = Vec::new();
    let mut files = Vec::new();
    let places: Vec<_> = items.iter().map(|item| item.path.clone()).collect();
    for item in items {
        let mut file = FileChecksums {
            name: item.name.clone(),
            size: item.size,
            checksums: Default::default(),
            error: None,
        };
        let values = match item.error {
            Some(error) => Err(std::io::Error::other(error)),
            None => of_file(&item.path, algorithms, &bytes),
        };
        match values {
            Ok(values) => {
                let names = algorithms.iter().map(|one| one.name().to_owned());
                file.checksums = names.zip(values.iter().cloned()).collect();
                let entry = Entry {
                    name: item.name,
                    size: item.size,
                    values,
                };
                entries.push((item.path, entry));
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => return Err(e.into()),
            Err(e) => file.error = Some(e.to_string()),
        }
        files.push(file);
    }
    let (list, saved) = match &save {
        None => {
            let entries: Vec<_> = entries.into_iter().map(|(_, entry)| entry).collect();
            (Some(checksums::write(algorithms, &entries, None)), None)
        }
        Some(_) if entries.is_empty() => (None, None),
        Some((path, replace)) => {
            let fits = checksums::save(path, folder, entries, algorithms, *replace);
            let fits = fits.map_err(|e| {
                let message = format!("Cannot write {}. {e}", path.display());
                Failure::new(Code::Failed, message)
            })?;
            if fits && let Some(parent) = path.parent() {
                // The names in the list start there, also below the chosen folder.
                folder = parent;
                for (file, place) in files.iter_mut().zip(&places) {
                    file.name = checksums::list_name(place.strip_prefix(folder).unwrap_or(place));
                }
            }
            (None, Some(path.to_string_lossy().into_owned()))
        }
    };
    Ok(Checksums {
        folder: folder.to_string_lossy().into_owned(),
        files,
        list,
        saved,
    })
}

pub(super) fn verify(path: &Path, paths: &[PathBuf], all: bool) -> Result<Verification, Failure> {
    let real = listed(path)?;
    let paths = chosen(paths)?;
    let list = read_list(&real).map_err(|e| unavailable(path, &e))?;
    let mut files = Vec::new();
    checksums::verify(&real, &list, &paths, &AtomicU64::new(0), |checked| {
        use checksums::Verdict as Found;
        let mut algorithms = Vec::new();
        let (verdict, reason) = match checked.verdict {
            Found::Same(same) => {
                algorithms = same.iter().map(|one| one.name().to_owned()).collect();
                (Verdict::Same, None)
            }
            Found::Different => (Verdict::Different, Some("Another checksum".into())),
            Found::Missing => (Verdict::Missing, Some("No such file".into())),
            Found::Unreadable(error) => (Verdict::Unreadable, Some(error)),
            Found::Outside => (
                Verdict::Outside,
                Some("Outside of the folder of the list, not read".into()),
            ),
            Found::Unlisted => (Verdict::Unlisted, Some("Not in the list".into())),
        };
        files.push(VerifiedFile {
            name: checked.name,
            verdict,
            reason,
            algorithms,
        });
    })?;
    Ok(Verification::new(files, list.unknown, all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files;
    use std::fs;

    #[test]
    fn algorithms_come_once_and_an_unknown_one_lists_the_others() {
        assert_eq!(algorithms(&[]).unwrap(), [Algorithm::Sha256]);
        let names = ["md5", "SHA-256", "MD5"].map(String::from);
        assert_eq!(
            algorithms(&names).unwrap(),
            [Algorithm::Md5, Algorithm::Sha256]
        );
        let error = algorithms(&["sha7".into()]).unwrap_err();
        assert_eq!(error.code, Code::Usage);
        assert!(error.message.contains("SHA3-256, "), "{error}");
    }

    #[test]
    fn a_saved_sfv_verifies_files_with_unusual_names() {
        let dir = files::tempdir().unwrap();
        let root = dir.path();
        for name in [";report deadbeef", "report\u{fffd}"] {
            fs::write(root.join(name), "abc").unwrap();
        }
        let list = root.join("checksums.sfv");
        let saved = calculate(
            &[root.to_owned()],
            &[Algorithm::Crc32],
            Some((list.clone(), false)),
        )
        .unwrap();
        assert!(
            saved.files.iter().all(|file| file.error.is_none()),
            "{saved:?}"
        );
        let found = verify(&list, &[], true).unwrap();
        assert!(found.ok && found.counts["same"] == 2, "{found:?}");
    }

    #[test]
    fn a_list_beside_the_only_files_below_the_folder_needs_no_move() {
        let dir = files::tempdir().unwrap();
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("a"), "abc").unwrap();
        let list = sub.join("SHA256SUMS");
        let save = Some((list.clone(), false));
        let saved = calculate(&[dir.path().to_owned()], &[Algorithm::Sha256], save).unwrap();
        assert_eq!(Path::new(&saved.folder), sub);
        assert_eq!(saved.files[0].name, "a");
        assert!(verify(&list, &[], true).unwrap().ok);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_only_input_is_never_an_output_list() {
        let dir = files::tempdir().unwrap();
        let input = dir.path().join("notes");
        fs::write(&input, "keep").unwrap();
        let list = dir.path().join("SHA256SUMS");
        files::symlink(&input, &list).unwrap();
        for replace in [false, true] {
            let error = calculate(
                std::slice::from_ref(&input),
                &[Algorithm::Sha256],
                Some((list.clone(), replace)),
            )
            .unwrap_err();
            assert_eq!(error.code, Code::Failed);
            assert!(error.message.contains("symbolic link"), "{error}");
        }
        assert_eq!(fs::read_to_string(input).unwrap(), "keep");
    }

    #[test]
    fn a_saved_list_verifies_until_a_file_changes() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        fs::create_dir(root.join("docs")).unwrap();
        fs::write(root.join("a"), "abc").unwrap();
        fs::write(root.join("docs/b"), "b").unwrap();
        let docs = [root.join("docs")];
        let list = root.join("SHA256SUMS");
        let save = |paths: &[PathBuf], replace| {
            calculate(paths, &[Algorithm::Sha256], Some((list.clone(), replace)))
        };

        // The names fit the place of the list.
        let saved = save(&docs, false).unwrap();
        assert_eq!(saved.files[0].name, "docs/b");
        assert_eq!(saved.saved.as_deref(), list.to_str());
        assert_eq!(saved.list, None);
        assert_eq!(
            save(&docs, false).unwrap_err().message,
            format!("{} exists. Add --replace to overwrite it.", list.display())
        );
        let whole = [root.clone()];
        let names: Vec<_> = save(&whole, true)
            .unwrap()
            .files
            .into_iter()
            .map(|file| file.name)
            .collect();
        assert_eq!(names, ["a", "docs/b"]);

        let found = verify(&list, &[], false).unwrap();
        assert!(found.ok && found.counts["same"] == 2);
        assert_eq!(found.files[0].algorithms, ["SHA-256"]);
        fs::write(root.join("a"), "abd").unwrap();
        fs::write(root.join("docs/new"), "").unwrap();
        let found = verify(&list, &whole, false).unwrap();
        assert!(!found.ok);
        let verdicts: Vec<_> = found.files.iter().map(|file| file.verdict).collect();
        assert_eq!(
            verdicts,
            [Verdict::Different, Verdict::Same, Verdict::Unlisted]
        );

        let error = verify(&root.join("a"), &[], false).unwrap_err();
        assert!(error.message.contains("not a list"), "{error}");
        let error = verify(&root.join("none"), &[], false).unwrap_err();
        assert_eq!(error.code, Code::Missing);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_stays_visible() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        for name in ["a", "b"] {
            fs::write(root.join(name), "abc").unwrap();
        }
        symlink("a", root.join("link")).unwrap();
        let link = [root.join("link")];
        let error = calculate(&link, &[Algorithm::Md5], None).unwrap_err();
        assert_eq!(error.code, Code::Usage);

        fs::set_permissions(root.join("b"), fs::Permissions::from_mode(0o0)).unwrap();
        // Root can read everything.
        if fs::File::open(root.join("b")).is_ok() {
            return;
        }
        let found = calculate(
            &["a", "b"].map(|name| root.join(name)),
            &[Algorithm::Md5],
            None,
        );
        let found = found.unwrap();
        assert_eq!(
            found.list.as_deref(),
            Some("900150983cd24fb0d6963f7d28e17f72  a\n")
        );
        assert_eq!(found.files.len(), 2);
        assert!(found.files[1].error.is_some());
    }
}
