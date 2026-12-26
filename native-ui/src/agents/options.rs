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
    /// The same, but the agent then runs commands without a question.
    Unasked,
    /// The same with this value.
    UnaskedIf(&'static str),
    /// The same with a value from `CONFIG`.
    Config,
    /// The launcher passes its own value for Chat.
    Ours,
}
use Rule::{Again, Config, Ours, Unasked, UnaskedIf};

/// Settings of Codex that skip questions.
const CONFIG: [(&str, &str); 2] = [
    ("approval_policy", "never"),
    ("sandbox_mode", "danger-full-access"),
];

/// Its names, its values and what GladTerm does with it.
type Known = (&'static [&'static str], Takes, Rule);

const CLAUDE: &[Known] = &[
    (&["--settings"], One, Ours),
    (&["--dangerously-skip-permissions"], Nothing, Unasked),
    (&["--allow-dangerously-skip-permissions"], Nothing, Again),
    (&["--permission-mode"], One, UnaskedIf("bypassPermissions")),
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
    (&["--ask-for-approval", "-a"], One, UnaskedIf("never")),
    (&["--sandbox", "-s"], One, UnaskedIf("danger-full-access")),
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

const OPENCODE: &[Known] = &[(&["--auto"], Nothing, Unasked)];

/// Other agents have no launcher. These are only for the warning.
const OTHERS: &[Known] = &[
    (&["--dangerously-skip-permissions"], Nothing, Unasked),
    (
        &["--dangerously-bypass-approvals-and-sandbox"],
        Nothing,
        Unasked,
    ),
    (&["--yolo"], Nothing, Unasked),
    // Grok.
    (&["--always-approve"], Nothing, Unasked),
    (&["--permission-mode"], One, UnaskedIf("bypassPermissions")),
    // Copilot and Amp.
    (&["--allow-all", "--allow-all-tools"], Nothing, Unasked),
    (&["--dangerously-allow-all"], Nothing, Unasked),
];

fn table(family: Option<&str>) -> &'static [Known] {
    match family.and_then(Harness::lookup) {
        Some(Harness::Claude) => CLAUDE,
        Some(Harness::Codex) => CODEX,
        Some(Harness::OpenCode) => OPENCODE,
        _ => OTHERS,
    }
}

/// The option that an argument names, its name there and the value in
/// `--flag=value`, `-f=value` or `-fvalue`.
fn known<'a>(
    family: Option<&str>,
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
    let mut table = table(family).iter();
    let option = table.find(|(names, ..)| names.contains(&name))?;
    Some((option, name, value))
}

/// The options that GladTerm knows, each with its first value.
fn used<'a>(
    family: Option<&str>,
    args: &'a [String],
) -> impl Iterator<Item = (&'a str, &'static Rule, Option<&'a str>)> {
    let end = args.iter().position(|arg| arg == "--");
    let args = &args[..end.unwrap_or(args.len())];
    args.iter().enumerate().filter_map(move |(i, arg)| {
        let ((_, takes, rule), name, value) = known(family, arg)?;
        let next = || args.get(i + 1).map(String::as_str);
        let value = value.or_else(|| next().filter(|_| !matches!(takes, Nothing)));
        Some((name, rule, value))
    })
}

/// An option for which the launcher of this agent has its own value.
pub fn refused<'a>(family: Option<&str>, args: &'a [String]) -> Option<&'a str> {
    used(family, args).find_map(|(name, rule, _)| matches!(rule, Ours).then_some(name))
}

/// The first option with which the agent runs commands without a question.
pub fn unasked(family: Option<&str>, args: &[String]) -> Option<String> {
    used(family, args).find_map(|(name, rule, value)| match rule {
        Unasked => Some(name.to_owned()),
        UnaskedIf(risk) if value == Some(*risk) => Some(format!("{name} {risk}")),
        Config => {
            let (key, value) = value?.split_once('=')?;
            let value = value.trim().trim_matches(['"', '\'']);
            let setting = (key.trim(), value);
            let unasked = CONFIG.contains(&setting);
            unasked.then(|| format!("{name} {}={value}", setting.0))
        }
        _ => None,
    })
}

/// Whether all arguments only set up the agent. Any other one could be a prompt
/// or choose another conversation, so it must not run again by itself.
pub fn repeatable(family: Option<&str>, args: &[String]) -> bool {
    let mut args = args.iter().map(String::as_str).peekable();
    while let Some(arg) = args.next() {
        let Some(((_, takes, rule), _, value)) = known(family, arg) else {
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
            ("codex", "-a never", true),
            ("codex", "--ask-for-approval=never", true),
            ("codex", "-a on-request", false),
            ("codex", "-s danger-full-access", true),
            ("codex", "--sandbox=danger-full-access", true),
            ("codex", "-s read-only --yolo", true),
            ("codex", "-anever", true),
            ("codex", "-sdanger-full-access", true),
            ("codex", "-sread-only -mnever", false),
            ("codex", "-c approval_policy=never", true),
            ("codex", "--config='approval_policy = \"never\"'", true),
            ("codex", "-csandbox_mode=\"'danger-full-access'\"", true),
            ("codex", "-c sandbox_mode=read-only", false),
            ("opencode", "--auto", true),
            ("claude", "--auto", false),
            ("qwen", "--yolo", true),
            ("agy", "--dangerously-skip-permissions", true),
            ("grok", "--always-approve", true),
            ("grok", "--permission-mode plan", false),
            ("copilot", "--allow-all-tools", true),
        ] {
            let warned = unasked(Some(program), &words(line)).is_some();
            assert_eq!(warned, found, "{program} {line}");
        }
        assert!(unasked(None, &words("--dangerously-skip-permissions")).is_some());
    }
}
