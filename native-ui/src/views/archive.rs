//! Read only the table of contents. Member names are display text, never filesystem paths.
mod jobs;
mod work;

pub(super) use jobs::{Extract, Job, named_like_one};
pub(crate) use work::{Done, Failure, Work, default_name};

use crate::{
    i18n::tr,
    platform::archive::{self, Kind},
};
use std::{fs::File, io::ErrorKind};

const MAX_OUTPUT: usize = 4 * 1024 * 1024;
const ROWS: usize = 4096;
const WIDTH: usize = 1024;

const NO_TAR: &str = "Install GNU tar to open tar archives.";
const NO_SEVEN_ZIP: &str =
    "The 7-Zip of GladTerm is missing. Install GladTerm again to open archives.";

pub(super) fn list(file: &File, mime: &str) -> Result<Vec<String>, String> {
    let failed = || {
        tr(
            "Could not list this archive. It is damaged, or its names are encrypted. Extract it to enter a password.",
        )
    };
    let kind = Kind::of(file, mime).map_err(|_| failed())?;
    let kind = kind.unwrap_or(Kind::Members);
    if kind == Kind::Single {
        return Ok(vec![tr("One compressed file without a list.").into()]);
    }
    let is_tar = kind.needs_tar();
    let bytes = archive::list(file, kind, MAX_OUTPUT).map_err(|error| match error.kind() {
        ErrorKind::NotFound if is_tar => tr(NO_TAR),
        ErrorKind::NotFound => tr(NO_SEVEN_ZIP),
        ErrorKind::FileTooLarge | ErrorKind::TimedOut => {
            tr("The archive has too many names to list them here. You can extract it.")
        }
        _ => failed(),
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let records = text.split_terminator(if is_tar { "\n" } else { "\n\n" });
    let mut rows = Vec::new();
    let mut clipped = false;
    for record in records {
        if rows.len() == ROWS {
            clipped = true;
            break;
        }
        let mut row = if is_tar {
            archive::tar_row(record).map(|(size, name)| row(size, name))
        } else {
            seven_zip_row(record)
        }
        .ok_or_else(failed)?;
        if row.len() > WIDTH {
            row.truncate(row.floor_char_boundary(WIDTH - '…'.len_utf8()));
            row.push('…');
            clipped = true;
        }
        rows.push(row);
    }
    if clipped {
        rows.truncate(ROWS - 1);
        rows.push(tr("Partial listing. Extract the archive to see all names.").into());
    }
    if rows.is_empty() {
        rows.push(tr("This archive is empty.").into());
    }
    Ok(rows)
}

fn row(size: u64, name: &str) -> String {
    let name = name.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'),
        "�",
    );
    format!("{size:>12} B  {name}")
}

fn seven_zip_row(record: &str) -> Option<String> {
    let mut lines = record.lines();
    let name = lines.next()?.strip_prefix("Path = ")?;
    let size = lines
        .find_map(|line| line.strip_prefix("Size = "))?
        .parse()
        .ok()?;
    let mut text = row(size, name);
    if record
        .lines()
        .any(|line| line == "Folder = +" || line.starts_with("Attributes = D"))
    {
        text.push('/');
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write as _, path::Path, sync::atomic::AtomicBool};

    #[test]
    fn opening_renamed_archives_lists_names_and_sizes_without_unpacking() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("renamed");
        for (zip, seven) in [(false, false), (false, true), (true, true)] {
            archive::ONLY_SEVEN_ZIP.set(seven);
            let name = "项目 = \u{202e}文件.txt";
            let members = [(name, "hello"), ("second", "more text")];
            if zip {
                let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
                for (name, text) in members {
                    zip.start_file(name, zip::write::SimpleFileOptions::default())
                        .unwrap();
                    zip.write_all(text.as_bytes()).unwrap();
                }
                zip.finish().unwrap();
            } else {
                for (name, text) in members {
                    fs::write(root.join(name), text).unwrap();
                }
                fs::create_dir(root.join("made")).unwrap();
                let names = members.map(|(name, _)| name.into());
                let (output, canceled) = (Path::new("made/new"), AtomicBool::new(false));
                let format = archive::Format::TarGz;
                archive::compress(root, &names, output, format, None, &canceled).unwrap();
                fs::rename(root.join(output), &path).unwrap();
                fs::remove_dir_all(root.join("made")).unwrap();
                for (name, _) in members {
                    fs::remove_file(root.join(name)).unwrap();
                }
            }
            let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
            assert!(Kind::supports(mime));
            let mut rows = list(&File::open(&path).unwrap(), mime).unwrap();
            rows.sort();
            // The tar of macOS escapes a part of the character itself.
            let by_tar = !zip && Kind::Tar.needs_tar();
            let mark = if by_tar && cfg!(target_os = "macos") {
                "�\\200�"
            } else {
                "�"
            };
            let shown = name.replace('\u{202e}', mark);
            assert_eq!(
                rows,
                [
                    format!("           5 B  {shown}"),
                    "           9 B  second".into()
                ]
            );
            assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        }
    }
}
