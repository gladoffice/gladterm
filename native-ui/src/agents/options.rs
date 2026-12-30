//! What GladTerm knows about the options of agents. Everything else belongs to
//! the agent alone.
use crate::worker::profile::Harness;

enum Takes {
    Nothing,
    One,
    /// All words up to the next option.
    Many,
}
use Takes::{Many, Nothing, One};

enum Rule {
    /// It only sets up the agent, so a resumed conversation gets it again.
    Again,
    /// The same, but the agent then runs commands without a question, unless the
    /// value is `false`.
    Unasked,
    /// The same with one of these values.
    UnaskedIf(&'static [&'static str]),
    /// With this value it never asks, but a sandbox or a refusal still holds
    /// commands back. This deserves no warning.
    QuietIf(&'static str),
    /// The same as above without a value.
    Quiet,
    /// A setting of Codex as `key=value`.
    Config,
    /// The launcher passes its own value for Chat.
    Ours,
}
use Rule::{Again, Config, Ours, Quiet, QuietIf, Unasked, UnaskedIf};

/// A setting of Codex that skips questions, and one that only never asks.
const CONFIG_UNASKED: (&str, &str) = ("sandbox_mode", "danger-full-access");
const CONFIG_QUIET: (&str, &str) = ("approval_policy", "never");

/// Its names, its values and what GladTerm does with it.
type Known = (&'static [&'static str], Takes, Rule);

const CLAUDE: &[Known] = &[
    (&["--settings"], One, Ours),
    (&["--dangerously-skip-permissions"], Nothing, Unasked),
    (&["--allow-dangerously-skip-permissions"], Nothing, Again),
    (
        &["--permission-mode"],
        One,
        UnaskedIf(&["bypassPermissions"]),
    ),
    (&["--model"], One, Again),
    (&["--fallback-model"], One, Again),
    (&["--effort"], One, Again),
    (&["--system-prompt"], One, Again),
    (&["--append-system-prompt"], One, Again),
    (&["--disable-slash-commands"], Nothing, Again),
    (&["--setting-sources"], One, Again),
    (&["--plugin-dir"], One, Again),
    (&["--add-dir"], Many, Again),
    (&["--allowedTools", "--allowed-tools"], Many, Again),
    (&["--disallowedTools", "--disallowed-tools"], Many, Again),
    (&["--tools"], Many, Again),
    (&["--mcp-config"], Many, Again),
    (&["--strict-mcp-config"], Nothing, Again),
    (&["--restricted"], Nothing, Again),
    (&["--safe-mode"], Nothing, Again),
    (&["--ax-screen-reader"], Nothing, Again),
    (&["--chrome"], Nothing, Again),
    (&["--no-chrome"], Nothing, Again),
    (&["--ide"], Nothing, Again),
    (&["--verbose"], Nothing, Again),
];

const CODEX: &[Known] = &[
    (&["--remote"], One, Ours),
    (
        &["--dangerously-bypass-approvals-and-sandbox", "--yolo"],
        Nothing,
        Unasked,
    ),
    (&["--ask-for-approval", "-a"], One, QuietIf("never")),
    (
        &["--sandbox", "-s"],
        One,
        UnaskedIf(&["danger-full-access"]),
    ),
    (&["--approve-for-me"], Nothing, Again),
    (&["--model", "-m"], One, Again),
    (&["--profile", "-p"], One, Again),
    (&["--config", "-c"], One, Config),
    (&["--strict-config"], Nothing, Again),
    (&["--enable"], One, Again),
    (&["--disable"], One, Again),
    (&["--add-dir"], One, Again),
    (&["--oss"], Nothing, Again),
    (&["--local-provider"], One, Again),
    (&["--search"], Nothing, Again),
    (&["--no-alt-screen"], Nothing, Again),
    (&["--no-daemon"], Nothing, Again),
];

const OPENCODE: &[Known] = &[(
    &["--auto", "--yolo", "--dangerously-skip-permissions"],
    Nothing,
    Unasked,
)];

/// Agents without a launcher. These options are only for the warning. Each one
/// was confirmed for the terminal interface in December 2026, in the source, the
/// documentation or the published package of the agent. Do not add others by
/// analogy: the same name can mean less elsewhere. tests/agents/trial.py tries them
/// with the real programs. Amp and pi never ask. A settings
/// file or `--settings` can have the same effect, which stays without a warning.
const OTHERS: &[(&str, &[Known])] = &[
    (
        "agy",
        &[(&["--dangerously-skip-permissions"], Nothing, Unasked)],
    ),
    (
        "cline",
        &[
            (&["--yolo", "-y"], Nothing, Unasked),
            (&["--auto-approve", "--autoapprove"], One, Unasked),
        ],
    ),
    (
        "copilot",
        &[
            (
                &["--allow-all", "--yolo", "--allow-all-tools"],
                Nothing,
                Unasked,
            ),
            (&["--allow-tool"], One, UnaskedIf(&["shell"])),
        ],
    ),
    (
        "cursor-agent",
        &[(&["--force", "-f", "--yolo"], Nothing, Unasked)],
    ),
    (
        "devin",
        &[(
            &["--permission-mode"],
            One,
            UnaskedIf(&["dangerous", "yolo", "bypass"]),
        )],
    ),
    (
        "droid",
        &[
            (&["--auto"], One, UnaskedIf(&["high"])),
            // Only `droid exec` has it.
            (&["--skip-permissions-unsafe"], Nothing, Quiet),
        ],
    ),
    ("gemini", APPROVAL_MODE),
    (
        "grok",
        &[
            (
                &[
                    "--always-approve",
                    "--yolo",
                    "--dangerously-skip-permissions",
                ],
                Nothing,
                Unasked,
            ),
            (
                &["--permission-mode"],
                One,
                UnaskedIf(&["bypassPermissions"]),
            ),
        ],
    ),
    ("hermes", &[(&["--yolo"], Nothing, Unasked)]),
    ("kilo", OPENCODE),
    (
        "kimi",
        &[(
            &["--auto", "--yolo", "-y", "--yes", "--auto-approve"],
            Nothing,
            Unasked,
        )],
    ),
    ("kiro-cli", &[(&["--trust-all-tools"], Nothing, Unasked)]),
    (
        "letta",
        &[
            (&["--yolo"], Nothing, Unasked),
            (
                &["--permission-mode"],
                One,
                UnaskedIf(&["unrestricted", "bypassPermissions", "fullAccess"]),
            ),
        ],
    ),
    (
        "maki",
        &[(
            &["--yolo", "--dangerously-skip-permissions"],
            Nothing,
            Unasked,
        )],
    ),
    (
        "muse",
        &[
            (&["--yolo"], Nothing, Unasked),
            (
                &["--permission-profile"],
                One,
                UnaskedIf(&[":unrestricted"]),
            ),
            (&["--disable-approval"], Nothing, Quiet),
            (&["--approval-mode"], One, QuietIf("never")),
        ],
    ),
    (
        "qodercli",
        &[
            (
                &["--yolo", "--dangerously-skip-permissions"],
                Nothing,
                Unasked,
            ),
            (
                &["--permission-mode"],
                One,
                UnaskedIf(&["bypass_permissions", "bypassPermissions", "yolo"]),
            ),
        ],
    ),
    ("qwen", APPROVAL_MODE),
];

/// Amp still takes it but does not document it. Its name says enough.
const UNCONFIRMED: &[Known] = &[(&["--dangerously-allow-all"], Nothing, Quiet)];

/// Gemini CLI and its descendant Qwen Code.
const APPROVAL_MODE: &[Known] = &[
    (&["--yolo", "-y"], Nothing, Unasked),
    (&["--approval-mode"], One, UnaskedIf(&["yolo"])),
];

fn table(family: Option<&str>) -> &'static [Known] {
    let Some(family) = family else {
        return &[];
    };
    match Harness::lookup(family) {
        Some(Harness::Claude) => CLAUDE,
        Some(Harness::Codex) => CODEX,
        Some(Harness::OpenCode) => OPENCODE,
        _ => {
            let found = OTHERS.iter().find(|(id, _)| *id == family);
            found.map_or(&[], |(_, table)| table)
        }
    }
}

/// The option that an argument names, its name there and the value in
/// `--flag=value`, `-f=value` or `-fvalue`.
fn known<'a>(
    table: &'static [Known],
    arg: &'a str,
) -> Option<(&'static Known, &'a str, Option<&'a str>)> {
    let short = arg
        .get(..2)
        .filter(|name| *name != "--" && name.starts_with('-'));
    let (name, value) = match (short, arg.split_once('=')) {
        (Some(name), _) => {
            let rest = &arg[2..];
            let value = rest.strip_prefix('=').unwrap_or(rest);
            (name, (!rest.is_empty()).then_some(value))
        }
        (None, Some((name, value))) => (name, Some(value)),
        (None, None) => (arg, None),
    };
    let option = table.iter().find(|(names, ..)| names.contains(&name))?;
    Some((option, name, value))
}

/// The options that GladTerm knows, each with its first value.
fn used<'a>(
    table: &'static [Known],
    args: &'a [String],
) -> impl Iterator<Item = (&'a str, &'static Rule, Option<&'a str>)> {
    let end = args.iter().position(|arg| arg == "--");
    let args = &args[..end.unwrap_or(args.len())];
    args.iter().enumerate().filter_map(move |(i, arg)| {
        let ((_, takes, rule), name, value) = known(table, arg)?;
        let next = || args.get(i + 1).map(String::as_str);
        let value = value.or_else(|| next().filter(|_| !matches!(takes, Nothing)));
        Some((name, rule, value))
    })
}

/// An option for which the launcher of this agent has its own value.
pub fn refused<'a>(family: Option<&str>, args: &'a [String]) -> Option<&'a str> {
    used(table(family), args).find_map(|(name, rule, _)| matches!(rule, Ours).then_some(name))
}

fn setting(value: Option<&str>) -> Option<(&str, &str)> {
    let (key, value) = value?.split_once('=')?;
    Some((key.trim(), value.trim().trim_matches(['"', '\''])))
}

/// The first option with which this agent runs commands without a question.
/// Nobody knows this about the options of an unknown program.
pub fn unasked(family: Option<&str>, args: &[String]) -> Option<String> {
    let table = table(family);
    // Muse Code has two layers, and only an option for each removes both.
    let open = "--disable-sandbox";
    let mut options = args.iter().take_while(|arg| *arg != "--");
    let both = family == Some("muse") && options.any(|arg| arg == open) && quiet(table, args);
    first_unasked(table, args).or_else(|| both.then(|| open.to_owned()))
}

/// Whether an option stops the questions but leaves another protection.
fn quiet(table: &'static [Known], args: &[String]) -> bool {
    used(table, args).any(|(_, rule, value)| match rule {
        Quiet => true,
        QuietIf(risk) => value == Some(*risk),
        Config => setting(value) == Some(CONFIG_QUIET),
        _ => false,
    })
}

fn first_unasked(table: &'static [Known], args: &[String]) -> Option<String> {
    used(table, args).find_map(|(name, rule, value)| match rule {
        Unasked => {
            let off = value.is_some_and(|value| value.eq_ignore_ascii_case("false"));
            (!off).then(|| name.to_owned())
        }
        UnaskedIf(risks) => {
            // Copilot takes several values with commas.
            let mut values = value?.split(',').map(str::trim);
            let risk = values
                .find_map(|value| risks.iter().find(|risk| value.eq_ignore_ascii_case(risk)))?;
            Some(format!("{name} {risk}"))
        }
        Config if setting(value) == Some(CONFIG_UNASKED) => {
            let (key, value) = CONFIG_UNASKED;
            Some(format!("{name} {key}={value}"))
        }
        _ => None,
    })
}

/// Whether the arguments could let an agent ask less. A conversation gets them
/// back without a question only if it started so. That is why an option counts
/// here if it does this for any agent, confirmed for this one or not.
pub fn looser(args: &[String]) -> bool {
    let others = OTHERS.iter().map(|(_, table)| *table);
    [CLAUDE, CODEX, OPENCODE, UNCONFIRMED]
        .into_iter()
        .chain(others)
        .any(|table| first_unasked(table, args).is_some() || quiet(table, args))
}

/// Whether all arguments only set up the agent. Any other one could be a prompt
/// or choose another conversation, so it must not run again by itself.
pub fn repeatable(family: Option<&str>, args: &[String]) -> bool {
    let mut args = args.iter().map(String::as_str).peekable();
    while let Some(arg) = args.next() {
        let Some(((_, takes, rule), _, value)) = known(table(family), arg) else {
            return false;
        };
        let mut word = || args.next_if(|arg| !arg.starts_with('-')).is_some();
        let complete = match (takes, value) {
            (Nothing, value) => value.is_none(),
            (_, Some(_)) => true,
            (One, None) => word(),
            (Many, None) => {
                let first = word();
                while word() {}
                first
            }
        };
        if !complete || matches!(rule, Ours) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        shlex::split(line).unwrap()
    }

    #[test]
    fn only_options_that_set_up_the_agent_run_again() {
        for (program, line) in [
            ("claude", ""),
            ("claude", "--model opus --permission-mode=plan"),
            (
                "claude",
                "--add-dir ../a ../b --allowedTools 'Bash(git *)' Edit",
            ),
            (
                "claude",
                "--dangerously-skip-permissions --mcp-config=x.json",
            ),
            ("codex", "-m gpt -s workspace-write -a on-request --search"),
            (
                "codex",
                "--model=gpt --config 'a.b=\"c\"' -c x=1 --profile work",
            ),
            ("codex", "--yolo --add-dir /tmp --no-daemon"),
            ("codex", "-mgpt -anever -sread-only -cx=1"),
            ("claude", "--append-system-prompt 'Be brief.'"),
            ("opencode", "--auto"),
        ] {
            assert!(repeatable(Some(program), &words(line)), "{program} {line}");
        }
        for (program, line) in [
            ("claude", "/review"),
            ("claude", "--model opus /review"),
            ("claude", "--add-dir=a /review"),
            ("claude", "--model"),
            ("claude", "--model --verbose"),
            ("claude", "--verbose=yes"),
            ("claude", "--continue"),
            ("claude", "--agent reviewer"),
            ("codex", "-iimage.png"),
            ("claude", "-c"),
            ("claude", "--resume x"),
            ("claude", "--fork-session"),
            ("claude", "--from-pr 7"),
            ("claude", "--session-id x"),
            ("claude", "--worktree"),
            ("claude", "--settings x"),
            ("claude", "-- --model opus"),
            ("codex", "resume --last"),
            ("codex", "--search 'fix it'"),
            ("codex", "--worktree"),
            ("codex", "-i a.png"),
            ("codex", "--remote=x"),
            ("opencode", "--auto --prompt x"),
            ("opencode", "--session x"),
            ("opencode", "--continue"),
            ("opencode", "."),
        ] {
            assert!(!repeatable(Some(program), &words(line)), "{program} {line}");
        }
    }

    #[test]
    fn options_without_questions_are_known_in_both_forms() {
        for (program, line, found) in [
            ("claude", "--permission-mode bypassPermissions", true),
            ("claude", "--permission-mode=bypassPermissions", true),
            ("claude", "--permission-mode plan", false),
            ("claude", "-- --dangerously-skip-permissions", false),
            // It never asks, but the sandbox stays.
            ("codex", "-a never", false),
            ("codex", "--ask-for-approval=never", false),
            ("codex", "-a on-request", false),
            ("codex", "-s danger-full-access", true),
            ("codex", "--sandbox=danger-full-access", true),
            ("codex", "-s read-only --yolo", true),
            ("codex", "-anever", false),
            ("codex", "-sdanger-full-access", true),
            ("codex", "-sread-only -mnever", false),
            ("codex", "-c approval_policy=never", false),
            (
                "codex",
                "--config='sandbox_mode = \"danger-full-access\"'",
                true,
            ),
            ("codex", "-csandbox_mode=\"'danger-full-access'\"", true),
            ("codex", "-c sandbox_mode=read-only", false),
            ("opencode", "--auto", true),
            ("claude", "--auto", false),
            ("opencode", "--yolo", true),
            ("agy", "--dangerously-skip-permissions", true),
            ("agy", "--yolo", false),
            ("agy", "--mode auto", false),
            ("amp", "--dangerously-allow-all", false),
            ("cline", "-y", true),
            ("cline", "--auto-approve", true),
            ("cline", "--auto-approve True", true),
            ("cline", "--auto-approve false", false),
            ("cline", "--auto-approve=false", false),
            ("copilot", "--allow-all-tools", true),
            ("copilot", "--allow-tool=shell", true),
            ("copilot", "--allow-tool=write,shell", true),
            ("copilot", "--allow-tool 'shell(git:*)'", false),
            ("cursor-agent", "-f", true),
            ("devin", "--permission-mode bypass", true),
            ("devin", "--permission-mode auto", false),
            ("devin", "--yolo", false),
            ("droid", "--auto high", true),
            ("droid", "--auto medium", false),
            ("droid", "--skip-permissions-unsafe", false),
            ("gemini", "--approval-mode=yolo", true),
            ("gemini", "--approval-mode auto_edit", false),
            ("grok", "--always-approve", true),
            ("grok", "--permission-mode auto", false),
            ("hermes", "--yolo", true),
            ("kilo", "--auto", true),
            ("kimi", "--yes", true),
            ("kiro-cli", "--trust-all-tools", true),
            ("letta", "--permission-mode fullAccess", true),
            ("maki", "--yolo", true),
            ("muse", "--permission-profile :unrestricted", true),
            ("muse", "--disable-approval", false),
            ("muse", "--disable-sandbox", false),
            ("muse", "--approval-mode never --disable-sandbox", true),
            ("pi", "--approve", false),
            ("qodercli", "--permission-mode BYPASS_PERMISSIONS", true),
            ("qwen", "--yolo", true),
            ("qwen", "--yolo=false", false),
        ] {
            let warned = unasked(Some(program), &words(line)).is_some();
            assert_eq!(warned, found, "{program} {line}");
        }
        assert!(unasked(None, &words("--yolo")).is_none());
        for (line, found) in [
            ("--yolo", true),
            ("-a never", true),
            ("-a on-request", false),
            ("--disable-approval", true),
            ("--dangerously-allow-all", true),
            ("--model opus", false),
        ] {
            assert_eq!(looser(&words(line)), found, "{line}");
        }
    }
}
