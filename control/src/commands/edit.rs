//! `gladterm edit`, also for a file manager.
use super::{Failure, FilePath, Nothing};

commands! {
    "edit" "Open files and folders in front, like a file manager.";
    window {
        /// Open files in the Editor or a folder in Files, and give it the keyboard.
        ///
        /// Uses the window that was active last. Without one, it starts GladTerm with only
        /// these files and leaves the saved layout alone. An Editor on the screen shows
        /// them, or else a new tab. A file that is open there already comes to the front.
        /// At most 20 files and one folder open at once. For a line, or to leave the
        /// keyboard where it is, see file open.
        ///
        /// gladterm /absolute/path does the same.
        Paths "" Layout on Window -> Nothing, covers [] {
            /// Files or a folder. A file:// address also works.
            paths: Vec<FilePath> = "PATH ...",
            /// Raise the window on Wayland with this token. XDG_ACTIVATION_TOKEN is the default.
            activation_token: Option<String> = "--activation-token TOKEN",
        }
    }
    service {}
    launcher {}
}

/// Whether a command line starts with files instead of a command. File managers
/// pass absolute paths or addresses, and no command looks like one.
pub fn names_file(word: &str) -> bool {
    word.starts_with(ADDRESS) || std::path::Path::new(word).is_absolute()
}

const ADDRESS: &str = "file://";

/// The path in a `file://` address of this computer. Other text is a path.
pub fn local_path(text: &str) -> Result<String, Failure> {
    let Some(rest) = text.strip_prefix(ADDRESS) else {
        return Ok(text.to_owned());
    };
    let slash = rest.find('/').unwrap_or(rest.len());
    let (host, path) = rest.split_at(slash);
    if !matches!(host, "" | "localhost") || path.is_empty() {
        return Err(Failure::usage(format!(
            "{text} is not a file on this computer."
        )));
    }
    let digit = |byte: Option<&u8>| char::from(*byte?).to_digit(16);
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%'
            && let (Some(high), Some(low)) = (digit(bytes.get(at + 1)), digit(bytes.get(at + 2)))
        {
            decoded.push((high * 16 + low) as u8);
            at += 3;
        } else {
            decoded.push(byte);
            at += 1;
        }
    }
    let path = String::from_utf8(decoded).map_err(|_| Failure::usage("Use a UTF-8 path."))?;
    // file:///C:/folder
    Ok(match path.strip_prefix('/') {
        Some(drive) if cfg!(windows) && drive.as_bytes().get(1) == Some(&b':') => drive.to_owned(),
        _ => path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Code, WindowRequest, find, parse};

    fn paths(words: &[&str]) -> Result<Vec<String>, Code> {
        let words: Vec<_> = words.iter().map(|word| (*word).to_owned()).collect();
        let call = parse(find("edit").unwrap(), &words)
            .map_err(|e| e.code)?
            .call;
        match WindowRequest::new(&call).map_err(|e| e.code)? {
            WindowRequest::Edit(InWindow::Paths { paths, .. }) => {
                Ok(paths.into_iter().map(|path| path.0).collect())
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn unusual_names_and_addresses_keep_every_character() {
        let names = ["/tmp/a b", "/tmp/it's \"x\"", "/tmp/50%25 %zz", "/tmp/文件"];
        let names = names.map(crate::native);
        let words: Vec<_> = names.iter().map(String::as_str).collect();
        // Windows allows no quotes in names, but this does not look at the disk.
        assert_eq!(paths(&words).unwrap(), names);

        let drive = if cfg!(windows) { "/C:" } else { "" };
        for (address, path) in [
            ("/tmp/a%20b%25%22", "/tmp/a b%\""),
            ("/tmp/%E6%96%87%e4%bb%b6", "/tmp/文件"),
            ("/tmp/100%/x%2", "/tmp/100%/x%2"),
        ] {
            for host in ["", "localhost"] {
                let word = format!("file://{host}{drive}{address}");
                assert!(names_file(&word));
                assert_eq!(paths(&[&word]).unwrap(), [crate::native(path)]);
            }
        }
        for word in ["file://host/tmp/a", "file://", "file:///tmp/%FF"] {
            assert_eq!(paths(&[word]).unwrap_err(), Code::Usage, "{word}");
        }
    }

    #[test]
    fn only_a_full_path_is_a_file_without_the_command() {
        assert!(names_file(&crate::native("/tmp/a")));
        for word in ["open", "a.txt", "./a.txt", "--socket", "https://host/a"] {
            assert!(!names_file(word), "{word}");
        }
        assert!(std::path::Path::new(&paths(&["a.txt"]).unwrap()[0]).is_absolute());
        assert!(paths(&["--", "-a.txt"]).unwrap()[0].ends_with("-a.txt"));
    }
}
