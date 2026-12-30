//! Candidates for the shell completions, from the same definitions as the help.
use super::{Arg, GROUPS, Kind, Shape, Spec, find, group, parse::common};

/// Tells the shell to complete a file or folder.
pub const FILES: &str = ":files";

fn values(arg: &Arg) -> Vec<&'static str> {
    match arg.kind {
        Kind::Choice(names) => names.to_vec(),
        Kind::Path => vec![FILES],
        _ => vec![],
    }
}

/// What can follow. The last word is the one that the user is typing.
pub fn complete(words: &[String]) -> Vec<&'static str> {
    let Some((word, before)) = words.split_last() else {
        return vec![];
    };
    let found = match before {
        [] => GROUPS
            .iter()
            .filter(|group| group.commands().next().is_some())
            .map(|group| group.name)
            .collect(),
        [name, rest @ ..] => match (find(name), rest) {
            (Some(spec), rest) => arguments(spec, rest),
            (None, []) => group(name).map_or(vec![], |group| {
                let names = group.commands().map(|spec| spec.command);
                names.chain(["--help"]).collect()
            }),
            (None, [command, rest @ ..]) => {
                find(&format!("{name} {command}")).map_or(vec![], |spec| arguments(spec, rest))
            }
        },
    };
    found
        .into_iter()
        .filter(|name| *name == FILES || name.starts_with(word.as_str()))
        .collect()
}

fn arguments(spec: &'static Spec, words: &[String]) -> Vec<&'static str> {
    let mut options: Vec<_> = spec
        .args
        .iter()
        .filter(|arg| arg.syntax.starts_with("--"))
        .map(|arg| (arg.syntax, Some(arg)))
        .chain(common(spec).into_iter().map(|(syntax, _)| (syntax, None)))
        .chain([("--help", None)])
        .collect();
    let mut positional = spec.args.iter().filter(|arg| !arg.syntax.starts_with('-'));
    let mut place = positional.next();
    let mut literal = false;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if !literal && word == "--" {
            if spec.args.iter().any(|arg| arg.syntax.starts_with("-- ")) {
                return vec![];
            }
            literal = true;
            options.clear();
        } else if !literal && word.starts_with("--") {
            let (name, inline) = word
                .split_once('=')
                .map_or((word.as_str(), false), |(n, _)| (n, true));
            let Some(&(syntax, arg)) = options
                .iter()
                .find(|(s, _)| s.split(' ').next() == Some(name))
            else {
                continue;
            };
            if syntax.contains(' ') && !inline && words.next().is_none() {
                return arg.map_or(vec![], values);
            }
            // The common target flags exclude one another. A command's own
            // --session can be repeatable, for example in search terminals.
            let target =
                |s: &str| matches!(s, "--current" | "--pane N" | "--session N" | "--tab N");
            if arg.is_none() && target(syntax) {
                options.retain(|(s, arg)| arg.is_some() || !target(s));
            } else if arg.is_none_or(|a| a.shape != Shape::Many) {
                options.retain(|(s, _)| *s != syntax);
            }
        } else if place.is_some_and(|arg| arg.shape != Shape::Many) {
            place = positional.next();
        }
    }
    place
        .map_or(vec![], values)
        .into_iter()
        .chain(
            options
                .into_iter()
                .filter_map(|(syntax, _)| syntax.split(' ').next()),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(line: &str) -> Vec<&'static str> {
        complete(&line.split(' ').map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn completes_groups_commands_options_and_values() {
        assert!(after("").contains(&"terminal"));
        assert_eq!(after("term"), ["terminal"]);
        assert_eq!(after("terminal li"), ["list"]);
        assert_eq!(after("terminal list --js"), ["--json"]);
        assert_eq!(after("skill --in"), ["--install"]);
        assert_eq!(after("skill --install cl"), ["claude"]);
        // The value of a number is not an option.
        assert!(after("pane list --window ").is_empty());
        assert!(after("no such ").is_empty());
        assert_eq!(after("file open -- -"), [FILES]);
        assert!(after("tab new -- app --js").is_empty());
        assert!(after("terminal get --session 3 --pa").is_empty());
        assert!(after("terminal get --window=2 --win").is_empty());
        assert_eq!(after("search terminals --session 3 --ses"), ["--session"]);
        assert_eq!(after("agent wait --until ready --unt"), ["--until"]);
    }
}
