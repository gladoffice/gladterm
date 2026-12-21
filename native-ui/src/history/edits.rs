//! Match tool metadata only. Never resolve a recorded path on disk or treat
//! shell command text as evidence that a specific file was edited.
use super::{Agent, Path, Value};

pub(super) fn references(agent: Agent, row: &Value, cwd: Option<&Path>, file: &Path) -> bool {
    match agent {
        Agent::Claude => {
            if row["type"] != "assistant" || row["isSidechain"] == true || row["isMeta"] == true {
                return false;
            }
            let cwd = row["cwd"].as_str().map(Path::new);
            row["message"]["content"].as_array().is_some_and(|blocks| {
                blocks.iter().any(|block| {
                    block["type"] == "tool_use"
                        && edit_path(block["name"].as_str(), &block["input"])
                            .is_some_and(|p| matches_path(cwd, p, file))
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
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let input = args.as_ref().unwrap_or(&item["input"]);
            let name = item["name"].as_str();
            if name == Some("apply_patch") {
                return input
                    .as_str()
                    .or_else(|| input["patch"].as_str())
                    .or_else(|| input["input"].as_str())
                    .is_some_and(|patch| {
                        patch.lines().any(|line| {
                            [
                                "*** Update File: ",
                                "*** Add File: ",
                                "*** Delete File: ",
                                "*** Move to: ",
                            ]
                            .iter()
                            .filter_map(|prefix| line.strip_prefix(*prefix))
                            .any(|p| matches_path(cwd, p, file))
                        })
                    });
            }
            edit_path(name, input).is_some_and(|p| matches_path(cwd, p, file))
        }
    }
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

fn matches_path(cwd: Option<&Path>, path: &str, file: &Path) -> bool {
    let path = Path::new(path);
    if path.is_absolute() {
        path == file
    } else {
        cwd.is_some_and(|cwd| cwd.join(path) == file)
    }
}
