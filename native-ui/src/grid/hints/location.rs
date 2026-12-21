//! A diagnostic location is a file reference, never a command or URL.
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub(in crate::grid) struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
}

fn positive(text: &str) -> Option<usize> {
    text.parse().ok().filter(|n| *n > 0)
}

impl Location {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let text = text.trim_end_matches([':', '.']);
        let (path, line, column) = if let Some((path, range)) = text.rsplit_once("#L") {
            let line = match range.split_once("-L") {
                Some((start, end)) => {
                    let start = positive(start)?;
                    (positive(end)? >= start).then_some(start)?
                }
                None => positive(range)?,
            };
            (path, line, 0)
        } else {
            let (prefix, value) = text.rsplit_once(':')?;
            let n = positive(value)?;
            match prefix.rsplit_once(':') {
                Some((path, line)) => (path, positive(line)?, n - 1),
                None => (prefix, n, 0),
            }
        };
        // Reject URIs, obvious address:port pairs, timestamps and prompt text.
        if path.contains([':', '#', '?', '='])
            || path.ends_with('/')
            || path.chars().any(|c| c.is_whitespace() || c.is_control())
            || (!path.contains(['/', '.']) && !path.starts_with(char::is_uppercase))
            || path.parse::<std::net::IpAddr>().is_ok()
        {
            return None;
        }
        let path = PathBuf::from(path);
        path.file_name()?;
        Some(Self { path, line, column })
    }

    pub(super) fn resolve(&self, cwd: &Path) -> std::io::Result<PathBuf> {
        use std::{env, io};
        let mut path = match self.path.strip_prefix("~") {
            Ok(rest) => env::home_dir().ok_or(io::ErrorKind::NotFound)?.join(rest),
            Err(_) => cwd.join(&self.path),
        };
        let name = path.file_name().unwrap().to_owned();
        path.pop();
        let file = path.canonicalize()?.join(name);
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
    fn relative_location_uses_the_running_process_directory() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        std::fs::create_dir(base.join("build")).unwrap();
        std::fs::write(base.join("日志.txt"), "alpha\nbeta").unwrap();
        let location = Location::parse("../日志.txt:2").unwrap();
        assert_eq!(
            location.resolve(&base.join("build")).unwrap(),
            base.join("日志.txt")
        );
        std::fs::remove_file(base.join("日志.txt")).unwrap();
        std::os::unix::fs::symlink("build", base.join("日志.txt")).unwrap();
        assert!(location.resolve(&base.join("build")).is_err());
    }
}
