//! The programs that list an archive, and how each prints a row.
use super::preview;
use std::{
    fs::File,
    io::{self, ErrorKind},
};

#[cfg(windows)]
mod windows;
#[cfg(any(windows, test))]
mod zip;

/// Windows has the same tar.
const BSD: bool = cfg!(any(target_os = "macos", windows));

/// The tar of the system, not that of Homebrew or Git.
pub fn tar_program() -> String {
    if cfg!(windows) {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        system + r"\System32\tar.exe"
    } else if BSD {
        "/usr/bin/tar".into()
    } else {
        "tar".into()
    }
}

/// The tar of macOS and Windows also reads the formats of 7-Zip.
pub fn reads_all() -> bool {
    BSD
}

pub fn list(file: &File, tar: bool, max_bytes: usize) -> io::Result<Vec<u8>> {
    #[cfg(windows)]
    if BSD {
        return windows::list(file, &tar_program(), max_bytes);
    }
    if BSD {
        let args = ["--numeric-owner", "-tvf", "-"];
        return preview::run(file, &tar_program(), &args, max_bytes);
    }
    if tar {
        // GNU tar recognizes the compression stream when given a seekable filename.
        let quoting = "--quoting-style=escape";
        let args = ["--numeric-owner", quoting, "-tvf", preview::STDIN];
        return preview::run(file, "tar", &args, max_bytes);
    }
    let args = ["l", "-ba", "-slt", "-sccUTF-8", preview::STDIN];
    match preview::run(file, "7z", &args, max_bytes) {
        Err(e) if e.kind() == ErrorKind::NotFound => preview::run(file, "7zz", &args, max_bytes),
        result => result,
    }
}

/// The size and the name in a row of tar.
pub fn tar_row(line: &str) -> Option<(u64, &str)> {
    if BSD { bsd_row(line) } else { gnu_row(line) }
}

fn gnu_row(line: &str) -> Option<(u64, &str)> {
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
    Some((size, name.strip_prefix(' ')?))
}

/// The tar of macOS prints rows like ls.
fn bsd_row(line: &str) -> Option<(u64, &str)> {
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
    Some((size, rest))
}

/// A locale that every system of this kind has.
#[cfg(test)]
pub const UTF8: &str = if BSD { "en_US.UTF-8" } else { "C.UTF-8" };

/// How a listing shows an invisible character. The tar of macOS escapes parts
/// of it itself.
#[cfg(test)]
pub const INVISIBLE: &str = if cfg!(target_os = "macos") {
    "�\\200�"
} else {
    "�"
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tar_listing_accepts_device_entries() {
        for (line, expected) in [
            (
                "crw-r--r-- 0/0            8,13 2023-11-14 23:13 dev/null",
                (0, "dev/null"),
            ),
            (
                "-rw-r--r-- 0/0              13 2023-11-14 23:13 a b",
                (13, "a b"),
            ),
        ] {
            assert_eq!(gnu_row(line), Some(expected));
        }
        assert!(gnu_row("-rw-r--r-- 0/0 8,13 2023-11-14 23:13 name").is_none());
    }

    #[test]
    fn rows_of_the_macos_tar_keep_spaces_in_names() {
        for (line, expected) in [
            (
                "-rw-r--r--  0 501    20         13 Nov 14 23:13  a  b",
                (13, " a  b"),
            ),
            (
                "drwxr-xr-x  0 0      0           0 Nov  4  2023 folder/",
                (0, "folder/"),
            ),
            (
                "crw-r--r--  0 0      0         8,13 Nov 14 23:13 null",
                (0, "null"),
            ),
        ] {
            assert_eq!(bsd_row(line), Some(expected));
        }
        assert_eq!(bsd_row("-rw-r--r-- 0"), None);
    }
}
