//! Help on the terminal and the reference in docs/cli.md.
use super::{Code, GROUPS, Group, Kind, Shape, Spec, parse::common};
use std::fmt::Write;

fn line(out: &mut String, left: &str, right: &str) {
    writeln!(out, "  {left:<24} {right}").unwrap();
}

impl Spec {
    fn synopsis(&self) -> String {
        let mut text = self.name();
        for arg in self.args {
            text.push(' ');
            match arg.shape {
                Shape::Required => text.push_str(arg.syntax),
                _ => write!(text, "[{}]", arg.syntax).unwrap(),
            }
        }
        text
    }

    /// The help of one command. `program` is how the caller started GladTerm.
    pub fn usage(&self, program: &str) -> String {
        let mut out = format!("Usage: {program} {} [OPTIONS]\n", self.synopsis());
        for text in self.help.lines() {
            writeln!(out, "{}", text.trim()).unwrap();
        }
        if !self.args.is_empty() {
            out.push_str("\nArguments\n");
        }
        for arg in self.args {
            let mut help = arg.help.trim().to_owned();
            if let Kind::Choice(names) = arg.kind {
                write!(help, " One of {}.", names.join(", ")).unwrap();
            }
            line(&mut out, arg.syntax, &help);
        }
        out.push_str("\nOptions\n");
        for (syntax, help) in common(self) {
            line(&mut out, syntax, help);
        }
        if !self.fields.is_empty() {
            let names: Vec<_> = self.fields.iter().map(|(name, _)| *name).collect();
            write!(out, "\nJSON fields: {}\n", names.join(", ")).unwrap();
        }
        writeln!(out, "\nPermission: {}", self.level.name()).unwrap();
        out
    }
}

pub fn group_help(group: &Group, program: &str) -> String {
    let mut out = format!(
        "Usage: {program} {} COMMAND [OPTIONS]\n{}\n\n",
        group.name, group.summary
    );
    for spec in group.commands() {
        line(&mut out, spec.command, spec.summary());
    }
    writeln!(
        out,
        "\n{program} {} COMMAND --help shows the options.",
        group.name
    )
    .unwrap();
    out
}

/// The groups that have commands, one per line.
pub fn overview() -> String {
    let mut out = String::new();
    for group in GROUPS.iter().filter(|g| g.commands().next().is_some()) {
        line(&mut out, group.name, group.summary);
    }
    out
}

/// The generated part of docs/cli.md.
pub fn reference() -> String {
    let mut out = String::from("| Exit code | Meaning |\n|---|---|\n| 0 | Done |\n");
    for (code, help) in Code::ALL {
        writeln!(out, "| {} | {help} |", *code as i32).unwrap();
    }
    for group in GROUPS.iter().filter(|g| g.commands().next().is_some()) {
        write!(out, "\n### {}\n\n{}\n", group.name, group.summary).unwrap();
        for spec in group.commands() {
            let usage = spec.usage("gladterm");
            write!(out, "\n#### {}\n\n```text\n{usage}```\n", spec.name()).unwrap();
            if !spec.fields.is_empty() {
                out.push_str("\n| JSON field | Meaning |\n|---|---|\n");
                for (name, help) in spec.fields {
                    writeln!(out, "| `{name}` | {} |", help.trim()).unwrap();
                }
            }
        }
    }
    out
}
