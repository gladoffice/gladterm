//! Read only the table of contents. Member names are display text, never filesystem paths.
use crate::{i18n::tr, platform::preview};
use std::{fs::File, io::ErrorKind};

const MAX_OUTPUT: usize = 4 * 1024 * 1024;
const ROWS: usize = 4096;
const WIDTH: usize = 1024;

fn tar(mime: &str) -> bool {
    matches!(
        mime,
        "application/x-tar"
            | "application/gzip"
            | "application/x-bzip2"
            | "application/x-xz"
            | "application/zstd"
    )
}

pub(super) fn supports(mime: &str) -> bool {
    tar(mime)
        || matches!(
            mime,
            "application/zip" | "application/x-7z-compressed" | "application/vnd.rar"
        )
}

pub(super) fn list(file: &File, mime: &str) -> Result<Vec<String>, String> {
    // The tar of macOS also reads the other formats.
    let is_tar = cfg!(target_os = "macos") || tar(mime);
    let output = if cfg!(target_os = "macos") {
        let args = ["--numeric-owner", "-tvf", "-"];
        preview::run(file, "/usr/bin/tar", &args, MAX_OUTPUT)
    } else if is_tar {
        // GNU tar recognizes the compression stream when given a seekable filename.
        preview::run(
            file,
            "tar",
            &[
                "--numeric-owner",
                "--quoting-style=escape",
                "-tvf",
                preview::STDIN,
            ],
            MAX_OUTPUT,
        )
    } else {
        let args = ["l", "-ba", "-slt", "-sccUTF-8", preview::STDIN];
        match preview::run(file, "7z", &args, MAX_OUTPUT) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                preview::run(file, "7zz", &args, MAX_OUTPUT)
            }
            result => result,
        }
    };
    let failed = || {
        if tar(mime) {
            tr("Could not list this file as a tar archive. Try opening it in an archive manager.")
        } else {
            tr(
                "Could not list this archive. Check for damage or open it in an archive manager if a password is required.",
            )
        }
    };
    let bytes = output.map_err(|error| match error.kind() {
        ErrorKind::NotFound if is_tar => tr("Install GNU tar to list tar archive contents."),
        ErrorKind::NotFound => tr("Install 7-Zip (7z or 7zz) to list archive contents."),
        ErrorKind::FileTooLarge | ErrorKind::TimedOut => {
            tr("The listing exceeds the preview limit. Open the file in an archive manager.")
        }
        _ => failed(),
    })?;
    let text = String::from_utf8_lossy(&bytes);
    // A short standalone compressed stream can make tar succeed without finding any entries.
    if text.is_empty() && is_tar && mime != "application/x-tar" {
        return Err(failed().into());
    }
    let records = text.split_terminator(if is_tar { "\n" } else { "\n\n" });
    let mut rows = Vec::new();
    let mut clipped = false;
    for record in records {
        if rows.len() == ROWS {
            clipped = true;
            break;
        }
        let mut row = if cfg!(target_os = "macos") {
            bsd_tar_row(record)
        } else if is_tar {
            tar_row(record)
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
        rows.push(
            tr("Partial listing. Open the archive in an archive manager to see all names.").into(),
        );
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

fn tar_row(line: &str) -> Option<String> {
    // Mode, numeric owner/group, size, date, time, then the entire name including spaces.
    let mut fields = line.split_ascii_whitespace();
    let size = fields.nth(2)?;
    // Device entries have no data and list "major,minor" in the size column.
    let size = if line.starts_with(['b', 'c']) {
        0
    } else {
        size.parse().ok()?
    };
    let time = fields.nth(1)?;
    let (_, name) = line.split_once(time)?;
    Some(row(size, name.strip_prefix(' ')?))
}

/// The tar of macOS prints rows like ls.
fn bsd_tar_row(line: &str) -> Option<String> {
    // Mode, links, numeric owner and group, size, month, day, time or year, then the name.
    let mut rest = line;
    let mut size = "";
    for i in 0..8 {
        let (field, next) = rest.trim_start().split_once(' ')?;
        if i == 4 {
            size = field;
        }
        rest = next;
    }
    // Device entries have no data and list "major,minor" in the size column.
    let size = if line.starts_with(['b', 'c']) {
        0
    } else {
        size.parse().ok()?
    };
    Some(row(size, rest))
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
    use std::{fs, process::Command};

    #[test]
    fn tar_listing_accepts_device_entries() {
        for (line, expected) in [
            (
                "crw-r--r-- 0/0            8,13 2023-11-14 23:13 dev/null",
                "           0 B  dev/null",
            ),
            (
                "-rw-r--r-- 0/0              13 2023-11-14 23:13 a b",
                "          13 B  a b",
            ),
        ] {
            assert_eq!(tar_row(line).as_deref(), Some(expected));
        }
        assert!(tar_row("-rw-r--r-- 0/0 8,13 2023-11-14 23:13 name").is_none());
    }

    #[test]
    fn rows_of_the_macos_tar_keep_spaces_in_names() {
        for (line, expected) in [
            (
                "-rw-r--r--  0 501    20         13 Nov 14 23:13  a  b",
                "          13 B   a  b",
            ),
            (
                "drwxr-xr-x  0 0      0           0 Nov  4  2023 folder/",
                "           0 B  folder/",
            ),
            (
                "crw-r--r--  0 0      0         8,13 Nov 14 23:13 null",
                "           0 B  null",
            ),
        ] {
            assert_eq!(bsd_tar_row(line).as_deref(), Some(expected));
        }
        assert_eq!(bsd_tar_row("-rw-r--r-- 0"), None);
    }

    #[test]
    fn opening_renamed_archives_lists_names_and_sizes_without_unpacking() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let name = "项目 = \u{202e}文件.txt";
        let path = root.join("renamed");
        for (program, args, archive) in [
            ("tar", &["-czf", "items.tar.gz"][..], "items.tar.gz"),
            ("7z", &["a", "items.zip"][..], "items.zip"),
        ] {
            fs::write(root.join(name), "hello").unwrap();
            let output = Command::new(program)
                .current_dir(root)
                .env(
                    "LC_ALL",
                    if cfg!(target_os = "macos") {
                        "en_US.UTF-8"
                    } else {
                        "C.UTF-8"
                    },
                )
                .args(args)
                .arg(name)
                .output();
            if matches!(&output, Err(e) if e.kind() == ErrorKind::NotFound) {
                continue;
            }
            assert!(output.unwrap().status.success());
            fs::rename(root.join(archive), &path).unwrap();
            fs::remove_file(root.join(name)).unwrap();
            let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
            assert!(supports(mime));
            let rows = list(&File::open(&path).unwrap(), mime).unwrap();
            // The tar of macOS escapes parts of an invisible character itself.
            let mark = if cfg!(target_os = "macos") {
                "�\\200�"
            } else {
                "�"
            };
            assert_eq!(rows, [format!("           5 B  项目 = {mark}文件.txt")]);
            assert!(!root.join(name).exists());
        }
    }
}
