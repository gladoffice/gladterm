//! A diagnostic location is a file reference, never a command or URL.
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub(in crate::grid) struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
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
        Some(Self { path, line, column })
    }

    pub(super) fn resolve(&self, cwd: &Path, allow_directory: bool) -> std::io::Result<PathBuf> {
        use std::{env, io};
        let mut path = match self.path.strip_prefix("~") {
            Ok(rest) => env::home_dir().ok_or(io::ErrorKind::NotFound)?.join(rest),
            Err(_) => cwd.join(&self.path),
        };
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
    fn a_backslash_separates_folders_only_on_windows() {
        let found = Location::parse(r"src\makefile:2");
        assert_eq!(found.is_some(), cfg!(windows));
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
