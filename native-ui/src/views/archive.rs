//! Read only the table of contents. Member names are display text, never filesystem paths.
mod jobs;
mod names;
mod sum;
mod table;
mod work;

pub(super) use jobs::{Extract, Job, named_like_one};
pub(super) use sum::{Sum, format};
pub(crate) use work::{Done, Failure, Work, default_name};

use crate::{
    i18n::tr,
    platform::archive::{self, Kind, Member},
};
use gpui::SharedString;
use std::{fs::File, io::ErrorKind};

const MAX_OUTPUT: usize = 4 * 1024 * 1024;
const ROWS: usize = 4096;
const ZIP: &str = "application/zip";
const WIDTH: usize = 1024;

const NO_TAR: &str = "Install GNU tar to open tar archives.";
const NO_SEVEN_ZIP: &str =
    "The 7-Zip of GladTerm is missing. Install GladTerm again to open archives.";

/// The table of contents.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    rows: Vec<Row>,
    /// What the rows do not say.
    notice: Option<&'static str>,
    /// Of all members, also those without a row.
    pub(super) sum: Option<Sum>,
    pub(super) tar: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct Row {
    name: SharedString,
    /// Where a link leads.
    target: Option<SharedString>,
    size: u64,
    is_dir: bool,
}

pub(super) fn list(file: &File, mime: &str) -> Result<Listing, String> {
    let failed = || {
        tr(
            "Could not list this archive. It is damaged, or its names are encrypted. Extract it to enter a password.",
        )
    };
    let kind = Kind::of(file, mime).map_err(|_| failed())?;
    let kind = kind.unwrap_or(Kind::Members);
    if kind == Kind::Single {
        return Ok(Listing {
            notice: Some(tr("One compressed file without a list.")),
            ..Listing::default()
        });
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
    let readable = (mime == ZIP).then(|| names::readable(&bytes)).flatten();
    let bytes = readable.unwrap_or(bytes);
    let text = String::from_utf8_lossy(&bytes);
    let records = text.split_terminator(if is_tar { "\n" } else { "\n\n" });
    let mut rows = Vec::new();
    let mut clipped = false;
    for record in records {
        if rows.len() == ROWS {
            clipped = true;
            break;
        }
        let member = if is_tar {
            archive::tar_row(record)
        } else {
            seven_zip_row(record)
        }
        .ok_or_else(failed)?;
        let mut shown = |text: &str| {
            let (text, cut) = shown(text);
            clipped |= cut;
            text
        };
        rows.push(Row {
            // Only the root of an absolute path is nothing but a slash.
            name: shown(match member.name.trim_end_matches('/') {
                "" => member.name,
                name => name,
            }),
            target: member.target.map(shown),
            size: member.size,
            is_dir: member.is_dir,
        });
    }
    let notice = if clipped {
        Some(tr("Partial listing. Extract the archive to see all names."))
    } else if rows.is_empty() {
        Some(tr("This archive is empty."))
    } else {
        None
    };
    Ok(Listing {
        rows,
        notice,
        sum: Sum::read(kind, &text),
        tar: kind == Kind::Tar,
    })
}

/// Safe to show, and whether the start is missing. The end has the file name.
fn shown(text: &str) -> (SharedString, bool) {
    let mut text = text.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'),
        "�",
    );
    let cut = text.len() > WIDTH;
    if cut {
        let start = text.ceil_char_boundary(text.len() - WIDTH + '…'.len_utf8());
        text.replace_range(..start, "…");
    }
    (text.into(), cut)
}

fn seven_zip_row(record: &str) -> Option<Member<'_>> {
    let mut lines = record.lines();
    let name = lines.next()?.strip_prefix("Path = ")?;
    let size = lines
        .find_map(|line| line.strip_prefix("Size = "))?
        .parse()
        .ok()?;
    let is_dir = record
        .lines()
        .any(|line| line == "Folder = +" || line.starts_with("Attributes = D"));
    Some(Member {
        name,
        target: None,
        size,
        is_dir,
    })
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
                zip.add_directory("made/folder", zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.finish().unwrap();
            } else {
                for (name, text) in members {
                    fs::write(root.join(name), text).unwrap();
                }
                fs::create_dir_all(root.join("made/folder")).unwrap();
                let mut names = members.map(|(name, _)| name.into()).to_vec();
                names.push("made/folder".into());
                let (output, canceled) = (Path::new("made/new"), AtomicBool::new(false));
                let format = archive::Format::TarGz;
                let level = archive::Level::Fast;
                archive::compress(root, &names, output, format, level, None, &canceled).unwrap();
                fs::rename(root.join(output), &path).unwrap();
                fs::remove_dir_all(root.join("made")).unwrap();
                for (name, _) in members {
                    fs::remove_file(root.join(name)).unwrap();
                }
            }
            let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
            assert!(Kind::supports(mime));
            let Listing {
                mut rows,
                notice,
                sum,
                tar,
            } = list(&File::open(&path).unwrap(), mime).unwrap();
            assert_eq!(notice, None);
            let sum = sum.unwrap();
            assert_eq!((sum.files, sum.folders, sum.bytes), (2, 1, Some(14)));
            assert_eq!(format(mime, tar), if zip { "ZIP" } else { "TAR, gzip" });
            rows.sort_by(|a, b| b.name.cmp(&a.name));
            // The tar of macOS escapes a part of the character itself.
            let by_tar = !zip && Kind::Tar.needs_tar();
            let mark = if by_tar && cfg!(target_os = "macos") {
                "�\\200�"
            } else {
                "�"
            };
            let shown = name.replace('\u{202e}', mark);
            // 7-Zip uses the separator of the system.
            let folder = if cfg!(windows) {
                r"made\folder"
            } else {
                "made/folder"
            };
            assert_eq!(
                rows,
                [(&*shown, 5, false), ("second", 9, false), (folder, 0, true)].map(
                    |(name, size, is_dir)| Row {
                        name: name.to_owned().into(),
                        target: None,
                        size,
                        is_dir,
                    }
                )
            );
            assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        }
    }

    #[test]
    fn a_long_path_keeps_its_file_name() {
        let path = format!("{}/name.txt", "项目".repeat(WIDTH));
        let (text, cut) = shown(&path);
        assert!(cut && text.len() <= WIDTH);
        assert!(text.starts_with("…") && text.ends_with("/name.txt"));
        assert_eq!(shown("a\nb"), ("a�b".into(), false));
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_archive_list() {
    let tar = if cfg!(target_os = "macos") {
        "-rw-r--r--  0 1 1 12 Jun  7 12:34 a b"
    } else {
        "-rw-r--r-- 1/1 12 2026-06-07 12:34 a b"
    };
    for (kind, seed) in [
        (Kind::Tar, tar),
        (Kind::Members, "Path = ../x\nSize = 12\nEncrypted = +"),
    ] {
        crate::platform::mutations::text(seed, |text| {
            let member = if kind == Kind::Tar {
                archive::tar_row(text)
            } else {
                seven_zip_row(text)
            };
            let sum = Sum::read(kind, text);
            if text == seed {
                assert_eq!(member.as_ref().unwrap().size, 12);
                if kind != Kind::Tar || kind.needs_tar() {
                    assert_eq!(sum.unwrap().bytes, Some(12));
                }
            }
            if let Some(member) = member {
                let name = shown(member.name).0;
                assert!(name.len() <= WIDTH && !name.contains(['\n', '\r', '\u{202e}']));
            }
        });
    }
}
