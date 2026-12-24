//! Whether and how the OpenCode TUI can start with the small plugin that
//! reports the conversation on screen. The plugin joins the user's own list in
//! an environment variable of this one process. No file is ever written.
//!
//! The variable replaces the whole list of `cli.json`. So this refuses as soon
//! as it cannot tell for certain what the user has, and OpenCode then starts
//! exactly as without GladTerm.
use serde_json::{Map, Value, json};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

pub const VARIABLE: &str = "OPENCODE_CLI_CONFIG_CONTENT";

/// Options of the TUI that keep it on the background service. Everything else,
/// such as a subcommand or an option of a later version, is not for us.
pub fn observable(args: &[impl AsRef<str>]) -> bool {
    let mut args = args.iter().map(AsRef::as_ref);
    let mut directory = false;
    while let Some(arg) = args.next() {
        match arg {
            "--auto" | "--continue" | "-c" => {}
            "--session" | "-s" | "--prompt" | "-p" => {
                if args.next().is_none_or(|value| value.starts_with('-')) {
                    return false;
                }
            }
            _ if arg.starts_with("--session=") || arg.starts_with("--prompt=") => {}
            // A word can be a subcommand, also of a version that we don't know.
            _ if !directory
                && !arg.starts_with('-')
                && (arg.contains(['/', '\\']) || matches!(arg, "." | "..")) =>
            {
                directory = true;
            }
            _ => return false,
        }
    }
    true
}

/// Where OpenCode keeps its files. It follows the XDG rules on every system.
pub struct Folders {
    pub config: PathBuf,
    pub state: PathBuf,
}

impl Folders {
    pub fn detect() -> Option<Self> {
        let set = |name| {
            env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let home = set(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        let base = |name, default: &str| set(name).unwrap_or_else(|| home.join(default));
        Some(Self {
            config: set("OPENCODE_CONFIG_DIR")
                .unwrap_or_else(|| base("XDG_CONFIG_HOME", ".config").join("opencode")),
            state: base("XDG_STATE_HOME", ".local/state").join("opencode"),
        })
        .filter(|found: &Self| found.config.is_absolute() && found.state.is_absolute())
    }

    /// The value of the variable with our plugin at the end, or `None` if the
    /// user's plugins are not known for certain.
    pub fn merged(&self, own: Option<&str>, plugin: &Path, options: Value) -> Option<String> {
        let mut content = match own {
            None => Map::new(),
            Some(text) => object(text)?,
        };
        let mut plugins = match content.remove("plugins") {
            // Nobody documents what a relative path means here.
            Some(list) => entries(list, None)?,
            None => self.plugins()?,
        };
        plugins.push(json!({"package": plugin.to_str()?, "options": options}));
        content.insert("plugins".into(), plugins.into());
        serde_json::to_string(&content).ok()
    }

    /// The plugins of `cli.json`, with paths that do not depend on its folder.
    fn plugins(&self) -> Option<Vec<Value>> {
        match fs::read_to_string(self.config.join("cli.json")) {
            Ok(text) => match object(&text)?.remove("plugins") {
                Some(list) => entries(list, Some(&self.config)),
                None => Some(Vec::new()),
            },
            // OpenCode then takes over the files of version 1 when it starts.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let old = [self.config.join("tui.json"), self.state.join("kv.json")];
                let none = |path: &PathBuf| path.try_exists().is_ok_and(|found| !found);
                old.iter().all(none).then(Vec::new)
            }
            Err(_) => None,
        }
    }

    pub fn ready(&self) -> bool {
        let own = own();
        own.as_ref().is_ok_and(|own| {
            self.merged(own.as_deref(), Path::new("/"), Value::Null)
                .is_some()
        })
    }
}

/// What the user put into the variable.
pub fn own() -> Result<Option<String>, ()> {
    match env::var(VARIABLE) {
        // OpenCode treats an empty value as none.
        Ok(text) => Ok(Some(text).filter(|text| !text.is_empty())),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(_) => Err(()),
    }
}

fn entries(list: Value, folder: Option<&Path>) -> Option<Vec<Value>> {
    let Value::Array(mut list) = list else {
        return None;
    };
    for entry in &mut list {
        let name = match entry {
            Value::String(name) => name,
            Value::Object(fields) => match fields.get_mut("package")? {
                Value::String(name) => name,
                _ => return None,
            },
            _ => return None,
        };
        // Neither the home folder nor a substitution is described for these.
        if name.starts_with('~') || name.contains("{env:") || name.contains("{file:") {
            return None;
        }
        if name.starts_with('.') {
            let path = Path::new(name.as_str());
            let path = path.strip_prefix(".").unwrap_or(path);
            *name = folder?.join(path).into_os_string().into_string().ok()?;
        }
    }
    Some(list)
}

fn object(text: &str) -> Option<Map<String, Value>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match serde_json::from_str(&plain(text)?).ok()? {
        Value::Object(fields) => Some(fields),
        _ => None,
    }
}

/// Take comments and trailing commas out of JSONC.
fn plain(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    // Where a comma stands that nothing but space or comments followed so far.
    let mut comma = None;
    let mut last = ' ';
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                comma = None;
                last = c;
                out.push(c);
                loop {
                    let c = chars.next()?;
                    out.push(c);
                    match c {
                        '\\' => out.push(chars.next()?),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' => match chars.next()? {
                '/' => while chars.next_if(|c| *c != '\n').is_some() {},
                '*' => {
                    let mut star = false;
                    loop {
                        let c = chars.next()?;
                        if star && c == '/' {
                            break;
                        }
                        star = c == '*';
                    }
                    out.push(' ');
                }
                _ => return None,
            },
            _ => {
                if matches!(c, ']' | '}')
                    && let Some(at) = comma.take()
                {
                    out.replace_range(at..=at, " ");
                }
                if c == ',' {
                    // Only after a value. Everything else is an error.
                    comma = (!matches!(last, ' ' | ',' | '[' | '{')).then_some(out.len());
                } else if !c.is_whitespace() {
                    comma = None;
                }
                if !c.is_whitespace() {
                    last = c;
                }
                out.push(c);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(root: &Path) -> Folders {
        let found = Folders {
            config: root.join("config"),
            state: root.join("state"),
        };
        fs::create_dir_all(&found.config).unwrap();
        fs::create_dir_all(&found.state).unwrap();
        found
    }

    fn list(text: Option<String>) -> Vec<Value> {
        let value: Value = serde_json::from_str(&text.unwrap()).unwrap();
        value["plugins"].as_array().unwrap().clone()
    }

    #[test]
    fn the_plugin_joins_the_list_of_the_user() {
        let root = tempfile::tempdir().unwrap();
        let folders = folders(root.path());
        let merged = |own| folders.merged(own, Path::new("/ours"), json!({"report": "r"}));
        let ours = json!({"package": "/ours", "options": {"report": "r"}});
        assert_eq!(list(merged(None)), std::slice::from_ref(&ours));

        let text = r#"{ // mine
            "tabs": {"mode": "off"}, /* "plugins": [] */
            "plugins": ["-opencode.notifications", "./a//b", "acme@1.2.0",
                {"package": "../c", "options": {"x": "// no, comment ,]"}},],
        }"#;
        fs::write(folders.config.join("cli.json"), text).unwrap();
        let path = |name: &str| folders.config.join(name).to_str().unwrap().to_owned();
        let mine = [
            json!("-opencode.notifications"),
            json!(path("a//b")),
            json!("acme@1.2.0"),
            json!({"package": path("../c"), "options": {"x": "// no, comment ,]"}}),
            ours.clone(),
        ];
        assert_eq!(list(merged(None)), mine);
        assert_eq!(
            fs::read_to_string(folders.config.join("cli.json")).unwrap(),
            text
        );

        // The variable replaces the list of the file, and keeps the rest.
        let own = merged(Some(r#"{"theme": "x", "plugins": ["other",]}"#));
        assert!(own.as_ref().unwrap().contains(r#""theme":"x""#));
        assert_eq!(list(own), [json!("other"), ours]);
        assert_eq!(list(merged(Some(r#"{"theme": "x"}"#))), mine);
    }

    #[test]
    fn an_unclear_configuration_leaves_opencode_alone() {
        let root = tempfile::tempdir().unwrap();
        let folders = folders(root.path());
        let merged = |own| folders.merged(own, Path::new("/ours"), Value::Null);
        for own in [
            "{",
            "[]",
            "{} {}",
            r#"{"plugins": ["./x"]}"#,
            r#"{"plugins": 1}"#,
        ] {
            assert_eq!(merged(Some(own)), None, "{own}");
        }
        for text in [
            "",
            "{,}",
            r#"{"plugins": [1]}"#,
            r#"{"plugins": ["~/x"]}"#,
            "{/",
        ] {
            fs::write(folders.config.join("cli.json"), text).unwrap();
            assert_eq!(merged(None), None, "{text}");
        }
        fs::remove_file(folders.config.join("cli.json")).unwrap();
        assert!(merged(None).is_some());
        // Its version 1 settings can name plugins too.
        fs::write(folders.state.join("kv.json"), "{}").unwrap();
        assert_eq!(merged(None), None);
    }

    #[test]
    fn only_the_tui_on_the_background_service_is_observed() {
        for args in [
            &[][..],
            &["--session", "ses_1"],
            &["-c", "."],
            &["--auto", "../other", "--prompt=hi"],
        ] {
            assert!(observable(args), "{args:?}");
        }
        for args in [
            &["run", "hi"][..],
            &["mini"],
            &["acp"],
            &["project"],
            &["--standalone"],
            &["--server", "http://127.0.0.1:1"],
            &["--session"],
            &["--help"],
            &["--new-option"],
            &["./a", "./b"],
        ] {
            assert!(!observable(args), "{args:?}");
        }
    }
}
