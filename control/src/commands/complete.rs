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
    let common = common(spec);
    let options = || {
        let own = spec.args.iter().map(|arg| arg.syntax);
        own.filter(|syntax| syntax.starts_with("--"))
            .chain(common.iter().map(|(syntax, _)| *syntax))
            .chain(["--help"])
    };
    let mut positional = spec.args.iter().filter(|arg| !arg.syntax.starts_with('-'));
    let mut place = positional.next();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word == "--" {
            return vec![];
        }
        if word.starts_with("--") {
            let takes = options()
                .find(|syntax| syntax.split(' ').next() == Some(word))
                .is_some_and(|syntax| syntax.contains(' '));
            if takes && words.next().is_none() {
                return spec
                    .args
                    .iter()
                    .find(|arg| arg.syntax.split(' ').next() == Some(word))
                    .map_or(vec![], values);
            }
        } else if place.is_some_and(|arg| arg.shape != Shape::Many) {
            place = positional.next();
        }
    }
    place
        .map_or(vec![], values)
        .into_iter()
        .chain(options().filter_map(|syntax| syntax.split(' ').next()))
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
    }
}
