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

fn value(arg: &Arg, text: &str) -> Result<Json, Failure> {
    Ok(match arg.kind {
        // The launcher reads a secret later.
        Kind::Flag | Kind::Secret => Json::Bool(true),
        Kind::Integer => number::<i64>(arg.syntax, text)?.into(),
        Kind::Number => number::<f64>(arg.syntax, text)?.into(),
        Kind::Text => text.into(),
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
            "--pane" => target.pane = Some(number(name, text()?)?),
            "--session" => target.session = Some(number(name, text()?)?),
            "--tab" => target.tab = Some(number(name, text()?)?),
            "--window" => parsed.window = Some(number(name, text()?)?),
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
