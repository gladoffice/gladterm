//! Lists of files with their checksums: those of GNU and BSD programs, SFV files
//! and the links of eMule.
use super::Algorithm;
use std::{
    fmt::Write as _,
    path::{Component, Path, PathBuf},
};

/// One file of a list that was calculated.
pub struct Entry {
    /// Relative to the folder of the list, with slashes.
    pub name: String,
    pub size: u64,
    /// In the order of the algorithms.
    pub values: Vec<String>,
}

/// One file that a list names.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    /// As in the list.
    pub name: String,
    /// The same as a path below the folder of the list, unless it leads outside.
    pub path: Option<PathBuf>,
    /// Several algorithms can have values of this length.
    pub algorithms: Vec<Algorithm>,
    pub value: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct List {
    pub lines: Vec<Line>,
    /// The numbers of lines that nobody can read, from one.
    pub unknown: Vec<usize>,
}

/// GNU programs escape names that would break the line.
fn escape(name: &str) -> (&'static str, String) {
    let escaped = name.replace('\\', "\\\\");
    let escaped = escaped.replace('\n', "\\n").replace('\r', "\\r");
    (if escaped == name { "" } else { "\\" }, escaped)
}

fn unescape(name: &str) -> String {
    let mut text = String::new();
    let mut letters = name.chars();
    while let Some(letter) = letters.next() {
        text.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                other => other.unwrap_or('\\'),
            },
            letter => letter,
        });
    }
    text
}

/// The usual name of a list with these algorithms.
pub fn file_name(algorithms: &[Algorithm]) -> String {
    match algorithms {
        [Algorithm::Crc32] => "checksums.sfv".into(),
        [Algorithm::Ed2k] => "ed2k.txt".into(),
        [one] => format!("{}SUMS", one.name().replace('-', "").to_uppercase()),
        _ => "CHECKSUMS".into(),
    }
}

/// SFV cannot escape anything. Such names get a line as from GNU programs.
fn fits_sfv(name: &str) -> bool {
    !name.contains(['\n', '\r']) && !name.starts_with(';') && name.trim() == name
}

/// The text of a list. Several algorithms need lines that name them.
pub fn write(algorithms: &[Algorithm], entries: &[Entry]) -> String {
    let mut text = String::new();
    for Entry { name, size, values } in entries {
        for (algorithm, value) in algorithms.iter().zip(values) {
            let _ = match algorithms {
                [Algorithm::Ed2k] => writeln!(text, "{}", ed2k_link(name, *size, value)),
                [Algorithm::Crc32] if fits_sfv(name) => {
                    writeln!(text, "{name} {}", value.to_uppercase())
                }
                [_] => {
                    let (mark, name) = escape(name);
                    writeln!(text, "{mark}{value}  {name}")
                }
                _ => {
                    let (mark, name) = escape(name);
                    let tag = match algorithm {
                        // As coreutils write them.
                        Algorithm::Sha256
                        | Algorithm::Sha384
                        | Algorithm::Sha512
                        | Algorithm::Sha1 => algorithm.name().replace('-', ""),
                        _ => algorithm.name().to_owned(),
                    };
                    writeln!(text, "{mark}{tag} ({name}) = {value}")
                }
            };
        }
    }
    text
}

/// What eMule opens. It takes only the name of a file, not its folder.
pub fn ed2k_link(name: &str, size: u64, value: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or(name);
    let mut text = String::new();
    for byte in name.bytes() {
        let _ = match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                write!(text, "{}", char::from(byte))
            }
            _ => write!(text, "%{byte:02X}"),
        };
    }
    format!("ed2k://|file|{text}|{size}|{value}|/")
}

/// The name and the value in a link of eMule.
fn read_link(text: &str) -> Option<(String, &str)> {
    let mut fields = text.strip_prefix("ed2k://|file|")?.split('|');
    let name = fields.next()?;
    let value = fields.nth(1)?;
    let mut bytes = Vec::new();
    let mut rest = name.as_bytes();
    while let [byte, tail @ ..] = rest {
        rest = tail;
        let code = tail.get(..2).and_then(|code| str::from_utf8(code).ok());
        let code = code.filter(|_| *byte == b'%');
        match code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(code) => {
                bytes.push(code);
                rest = &tail[2..];
            }
            None => bytes.push(*byte),
        }
    }
    let name = String::from_utf8(bytes).ok()?;
    Algorithm::Ed2k.accepts(value).then_some((name, value))
}

/// The value in what somebody copied for the file `name`, and the algorithms it
/// can come from. It can be a link, some lines of a list or a value in groups.
pub fn pasted(text: &str, name: &str) -> Option<(Vec<Algorithm>, String)> {
    let text = text.trim();
    let alone = |text: &str| {
        let value: String = text.split_whitespace().collect();
        let algorithms = Algorithm::matching(&value);
        (!algorithms.is_empty()).then_some((algorithms, value))
    };
    if let Some(found) = alone(text) {
        return Some(found);
    }
    // The field puts lines beside each other. Shorter words can be names.
    let long = |word: &&str| word.len() >= 32 && !Algorithm::matching(word).is_empty();
    let mut values = text.split_whitespace().filter(long);
    let first = values.next();
    if first.is_some() && values.next().is_some() {
        return beside(text, name);
    }
    // "SHA-256: 9f86..."
    let titled = || {
        let (title, value) = text.rsplit_once(':')?;
        let (algorithms, value) = alone(value)?;
        let known = Algorithm::named(title.trim()).filter(|one| algorithms.contains(one));
        Some((known.map_or(algorithms, |one| vec![one]), value))
    };
    let line = || read_line(text, None).map(|(_, algorithms, value)| (algorithms, value));
    titled().or_else(line)
}

/// The value of this file among several.
fn beside(text: &str, name: &str) -> Option<(Vec<Algorithm>, String)> {
    let mut rest = text;
    while let Some(word) = rest.split_whitespace().next() {
        let start = rest.find(word)?;
        let before = &text[..text.len() - rest.len() + start];
        rest = &rest[start + word.len()..];
        let algorithms = Algorithm::matching(word);
        if algorithms.is_empty() {
            continue;
        }
        let after = rest.trim_start().trim_start_matches('*').strip_prefix(name);
        if after.is_some_and(|after| after.is_empty() || after.starts_with(' ')) {
            return Some((algorithms, word.into()));
        }
        // SHA256 (name) = value
        if let Some(tag) = before.trim_end().strip_suffix(&format!("({name}) ="))
            && let Some(one) = tag
                .split_whitespace()
                .next_back()
                .and_then(Algorithm::named)
            && one.accepts(word)
        {
            return Some((vec![one], word.into()));
        }
    }
    None
}

type Parts = (String, Vec<Algorithm>, String);

/// `hint` is the algorithm in the name of the list.
fn read_line(line: &str, hint: Option<Algorithm>) -> Option<Parts> {
    if let Some((name, value)) = read_link(line.trim_end()) {
        return Some((name, vec![Algorithm::Ed2k], value.into()));
    }
    let candidates = |value: &str| match hint {
        Some(hint) if hint.accepts(value) => vec![hint],
        _ => Algorithm::matching(value),
    };
    // SFV has the value at the end, and names can look like values.
    let last = |line: &str| {
        let (file, value) = line.trim_end().rsplit_once([' ', '\t'])?;
        let algorithms = candidates(value);
        let fits = value.len() == 8 && !algorithms.is_empty() && !file.trim_end().is_empty();
        fits.then(|| (file.trim_end().into(), algorithms, value.into()))
    };
    if hint == Some(Algorithm::Crc32)
        && let Some(parts) = last(line)
    {
        return Some(parts);
    }
    let (escaped, line) = match line.strip_prefix('\\') {
        Some(line) => (true, line),
        None => (false, line),
    };
    let name = |name: &str| {
        if escaped {
            unescape(name)
        } else {
            name.to_owned()
        }
    };
    // SHA256 (name) = value, and OpenSSL without the spaces.
    if let Some((start, value)) = line.rsplit_once('=')
        && let Some((tag, rest)) = start.split_once('(')
        && let Some(file) = rest.trim_end().strip_suffix(')')
        && let Some(algorithm) = Algorithm::named(tag.trim())
        && algorithm.accepts(value.trim())
    {
        return Some((name(file), vec![algorithm], value.trim().into()));
    }
    // The second mark means that the file was read as bytes.
    if let Some((value, file)) = line.split_once(' ')
        && let algorithms = candidates(value)
        && !algorithms.is_empty()
        && let Some(file) = file.strip_prefix([' ', '*']).or(Some(file))
        && !file.is_empty()
    {
        return Some((name(file), algorithms, value.into()));
    }
    last(line)
}

/// Whether the name of a file is one that lists have.
pub fn named_like_one(path: &Path) -> bool {
    hinted(path).is_some()
}

/// Whether it is such a name, and the algorithm in it, if that is clear.
fn hinted(path: &Path) -> Option<Option<Algorithm>> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    let stem = name.strip_suffix(".txt").unwrap_or(&name);
    if let Some((_, extension)) = stem.rsplit_once('.') {
        match extension {
            "sfv" => return Some(Some(Algorithm::Crc32)),
            "sum" | "checksum" | "checksums" => return Some(None),
            // Most programs mean BLAKE2b with 512 bits by this.
            "b2" | "b3" => return Some(Algorithm::named(extension)),
            _ => {
                let extension = extension.strip_suffix("sums").unwrap_or(extension);
                let extension = extension.strip_suffix("sum").unwrap_or(extension);
                if let Some(algorithm) = Algorithm::named(extension) {
                    return Some(Some(algorithm));
                }
            }
        }
    }
    let end = ["sums", "sum"]
        .iter()
        .find_map(|end| stem.strip_suffix(end));
    if let Some(start) = end {
        // SHA256SUMS, or tool_1.2_SHA256SUMS.
        let word = start.rsplit(['_', '-', '.', ' ']).next().unwrap_or(start);
        if let Some(algorithm) = Algorithm::named(start).or_else(|| Algorithm::named(word)) {
            return Some(Some(algorithm));
        }
        if start.ends_with("check") {
            return Some(None);
        }
    }
    (stem == "ed2k" && name != stem).then_some(Some(Algorithm::Ed2k))
}

/// The file that a list with only a value belongs to: a.iso of a.iso.sha256.txt.
fn described(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    let name = name.strip_suffix(".txt").unwrap_or(name);
    Some(name.rsplit_once('.').map_or(name, |(name, _)| name))
}

/// A name in a list as a path that stays below its folder.
fn inside(name: &str) -> Option<PathBuf> {
    let path: PathBuf = Path::new(name)
        .components()
        .filter(|part| *part != Component::CurDir)
        .collect();
    let stays = path.components().all(|p| matches!(p, Component::Normal(_)));
    (stays && !path.as_os_str().is_empty()).then_some(path)
}

/// Read the text of a list. `path` is where it lies.
pub fn read(text: &str, path: &Path) -> List {
    let hint = hinted(path).flatten();
    let mut list = List::default();
    let text = text.trim_start_matches('\u{feff}');
    for (number, line) in text.lines().enumerate() {
        // SFV has comments with a semicolon. A name can start with the other one.
        let comment =
            line.starts_with(';') || line.starts_with('#') && hint != Some(Algorithm::Crc32);
        if line.trim().is_empty() || comment {
            continue;
        }
        if let Some((name, algorithms, value)) = read_line(line, hint) {
            list.lines.push(Line {
                path: inside(&name),
                name,
                algorithms,
                value,
            });
        } else if let Some((algorithms, value)) = pasted(line, "")
            && let Some(name) = described(path)
        {
            // Only the value, in a file such as a.iso.sha256.
            list.lines.push(Line {
                name: name.into(),
                path: inside(name),
                algorithms: hint
                    .filter(|one| one.accepts(&value))
                    .map_or(algorithms, |one| vec![one]),
                value,
            });
        } else {
            list.unknown.push(number + 1);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const M: &str = "900150983cd24fb0d6963f7d28e17f72";

    fn one(text: &str, path: &str) -> (String, Vec<Algorithm>, String) {
        let list = read(text, Path::new(path));
        assert_eq!(list.unknown, [0; 0], "{text}");
        let [line] = <[Line; 1]>::try_from(list.lines).unwrap();
        (line.name, line.algorithms, line.value)
    }

    #[test]
    fn lists_of_many_programs_can_be_read() {
        use Algorithm::*;
        for (text, path, name, algorithms, value) in [
            (
                format!("{A}  a b.zip"),
                "SHA256SUMS",
                "a b.zip",
                vec![Sha256],
                A,
            ),
            (format!("{A} *a.zip"), "x.sha256", "a.zip", vec![Sha256], A),
            (format!("{A}  a.zip"), "x.b3", "a.zip", vec![Blake3], A),
            (
                format!("{A}  a.zip"),
                "sums.txt",
                "a.zip",
                vec![Sha256, Sha3_256, Blake3, Sm3],
                A,
            ),
            (
                format!("SHA256 (a (1).zip) = {A}"),
                "CHECKSUMS",
                "a (1).zip",
                vec![Sha256],
                A,
            ),
            (
                format!("SHA2-256(a.zip)= {A}"),
                "x",
                "a.zip",
                vec![Sha256],
                A,
            ),
            (
                format!("\\{M}  a\\\\b\\nc"),
                "MD5SUMS",
                "a\\b\nc",
                vec![Md5],
                M,
            ),
            (
                "; made by x\na b.mkv 352441C2".into(),
                "x.sfv",
                "a b.mkv",
                vec![Crc32],
                "352441C2",
            ),
            (A.into(), "a.iso.sha256", "a.iso", vec![Sha256], A),
            (A.into(), "a.iso.sha256.txt", "a.iso", vec![Sha256], A),
            (
                "20240101 a.mp4 352441C2".into(),
                "x.sfv",
                "20240101 a.mp4",
                vec![Crc32],
                "352441C2",
            ),
            (
                "#1 a.mp3 352441C2".into(),
                "x.sfv",
                "#1 a.mp3",
                vec![Crc32],
                "352441C2",
            ),
            (
                format!("ed2k://|file|a%20b.avi|3|{M}|h=X|/"),
                "ed2k.txt",
                "a b.avi",
                vec![Ed2k],
                M,
            ),
        ] {
            assert_eq!(
                one(&text, path),
                (name.into(), algorithms, value.into()),
                "{text}"
            );
        }
        assert_eq!(read("hello\n\nworld", Path::new("a")).unknown, [1, 3]);
    }

    #[test]
    fn a_list_reads_back_as_it_was_written() {
        let names = ["a b.txt", "docs/é.txt", "odd\\ \nname", " 352441c2 "];
        for algorithms in [
            &[Algorithm::Sha256][..],
            &[Algorithm::Sha256, Algorithm::Md5],
            &[Algorithm::Blake3],
        ] {
            let entries = names.map(|name| Entry {
                name: name.into(),
                size: 3,
                values: vec![A.into(), M.into()],
            });
            let text = write(algorithms, &entries);
            let list = read(&text, Path::new(&file_name(algorithms)));
            assert_eq!(list.unknown, [0; 0], "{text}");
            let read: Vec<_> = list
                .lines
                .iter()
                .map(|line| (line.name.as_str(), line.algorithms[0]))
                .collect();
            let expected: Vec<_> = names
                .iter()
                .flat_map(|name| algorithms.iter().map(|one| (*name, *one)))
                .collect();
            assert_eq!(read, expected, "{text}");
        }
    }

    #[test]
    fn sfv_keeps_names_that_look_like_values_or_comments() {
        for name in ["20240101 a", "a 20240101", ";a", "#a", " a ", "\\a", "a\nb"] {
            let entry = Entry {
                name: name.into(),
                size: 3,
                values: vec!["352441c2".into()],
            };
            let text = write(&[Algorithm::Crc32], &[entry]);
            assert_eq!(one(&text, "x.sfv").0, name, "{text}");
        }
    }

    #[test]
    fn a_list_never_leads_out_of_its_folder() {
        for name in ["../a", "/etc/passwd", "a/../../b", "", ".", ".."] {
            assert_eq!(inside(name), None, "{name}");
        }
        assert_eq!(inside("./a/b"), Some("a/b".into()));
    }

    #[test]
    fn only_names_of_lists_are_offered_to_verify() {
        for (name, found) in [
            ("SHA256SUMS", Some(Some(Algorithm::Sha256))),
            ("SHA256SUMS.txt", Some(Some(Algorithm::Sha256))),
            ("terraform_1.2_SHA256SUMS", Some(Some(Algorithm::Sha256))),
            ("a.iso.sha512", Some(Some(Algorithm::Sha512))),
            ("a.md5sum", Some(Some(Algorithm::Md5))),
            ("a.sfv", Some(Some(Algorithm::Crc32))),
            ("CHECKSUMS", Some(None)),
            ("checksums.txt", Some(None)),
            ("SHA256SUMS.asc", None),
            ("notes.txt", None),
            ("sums", None),
            ("ed2k", None),
        ] {
            assert_eq!(hinted(Path::new(name)), found, "{name}");
        }
    }

    #[test]
    fn a_pasted_value_tells_its_algorithms() {
        let found = |text: &str| pasted(text, "b.zip").map(|(algorithms, _)| algorithms);
        assert_eq!(
            found(&format!(" {}\n", M.to_uppercase())).unwrap()[0],
            Algorithm::Md5
        );
        assert_eq!(
            found(&format!("SHA-256: {A}")),
            Some(vec![Algorithm::Sha256])
        );
        assert_eq!(found(&format!("{A}  a.iso")).unwrap().len(), 4);
        assert_eq!(found("ba78 16bf"), Algorithm::matching("ba7816bf").into());
        assert_eq!(found("hello"), None);
        assert_eq!(found(&A[1..]), None);
        // A value in groups is not a short value with a name.
        let groups = format!("{} {} {}", &A[..8], &A[8..32], &A[32..]);
        assert_eq!(pasted(&groups, "").unwrap().1, A);
        // Of several lines, the one of this file counts.
        let other = A.replace('b', "c");
        for text in [
            format!("{other}  a.zip {A}  b.zip"),
            format!("SHA256 (a.zip) = {other} SHA256 (b.zip) = {A}"),
        ] {
            assert_eq!(pasted(&text, "b.zip").unwrap().1, A);
            assert_eq!(pasted(&text, "c.zip"), None);
        }
    }
}
