//! Match tool metadata only. Never resolve a recorded path on disk or treat
//! shell command text as evidence that a specific file was edited.
use super::{Agent, Path, PathBuf, Value, antigravity, opencode};

/// Whether the record asks to edit the file with one of these paths.
pub(super) fn references(agent: Agent, row: &Value, cwd: Option<&Path>, files: &[PathBuf]) -> bool {
    let cwd = match agent {
        Agent::Claude => row["cwd"].as_str().map(Path::new),
        _ => cwd,
    };
    any(agent, row, |path| matches_path(cwd, path, files))
}

/// Whether a path that the record asks to edit is wanted.
pub(super) fn any(agent: Agent, row: &Value, mut wanted: impl FnMut(&str) -> bool) -> bool {
    match agent {
        Agent::Claude => {
            if row["type"] != "assistant" || row["isSidechain"] == true || row["isMeta"] == true {
                return false;
            }
            row["message"]["content"].as_array().is_some_and(|blocks| {
                blocks.iter().any(|block| {
                    block["type"] == "tool_use"
                        && edit_path(block["name"].as_str(), &block["input"])
                            .is_some_and(&mut wanted)
                })
            })
        }
        Agent::Codex => {
            let item = &row["payload"];
            if row["type"] != "response_item"
                || !matches!(
                    item["type"].as_str(),
                    Some("custom_tool_call" | "function_call")
                )
            {
                return false;
            }
            let args = item["arguments"]
                .as_str()
                .and_then(|s| gladterm_control::json::parse::<Value>(s.as_bytes()).ok());
            let input = args.as_ref().unwrap_or(&item["input"]);
            let name = item["name"].as_str();
            if name == Some("apply_patch") {
                return input
                    .as_str()
                    .or_else(|| input["patch"].as_str())
                    .or_else(|| input["input"].as_str())
                    .is_some_and(|patch| patched(patch, &mut wanted));
            }
            edit_path(name, input).is_some_and(wanted)
        }
        Agent::OpenCode => opencode::calls(row).any(|(name, input)| match name {
            "edit" | "write" => input["path"]
                .as_str()
                .or_else(|| input["filePath"].as_str())
                .is_some_and(&mut wanted),
            "apply_patch" => input["patchText"]
                .as_str()
                .is_some_and(|patch| patched(patch, &mut wanted)),
            _ => false,
        }),
        Agent::Antigravity => antigravity::calls(row).any(|(name, input)| {
            matches!(name, "write_file" | "edit_file")
                && input["Path"].as_str().is_some_and(&mut wanted)
        }),
    }
}

fn patched(patch: &str, mut wanted: impl FnMut(&str) -> bool) -> bool {
    patch.lines().any(|line| {
        [
            "*** Update File: ",
            "*** Add File: ",
            "*** Delete File: ",
            "*** Move to: ",
        ]
        .iter()
        .filter_map(|prefix| line.strip_prefix(*prefix))
        .any(&mut wanted)
    })
}

fn edit_path<'a>(name: Option<&str>, input: &'a Value) -> Option<&'a str> {
    match name? {
        "Edit" | "MultiEdit" | "Write" | "edit_file" | "write_file" => input["file_path"]
            .as_str()
            .or_else(|| input["path"].as_str()),
        "NotebookEdit" => input["notebook_path"].as_str(),
        _ => None,
    }
}

fn matches_path(cwd: Option<&Path>, path: &str, files: &[PathBuf]) -> bool {
    let path = Path::new(path);
    if path.is_absolute() {
        files.iter().any(|file| path == file)
    } else {
        cwd.is_some_and(|cwd| files.contains(&cwd.join(path)))
    }
}
