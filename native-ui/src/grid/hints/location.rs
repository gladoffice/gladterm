//! A diagnostic location is a file reference, never a command or URL.
use crate::worker::Side;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub(in crate::grid) struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    /// The `file://` address that named the path. It can name a folder.
    pub address: Option<String>,
}

impl Location {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let (path, line, column) =
            crate::worker::location_suffix(text.trim_end_matches([':', '.']))?;
        // Reject URIs, obvious address:port pairs, timestamps and prompt text.
        if crate::worker::after_drive(path).contains([':', '#', '?', '='])
            || path.ends_with('/')
            || path.chars().any(|c| c.is_whitespace() || c.is_control())
            || cfg!(windows) && path.ends_with('\\')
            || (!path.contains(['/', '.'])
                && !(cfg!(windows) && path.contains('\\'))
                && !path.starts_with(char::is_uppercase))
            || path.parse::<std::net::IpAddr>().is_ok()
        {
            return None;
        }
        let path = PathBuf::from(path);
        path.file_name()?;
        Some(Self {
            path,
            line,
            column,
            address: None,
        })
    }

    /// The place that a `file://` address names.
    pub(super) fn of_address(address: &str, side: Side) -> Option<Self> {
        let (path, line, column) = crate::worker::file_address(address, side)?;
        Some(Self {
            path: path.into_owned().into(),
            line,
            column,
            address: Some(address.to_owned()),
        })
    }

    /// Whether this is only the end of a path with brackets or quotes in it, such
    /// as `/etc/hosts:1` in `src/[id]/etc/hosts:1`. `before` is the text in front.
    pub(super) fn is_rest(before: &str) -> bool {
        let mark = |c: char| "()[]{}<>\"',;|".contains(c);
        let word = before.trim_end_matches(mark);
        let quoted = before.strip_suffix(['"', '\'']).is_some_and(|text| {
            let opens = |c: char| c.is_whitespace() || mark(c) || "=:".contains(c);
            before.ends_with('"') && before.matches('"').count().is_multiple_of(2)
                || !text.is_empty() && !text.ends_with(opens)
        });
        quoted
            || before.ends_with([')', ']', '}', '>'])
            || word.len() < before.len()
                && word
                    .rsplit(|c: char| c.is_whitespace() || mark(c))
                    .next()
                    .is_some_and(|word| word.contains(['/', '\\']))
    }

    pub(super) fn resolve(&self, cwd: &Path, allow_directory: bool) -> std::io::Result<PathBuf> {
        use std::{env, io};
        let home;
        let (base, rest) = match self.path.strip_prefix("~") {
            Ok(rest) => {
                home = env::home_dir().ok_or(io::ErrorKind::NotFound)?;
                (&*home, rest)
            }
            Err(_) => (cwd, &*self.path),
        };
        let mut path = base.join(rest);
        // Before anything looks at the path. A click on printed text opens
        // nothing on another computer, unless the base is on that share, too.
        if !crate::platform::files::same_computer(&path, base) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        if allow_directory {
            let path = crate::platform::files::canonicalize(&path)?;
            let metadata = path.metadata()?;
            return if metadata.is_file() || metadata.is_dir() {
                Ok(path)
            } else {
                Err(io::ErrorKind::InvalidInput.into())
            };
        }
        let name = path.file_name().unwrap().to_owned();
        path.pop();
        let file = crate::platform::files::canonicalize(&path)?.join(name);
        if !file.symlink_metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_and_copied_line_numbers() {
        for (text, path, line, column) in [
            ("src/模块.rs:123:4:", "src/模块.rs", 123, 3),
            ("./scripts/check:1", "./scripts/check", 1, 0),
            ("Makefile:23:", "Makefile", 23, 0),
            ("/tmp/file#L23", "/tmp/file", 23, 0),
            ("src/main.rs#L2-L18", "src/main.rs", 2, 0),
        ] {
            let got = Location::parse(text).unwrap();
            assert_eq!(got.path, Path::new(path));
            assert_eq!((got.line, got.column), (line, column));
        }
        for word in [
            "https://example.test/one.rs:2",
            "ssh://host/x#L9",
            "127.0.0.1:8000",
            "12:04:05",
            "src/main.rs:0",
            "src/main.rs#L8-L3",
            "src/main.rs:8:0",
            "TODO:1h",
            "file.rs",
            "parent/:1",
            "#L1",
        ] {
            assert!(Location::parse(word).is_none(), "{word}");
        }
    }

    #[test]
    fn the_rest_of_a_path_with_brackets_is_no_location() {
        for before in [
            "src/[id]",
            "src/(a)",
            "src/it'",
            "a/b,",
            "a/[[",
            "a/[id]/(",
            "\"src/{x}",
            "src/\"my folder\"",
            "src/'my folder'",
            "\"a b \"",
        ] {
            assert!(Location::is_rest(before), "{before}");
        }
        for before in [
            "",
            "error: ",
            "(",
            "at load(",
            "in a/b \"",
            "src/a.rs: [",
            "a/b > ",
            "x, ",
            "can't open '",
            "File \"",
            "{\"file\":\"",
            "file=\"",
            "[\"a\",\"",
        ] {
            assert!(!Location::is_rest(before), "{before}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_address_names_a_place_of_this_computer() {
        let found = Location::of_address("file:///tmp/a%20b.rs:3:2", Side::Local).unwrap();
        assert_eq!(found.path, Path::new("/tmp/a b.rs"));
        assert_eq!((found.line, found.column), (3, 1));
        for address in [
            "file://example.test/tmp/a",
            "https://example.test/a",
            "/tmp/a",
        ] {
            assert!(
                Location::of_address(address, Side::Local).is_none(),
                "{address}"
            );
        }
        // The one that `ls --hyperlink` writes.
        let name = std::process::Command::new("uname").arg("-n").output();
        let name = String::from_utf8(name.unwrap().stdout).unwrap();
        let address = format!("file://{}/tmp", name.trim());
        assert_eq!(
            Location::of_address(&address, Side::Local).unwrap().path,
            Path::new("/tmp")
        );
        // An SSH host is another computer.
        assert!(Location::of_address(&address, Side::Host).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_printed_address_is_whole_wherever_the_pointer_is() {
        use crate::worker::address_at;
        let text = "文 a.rs:2 file:///tmp/b(1)/c.rs:3, file://example.test/d";
        let address = "file:///tmp/b(1)/c.rs:3";
        let start = text.chars().position(|c| c == 'f').unwrap();
        for at in 0..text.chars().count() {
            let inside = (start..start + address.len()).contains(&at);
            assert_eq!(address_at(text, at, Side::Local).is_some(), inside, "{at}");
        }
        assert_eq!(address_at(text, start + 18, Side::Local).unwrap(), address);
    }

    #[test]
    fn an_address_in_an_ssh_terminal_has_a_path_of_unix() {
        for address in ["file:///etc/hosts:3", "file://localhost/etc/hosts:3"] {
            let found = crate::worker::address_at(address, 9, Side::Host).unwrap();
            let found = Location::of_address(&found, Side::Host).unwrap();
            assert_eq!((found.path.to_str(), found.line), (Some("/etc/hosts"), 3));
        }
    }

    #[test]
    fn a_backslash_separates_folders_only_on_windows() {
        let found = Location::parse(r"src\makefile:2");
        assert_eq!(found.is_some(), cfg!(windows));
    }

    #[cfg(windows)]
    #[test]
    fn a_click_opens_no_printed_path_of_another_computer() {
        // This computer under its network name, so the file could be opened.
        let dir = tempfile::tempdir().unwrap();
        let base = crate::platform::files::canonicalize(dir.path()).unwrap();
        std::fs::write(base.join("a.txt"), "alpha").unwrap();
        let path = base.join("a.txt").to_str().unwrap().replacen(':', "$", 1);
        for host in [r"\\localhost\", "//localhost/", r"\\?\UNC\localhost\"] {
            let location = Location {
                path: format!("{host}{path}").into(),
                line: 1,
                column: 0,
                address: None,
            };
            for allow_directory in [false, true] {
                let error = location.resolve(&base, allow_directory).unwrap_err();
                assert_eq!(error.kind(), std::io::ErrorKind::Unsupported, "{host}");
            }
        }
    }

    #[test]
    fn relative_location_uses_the_running_process_directory() {
        let dir = tempfile::tempdir().unwrap();
        let base = crate::platform::files::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(base.join("build")).unwrap();
        std::fs::write(base.join("日志.txt"), "alpha\nbeta").unwrap();
        let location = Location::parse("../日志.txt:2").unwrap();
        assert_eq!(
            location.resolve(&base.join("build"), false).unwrap(),
            base.join("日志.txt")
        );
        std::fs::remove_file(base.join("日志.txt")).unwrap();
        crate::platform::files::symlink("build", base.join("日志.txt")).unwrap();
        assert!(location.resolve(&base.join("build"), false).is_err());
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_paths() {
    for seed in [
        "src/模块.rs:123:4:",
        "src/main.rs#L2-L18",
        "file.rs:18446744073709551616",
    ] {
        crate::platform::mutations::text(seed, |text| {
            if let Some(location) = Location::parse(text) {
                assert!(location.line > 0 && location.path.file_name().is_some());
                assert!(text.starts_with(location.path.to_str().unwrap()));
            }
        });
    }
}
