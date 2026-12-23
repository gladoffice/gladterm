//! Windows shows nothing when a program without a console panics. Note the
//! place in a small file that only this user can open.
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    panic::{self, PanicHookInfo},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Start again after this many bytes.
const LIMIT: u64 = 64 * 1024;

/// Write later panics of this program to `crash.log`.
pub fn start(program: &'static str, version: &'static str) {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        // The desktop keeps its data beside the sockets.
        if let Ok(runtime) = crate::runtime_dir()
            && let Some(dir) = runtime.parent()
        {
            let _ = write(&dir.join("crash.log"), program, version, info);
        }
        previous(info);
    }));
}

fn write(path: &Path, program: &str, version: &str, info: &PanicHookInfo) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    let full = path.metadata().is_ok_and(|info| info.len() > LIMIT);
    let mut options = OpenOptions::new();
    if full {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let place = info.location().map(ToString::to_string);
    let entry = format!(
        "{program} {version}, Unix time {}, {}: {}\n",
        time.as_secs(),
        place.as_deref().unwrap_or("unknown place"),
        message(info),
    );
    // One call keeps the entries of two programs apart.
    options.create(true).open(path)?.write_all(entry.as_bytes())
}

/// Only text from the source code. A formatted message can quote anything, such
/// as the text of a terminal in an error about a slice.
fn message<'a>(info: &'a PanicHookInfo) -> &'a str {
    if let Some(text) = info.payload().downcast_ref::<&'static str>() {
        return text;
    }
    let text = info
        .payload()
        .downcast_ref::<String>()
        .map_or("", String::as_str);
    // These contain numbers at most.
    if [
        "index out of bounds: the len is ",
        "range end index ",
        "range start index ",
    ]
    .iter()
    .any(|start| text.starts_with(start))
    {
        return text;
    }
    let unwrap = "called `Result::unwrap()` on an `Err` value";
    if text.starts_with(unwrap) {
        return unwrap;
    }
    "message left out, because it can contain your text"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn entries_name_the_place_but_never_quote_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gladterm/crash.log");
        let result = Arc::new(Mutex::new(Vec::new()));
        let previous = panic::take_hook();
        let (file, results) = (path.clone(), result.clone());
        let thread = std::thread::current().id();
        panic::set_hook(Box::new(move |info| {
            if std::thread::current().id() == thread {
                let written = write(&file, "gladtermd", "1.2.3", info);
                results.lock().unwrap().push(written.is_ok());
            }
        }));
        let secret = String::from("pässword");
        let crashes: [&dyn Fn(); 5] = [
            &|| panic!("a fixed text"),
            &|| panic!("read {secret}"),
            &|| drop(secret[..2].to_owned()),
            &|| std::hint::black_box(Err::<(), _>(secret.clone())).unwrap(),
            &|| {
                let list = secret.as_bytes();
                std::hint::black_box(list[list.len() + 1]);
            },
        ];
        for crash in crashes {
            assert!(panic::catch_unwind(panic::AssertUnwindSafe(crash)).is_err());
        }
        panic::set_hook(previous);
        assert_eq!(*result.lock().unwrap(), [true; 5]);
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 5);
        assert!(lines.iter().all(|line| {
            line.starts_with("gladtermd 1.2.3, Unix time ") && line.contains(".rs:")
        }));
        assert!(!text.contains("word"));
        assert!(lines[0].ends_with(": a fixed text"));
        assert!(lines[3].ends_with("on an `Err` value"));
        assert!(lines[4].contains("the len is 9 but the index is 10"));
    }
}
