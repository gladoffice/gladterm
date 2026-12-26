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
const NO_SEVEN_ZIP: &str = "Install 7-Zip (7z or 7zz) to open archives.";

pub(super) fn list(file: &File, mime: &str) -> Result<Vec<String>, String> {
    let kind = Kind::of(file, mime).unwrap_or(Kind::Members);
    if kind == Kind::Single {
        return Ok(vec![tr("One compressed file without a list.").into()]);
    }
    let is_tar = kind == Kind::Tar;
    let failed = || {
        tr(
            "Could not list this archive. It is damaged, or its names are encrypted. Extract it to enter a password.",
        )
    };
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
    use std::{fs, io::Write as _, process::Command};

    #[test]
    fn opening_renamed_archives_lists_names_and_sizes_without_unpacking() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("renamed");
        for zip in [false, true] {
            // The tar of Windows is limited to the code page of the system.
            let small = cfg!(windows) && !zip;
            let name = if small {
                "Grüße = é.txt"
            } else {
                "项目 = \u{202e}文件.txt"
            };
            let members = [(name, "hello"), ("second", "more text")];
            if zip {
                let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
                for (name, text) in members {
                    zip.start_file(name, zip::write::SimpleFileOptions::default())
                        .unwrap();
                    zip.write_all(text.as_bytes()).unwrap();
                }
                zip.finish().unwrap();
            } else if small {
                let made = include_bytes!("../../tests/data/unicode.tar.gz");
                fs::write(&path, made).unwrap();
            } else {
                for (name, text) in members {
                    fs::write(root.join(name), text).unwrap();
                }
                let output = Command::new(archive::tar_program())
                    .current_dir(root)
                    .env("LC_ALL", archive::UTF8)
                    .args(["-czf", "renamed"])
                    .args(members.map(|(name, _)| name))
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
                for (name, _) in members {
                    fs::remove_file(root.join(name)).unwrap();
                }
            }
            let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
            assert!(Kind::supports(mime));
            let rows = list(&File::open(&path).unwrap(), mime).unwrap();
            let shown = name.replace('\u{202e}', archive::INVISIBLE);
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
