//! Read a command line with the definition of the command.
use super::{Arg, Call, Failure, Kind, Object, Place, Shape, Spec, Value, settings::Page};
use serde_json::Value as Json;

/// A command line that is ready to send.
#[derive(Debug)]
pub struct Parsed {
    pub call: Call,
    pub window: Option<u64>,
    pub json: bool,
    pub help: bool,
}

fn number<T: std::str::FromStr>(option: &str, text: &str) -> Result<T, Failure> {
    text.parse()
        .map_err(|_| Failure::usage(format!("{option} needs a number, not {text:?}.")))
}

/// A wrapper can repeat an option. Only two different numbers are an error,
/// because the command could reach the wrong target.
fn once<T: std::str::FromStr + PartialEq>(
    option: &str,
    old: Option<T>,
    text: &str,
) -> Result<Option<T>, Failure> {
    let new = number(option, text)?;
    if old.is_some_and(|old| old != new) {
        return Err(Failure::usage(format!("Use {option} only once.")));
    }
    Ok(Some(new))
}

fn value(arg: &Arg, text: &str) -> Result<Json, Failure> {
    Ok(match arg.kind {
        // The launcher reads a secret later.
        Kind::Flag | Kind::Secret => Json::Bool(true),
        Kind::Integer { min, max } => {
            let n = number::<i128>(arg.syntax, text)?;
            if !(i128::from(min)..=i128::from(max)).contains(&n) {
                return Err(Failure::usage(format!(
                    "{} needs an integer from {min} to {max}, not {text:?}.",
                    arg.syntax
                )));
            }
            if n < 0 {
                (n as i64).into()
            } else {
                (n as u64).into()
            }
        }
        Kind::Number { max } => {
            let n = number::<f64>(arg.syntax, text)?;
            // Nonfinite numbers become JSON null, which would drop a timeout.
            if !n.is_finite() || n.abs() > max {
                return Err(Failure::usage(format!(
                    "{} needs a finite number in range, not {text:?}.",
                    arg.syntax
                )));
            }
            n.into()
        }
        Kind::Text => text.into(),
        Kind::Path if text.is_empty() => {
            return Err(Failure::usage(format!(
                "{} needs a nonempty path.",
                arg.syntax
            )));
        }
        Kind::Path => std::path::absolute(super::edit::local_path(text)?)?
            .into_os_string()
            .into_string()
            .map_err(|_| Failure::usage("Use a UTF-8 path."))?
            .into(),
        Kind::Choice(names) => {
            // Notifications was a page of Settings. The request turns it into Tools.
            let of_settings =
                matches!(<Page as Value>::KIND, Kind::Choice(pages) if pages == names);
            let former = text == "notifications" && of_settings;
            if !names.contains(&text) && !former {
                return Err(Failure::usage(format!(
                    "Use {} for {}, not {text:?}.",
                    names.join(", "),
                    arg.syntax
                )));
            }
            text.into()
        }
    })
}

/// Options that every command with this object or place has.
pub(super) fn common(spec: &Spec) -> Vec<(&'static str, &'static str)> {
    let mut options = Vec::new();
    match spec.object {
        Object::Pane | Object::Tab => options.extend([
            (
                "--current",
                "The caller's own pane, the default inside GladTerm",
            ),
            ("--pane N", "A pane number from pane list"),
            ("--session N", "A session number"),
            ("--tab N", "A tab by its position, from 1"),
        ]),
        Object::Terminal => options.extend([
            (
                "--current",
                "The caller's own terminal, the default inside GladTerm",
            ),
            ("--session N", "A session number from terminal list"),
            ("--pane N", "The terminal in a pane of the window"),
            ("--tab N", "The only terminal in a tab, from 1"),
        ]),
        Object::Window | Object::Nothing => {}
    }
    if spec.place == Place::Window || matches!(spec.object, Object::Terminal) {
        options.push(("--window N", "A window number from window list"));
    }
    if spec.focus {
        options.push(("--focus", "Also select the result and give it the keyboard"));
    }
    options.push(("--json", "Print the result as JSON"));
    options
}

/// Read what follows the name of the command.
pub fn parse(spec: &'static Spec, words: &[String]) -> Result<Parsed, Failure> {
    let mut parsed = Parsed {
        call: Call::new(spec),
        window: None,
        json: false,
        help: false,
    };
    let common = common(spec);
    let trailing = spec.args.iter().find(|arg| arg.syntax.starts_with("-- "));
    let mut positional = spec.args.iter().filter(|arg| !arg.syntax.starts_with('-'));
    let mut place = positional.next();
    let mut words = words.iter();
    let mut literal = false;
    while let Some(word) = words.next() {
        let option = !literal && word.len() > 1 && word.starts_with('-');
        if option && word == "--" {
            if let Some(arg) = trailing {
                let rest: Vec<Json> = words
                    .map(|word| value(arg, word))
                    .collect::<Result<_, _>>()?;
                if rest.is_empty() {
                    return Err(Failure::usage("Expected a program after --."));
                }
                parsed.call.args.insert(arg.key.into(), rest.into());
                break;
            }
            literal = true;
            continue;
        }
        if !option {
            let Some(arg) = place else {
                return Err(Failure::usage(format!("Unexpected {word:?}.")));
            };
            let item = value(arg, word)?;
            if arg.shape == Shape::Many {
                push(&mut parsed.call, arg, item);
            } else {
                parsed.call.args.insert(arg.key.into(), item);
                place = positional.next();
            }
            continue;
        }
        let (name, inline) = match word.split_once('=') {
            Some((name, text)) => (name, Some(text)),
            None => (word.as_str(), None),
        };
        let flag = || match inline {
            Some(_) => Err(Failure::usage(format!("{name} takes no value."))),
            None => Ok(true),
        };
        let mut text = || {
            inline
                .or_else(|| words.next().map(String::as_str))
                .ok_or_else(|| Failure::usage(format!("{name} needs a value.")))
        };
        if let Some(arg) = spec
            .args
            .iter()
            .find(|arg| arg.syntax.split(' ').next() == Some(name))
        {
            let item = if arg.shape == Shape::Flag || arg.kind == Kind::Secret {
                flag()?.into()
            } else {
                value(arg, text()?)?
            };
            if arg.shape == Shape::Many {
                push(&mut parsed.call, arg, item);
            } else if parsed.call.args.insert(arg.key.into(), item).is_some() {
                return Err(Failure::usage(format!("Use {name} only once.")));
            }
            continue;
        }
        if matches!(name, "--help" | "-h") {
            parsed.help = true;
            return Ok(parsed);
        }
        if !common
            .iter()
            .any(|(syntax, _)| syntax.split(' ').next() == Some(name))
        {
            return Err(Failure::usage(format!(
                "Unknown option {name}. Put -- before text that starts with a hyphen."
            )));
        }
        let target = &mut parsed.call.target;
        match name {
            "--current" => target.current = flag()?,
            "--pane" => target.pane = once(name, target.pane, text()?)?,
            "--session" => target.session = once(name, target.session, text()?)?,
            "--tab" => target.tab = once(name, target.tab, text()?)?,
            "--window" => parsed.window = once(name, parsed.window, text()?)?,
            "--focus" => parsed.call.focus = flag()?,
            _ => parsed.json = flag()?,
        }
    }
    parsed.call.target.check(spec)?;
    spec.complete(&mut parsed.call.args)?;
    Ok(parsed)
}

fn push(call: &mut Call, arg: &Arg, item: Json) {
    let list = call
        .args
        .entry(arg.key)
        .or_insert_with(|| Json::Array(vec![]));
    if let Json::Array(list) = list {
        list.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, commands::*, permission::Level};
    use serde_json::json;

    #[test]
    fn every_command_accepts_what_help_and_completion_advertise() {
        for spec in GROUPS.iter().flat_map(|group| group.commands()) {
            let name = spec.name();
            let usage = spec.usage("gladterm");
            let complete_after = |words: &[String]| {
                let mut line: Vec<_> = name.split(' ').map(String::from).collect();
                line.extend_from_slice(words);
                line.push(String::new());
                complete(&line)
            };
            let options = complete_after(&[]);
            assert!(complete(&[String::new()]).contains(&spec.group), "{name}");
            if !spec.command.is_empty() {
                let commands = complete(&[spec.group.into(), String::new()]);
                assert!(commands.contains(&spec.command), "{name}");
            }
            assert!(
                options.contains(&"--help") && options.contains(&"--json"),
                "{name}"
            );
            for (field, description) in spec.fields {
                assert!(
                    usage.contains(field) && !description.trim().is_empty(),
                    "{name} {field}"
                );
            }
            if spec.fields.is_empty() {
                assert_eq!((spec.show)(Json::Null).unwrap(), "", "{name}");
            }
            for flag in ["--help", "-h"] {
                assert!(read(spec, flag).unwrap().help, "{name}");
            }
            let wrong = |words: &[String]| {
                let err = parse(spec, words).expect_err(&name);
                assert_eq!(err.code, Code::Usage, "{name} {words:?}");
                assert!(!err.message.is_empty(), "{name} {words:?}");
                assert_eq!(json!(err), json!({"code":"usage","error":err.message}));
            };
            wrong(&["--unknown-option".into()]);
            for (syntax, _) in common(spec) {
                let option = syntax.split(' ').next().unwrap();
                assert!(
                    usage.contains(syntax) && options.contains(&option),
                    "{name} {syntax}"
                );
                let mut words = vec![option.to_owned()];
                if syntax.contains(' ') {
                    wrong(&words);
                    words.push("1".into());
                } else {
                    wrong(&[format!("{option}=yes")]);
                }
                if syntax.contains(' ') {
                    wrong(&[words.clone(), vec![option.into(), "2".into()]].concat());
                }
                // The same again asks for nothing else.
                words.extend(words.clone());
                words.push("--help".into());
                assert!(parse(spec, &words).unwrap().help, "{name} {syntax}");
            }

            // Supply all arguments together, including optional and repeated ones.
            // Decode like the receiver, without executing any of these requests.
            let mut words = vec!["--json".to_owned()];
            for arg in spec.args {
                assert!(usage.contains(arg.syntax), "{name} {}", arg.key);
                let option = arg.syntax.split(' ').next().unwrap();
                if arg.shape == Shape::Required {
                    wrong(&words);
                }
                if option.starts_with("--") {
                    assert!(options.contains(&option), "{name} {option}");
                    words.push(option.into());
                    if matches!(arg.kind, Kind::Flag | Kind::Secret) {
                        wrong(&[format!("{option}=yes")]);
                        continue;
                    }
                    wrong(&words);
                }
                let sample = match arg.kind {
                    Kind::Choice(names) => {
                        let found = complete_after(&words);
                        for choice in names {
                            assert!(
                                found.contains(choice) && usage.contains(choice),
                                "{name} {choice}"
                            );
                        }
                        names[0]
                    }
                    Kind::Path => {
                        assert!(complete_after(&words).contains(&":files"), "{name}");
                        "中文 file"
                    }
                    Kind::Number { .. } => "1.5",
                    Kind::Integer { .. } | Kind::Text => "1",
                    Kind::Flag | Kind::Secret => unreachable!(),
                };
                if arg.shape == Shape::Many && option.starts_with("--") && option != "--" {
                    words.extend([sample.into(), option.into()]);
                }
                words.push(sample.into());
            }
            let Parsed {
                mut call,
                json,
                help,
                ..
            } = parse(spec, &words).unwrap_or_else(|e| panic!("{name} {words:?}: {e}"));
            assert!(json && !help, "{name}");
            for secret in call.secrets() {
                *secret = "from stdin".into();
            }
            let call: Call = serde_json::from_value(json!(call)).unwrap();
            match spec.place {
                Place::Window => WindowRequest::new(&call).map(drop),
                Place::Service => ServiceRequest::new(&call).map(drop),
                Place::Launcher => LauncherRequest::new(&call).map(drop),
            }
            .unwrap_or_else(|e| panic!("{name} {words:?}: {e}"));
        }
    }

    #[allow(dead_code)]
    mod sample {
        use super::*;
        requests! {
            InWindow Window "sample"
                /// Resize something.
                Resize "resize" Layout on Pane focus -> Nothing, covers [] {
                    /// Side.
                    side: Direction = "SIDE",
                    /// Cells.
                    by: Option<u32> = "--by N",
                    /// Where.
                    cwd: Option<FilePath> = "--cwd DIR",
                    /// Quietly.
                    quiet: bool = "--quiet",
                    /// Program.
                    argv: Vec<String> = "-- COMMAND ...",
                }
        }
        requests! {
            InService Service "sample"
                /// Send text.
                Send "send" Input on Terminal -> Nothing, covers [] {
                    /// Text.
                    text: Vec<String> = "TEXT ...",
                }
        }
    }

    fn read(spec: &'static Spec, line: &str) -> Result<Parsed, Failure> {
        let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        parse(spec, &words)
    }

    #[test]
    fn typed_arguments_targets_and_a_literal_program() {
        let spec = &sample::InWindow::SPECS[0];
        let dir = crate::native("/a");
        let line =
            format!("left --by=3 --pane 7 --focus --json --window 9 --cwd {dir} -- make --by x");
        let parsed = read(spec, &line).unwrap();
        assert_eq!(
            Json::Object(parsed.call.args.clone()),
            json!({"side":"left","by":3,"cwd":dir,"quiet":false,"argv":["make","--by","x"]})
        );
        assert_eq!(parsed.call.target.pane, Some(7));
        assert!(parsed.call.focus && parsed.json && parsed.window == Some(9));
        assert!(matches!(
            sample::InWindow::parse("resize", &parsed.call.args),
            Some(Ok(sample::InWindow::Resize {
                side: Direction::Left,
                by: Some(3),
                quiet: false,
                ..
            }))
        ));
        assert_eq!(parsed.call.level(spec), Level::Input);
        assert!(read(spec, "--help").unwrap().help);
    }

    #[test]
    fn wrong_arguments_are_usage_errors() {
        let spec = &sample::InWindow::SPECS[0];
        for line in [
            "",
            "sideways",
            "left right",
            "left --by many",
            "left --by",
            "left --by 1 --by 2",
            "left --pane 1 --tab 2",
            "left --unknown",
            "left --quiet=false",
            "left --focus=false",
            "left --",
        ] {
            assert_eq!(read(spec, line).unwrap_err().code, Code::Usage, "{line}");
        }
    }

    #[test]
    fn text_after_a_separator_can_start_with_a_hyphen() {
        let spec = &sample::InService::SPECS[0];
        assert!(read(spec, "-rf").is_err());
        let parsed = read(spec, "--session 3 rm -- -rf --session").unwrap();
        assert_eq!(parsed.call.args["text"], json!(["rm", "-rf", "--session"]));
        assert_eq!(parsed.call.target.session, Some(3));
        // This command has no --focus.
        assert!(read(spec, "a --focus").is_err());
    }

    #[test]
    fn help_shows_only_what_the_command_accepts() {
        let window = sample::InWindow::SPECS[0].usage("gladterm");
        assert!(window.contains("sample resize SIDE [--by N]"), "{window}");
        assert!(window.contains("--focus") && window.contains("--tab N"));
        let service = sample::InService::SPECS[0].usage("gladterm");
        assert!(!service.contains("--focus"));
    }
}
