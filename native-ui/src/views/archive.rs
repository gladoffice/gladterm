//! Read only the table of contents. Member names are display text, never filesystem paths.
use crate::{i18n::tr, platform::archive};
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
    let is_tar = archive::reads_all() || tar(mime);
    let output = archive::list(file, is_tar, MAX_OUTPUT);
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
    fn opening_renamed_archives_lists_names_and_sizes_without_unpacking() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let wide = "项目 = \u{202e}文件.txt";
        let path = root.join("renamed");
        for (program, args, archive) in [
            (
                &*archive::tar_program(),
                &["-czf", "items.tar.gz"][..],
                "items.tar.gz",
            ),
            ("7z", &["a", "items.zip"][..], "items.zip"),
        ] {
            // The tar of Windows is limited to the code page of the system.
            let small = cfg!(windows) && archive.ends_with(".gz");
            let name = if small { "Grüße = é.txt" } else { wide };
            fs::write(root.join(name), "hello").unwrap();
            if small {
                let made = include_bytes!("../../tests/data/unicode.tar.gz");
                fs::write(root.join(archive), made).unwrap();
            } else {
                let output = Command::new(program)
                    .current_dir(root)
                    .env("LC_ALL", archive::UTF8)
                    .args(args)
                    .arg(name)
                    .output();
                if matches!(&output, Err(e) if e.kind() == ErrorKind::NotFound) {
                    continue;
                }
                let output = output.unwrap();
                assert!(output.status.success(), "{program}: {output:?}");
            }
            fs::rename(root.join(archive), &path).unwrap();
            fs::remove_file(root.join(name)).unwrap();
            let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
            assert!(supports(mime));
            let rows = list(&File::open(&path).unwrap(), mime).unwrap();
            let shown = name.replace('\u{202e}', archive::INVISIBLE);
            assert_eq!(rows, [format!("           5 B  {shown}")]);
            assert!(!root.join(name).exists());
        }
    }
}
