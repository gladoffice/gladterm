//! Local MCP over stdio. The command line fixes the tools and the target.
//! Neither the full request enum nor arbitrary desktop responses cross this boundary.
use gladterm_control::{Action, Client, Request, WindowInfo, commands::Failure};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const USAGE: &str = "Usage: gladterm mcp [--window ID] [--layout]\nRead-only metadata by default. --layout requires an explicit --window ID.";
const LIMIT: usize = 1024 * 1024;
const VERSION: &str = "2026-07-28";
const HANDSHAKE: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

// New desktop actions must never become MCP tools implicitly.
const LAYOUT: &[Action] = &[
    Action::Next,
    Action::Previous,
    Action::Last,
    Action::MoveLeft,
    Action::MoveRight,
    Action::Cycle,
    Action::Left,
    Action::Right,
    Action::Up,
    Action::Down,
    Action::Zoom,
    Action::Balance,
    Action::Rotate,
    Action::Promote,
    Action::Wider,
    Action::Narrower,
    Action::Taller,
    Action::Shorter,
];

enum Scope {
    Read(Option<Client>),
    Layout(Client),
}

impl Scope {
    fn parse(args: &[String]) -> Result<Self, Box<dyn std::error::Error>> {
        let mut args = args.iter();
        let mut window = None;
        let mut layout = false;
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--window" if window.is_none() => {
                    let id = args
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .filter(|p| *p > 0);
                    window = Some(id.ok_or_else(|| Failure::usage(USAGE))?);
                }
                "--layout" if !layout => layout = true,
                _ => return Err(Failure::usage(USAGE).into()),
            }
        }
        // Keep the original socket identity even if the OS later reuses a PID.
        let client = window
            .map(|id| Client::connect(Some(id)))
            .transpose()
            .map_err(Failure::from)?;
        if layout {
            Ok(Self::Layout(client.ok_or_else(|| Failure::usage(USAGE))?))
        } else {
            Ok(Self::Read(client))
        }
    }

    fn tools(&self) -> Value {
        let mut tools = vec![json!({
            "name":"gladterm_list_windows",
            "description":"List local window IDs and panes with tab number, active and watching flags, rows and columns. No titles or terminal text.",
            "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"openWorldHint":false}
        })];
        if let Scope::Layout(_) = self {
            let number = json!({"type":"integer","minimum":1});
            for (name, description, key, schema) in [
                (
                    "gladterm_activate_pane",
                    "Focus an existing pane by its window-local identifier.",
                    "pane",
                    number.clone(),
                ),
                (
                    "gladterm_activate_tab",
                    "Select an existing tab by its current one-based position.",
                    "tab",
                    number,
                ),
                (
                    "gladterm_layout",
                    "Navigate or rearrange the selected window's existing tabs and panes.",
                    "action",
                    json!({"type":"string","enum":LAYOUT}),
                ),
            ] {
                tools.push(json!({
                    "name": name,
                    "description": description,
                    "inputSchema": {
                        "type": "object",
                        "properties": {(key): schema},
                        "required": [key],
                        "additionalProperties": false
                    },
                    "annotations": {"readOnlyHint":false,"destructiveHint":false,"openWorldHint":false}
                }));
            }
        }
        json!({"tools":tools})
    }

    fn windows(&self) -> io::Result<Value> {
        let windows = match self {
            Self::Read(None) => Client::windows()?,
            Self::Read(Some(client)) | Self::Layout(client) => {
                vec![client.list()?]
            }
        };
        Ok(json!({"windows":windows.iter().map(public_window).collect::<Vec<_>>()}))
    }

    fn call(&self, params: &Value) -> Result<Value, Value> {
        let name = params["name"]
            .as_str()
            .ok_or_else(|| error(-32602, "Missing tool name"))?;
        let empty = json!({});
        let args = params.get("arguments").unwrap_or(&empty);
        if name == "gladterm_list_windows" {
            if args != &empty {
                return Ok(failure("Call gladterm_list_windows with no arguments."));
            }
            return Ok(match self.windows() {
                Ok(data) => json!({
                    "isError": false,
                    "content": [{"type":"text","text":data.to_string()}],
                    "structuredContent": data
                }),
                Err(_) => failure(
                    "Cannot list windows. Check that the selected GladTerm window is still running.",
                ),
            });
        }
        let unknown = || error(-32602, "Unknown tool. Use tools/list for available tools.");
        let Self::Layout(client) = self else {
            return Err(unknown());
        };
        let request = match name {
            "gladterm_activate_pane" => args["pane"]
                .as_u64()
                .filter(|&p| p > 0)
                .map(|pane| Request::ActivatePane { pane }),
            "gladterm_activate_tab" => args["tab"]
                .as_u64()
                .filter(|&t| t > 0)
                .and_then(|n| usize::try_from(n).ok())
                .map(|tab| Request::ActivateTab { tab }),
            "gladterm_layout" => LAYOUT
                .iter()
                .copied()
                .find(|action| args["action"] == action.id())
                .map(|action| Request::Perform { action }),
            _ => return Err(unknown()),
        };
        let Some(request) = request.filter(|_| args.as_object().is_some_and(|o| o.len() == 1))
        else {
            return Ok(failure(
                "Invalid arguments. Supply exactly the property and value specified by tools/list.",
            ));
        };
        Ok(match client.call(request) {
            Ok(_) => {
                json!({"isError":false,"content":[{"type":"text","text":"Layout request accepted."}]})
            }
            Err(_) => failure(
                "Layout request failed. Check the selected window and list its current panes before deciding what to do.",
            ),
        })
    }
}

// Explicit projection keeps future fields, user-defined titles, and service identities private.
fn public_window(info: &WindowInfo) -> Value {
    let panes: Vec<_> = info
        .panes
        .iter()
        .map(|p| {
            json!({
                "pane": p.pane, "tab": p.tab,
                "active": p.active, "watching": p.watching,
                "rows": p.rows, "cols": p.cols
            })
        })
        .collect();
    json!({"window":info.window,"panes":panes})
}

fn failure(text: &str) -> Value {
    json!({"isError":true,"content":[{"type":"text","text":text}]})
}

fn error(code: i32, message: &str) -> Value {
    json!({"code":code,"message":message})
}

struct Server {
    scope: Scope,
    handshake: bool,
}

impl Server {
    fn dispatch(&mut self, method: &str, params: &Value) -> Result<Value, Value> {
        const KEY: &str = "io.modelcontextprotocol/protocolVersion";
        let info = json!({"name":"gladterm","version":env!("CARGO_PKG_VERSION")});
        if method == "initialize" {
            let requested = params["protocolVersion"]
                .as_str()
                .ok_or_else(|| error(-32602, "Missing protocolVersion"))?;
            let version = if HANDSHAKE.contains(&requested) {
                requested
            } else {
                HANDSHAKE[0]
            };
            self.handshake = true;
            return Ok(
                json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":info}),
            );
        }

        // Modern clients negotiate on every request. Handshake clients can send
        // their ordinary requests without protocol metadata after initialize.
        let meta = &params["_meta"];
        let modern = meta.get(KEY).is_some();
        if modern {
            let version = meta[KEY]
                .as_str()
                .ok_or_else(|| error(-32602, "Expected a protocol version string"))?;
            if version != VERSION {
                return Err(json!({
                    "code": -32022,
                    "message": "Unsupported protocol version",
                    "data": {"requested":version,"supported":[VERSION]}
                }));
            }
            if !meta["io.modelcontextprotocol/clientCapabilities"].is_object() {
                return Err(error(-32602, "Missing clientCapabilities in _meta"));
            }
        } else if method != "ping" && (!self.handshake || method == "server/discover") {
            return Err(error(
                -32602,
                "Send protocol metadata or initialize the server first",
            ));
        }

        let mut result = match method {
            "server/discover" => json!({"supportedVersions":[VERSION],"capabilities":{"tools":{}}}),
            "ping" => json!({}),
            "tools/list" => self.scope.tools(),
            "tools/call" => self.scope.call(params)?,
            _ => return Err(error(-32601, "Method not found")),
        };
        if modern {
            result["resultType"] = json!("complete");
            result["_meta"] = json!({"io.modelcontextprotocol/serverInfo":info});
        }
        Ok(result)
    }

    fn reply(&mut self, message: Value) -> Option<Value> {
        let Some(method) = message["method"]
            .as_str()
            .filter(|_| message["jsonrpc"] == "2.0")
        else {
            return Some(
                json!({"jsonrpc":"2.0","id":null,"error":error(-32600,"Invalid request")}),
            );
        };
        // A notification never executes a tool, even if its method is tools/call.
        let id = message.get("id")?;
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return Some(
                json!({"jsonrpc":"2.0","id":null,"error":error(-32600,"Invalid request ID")}),
            );
        }
        let result = if message.get("params").is_some_and(|p| !p.is_object()) {
            Err(error(-32602, "Expected an object for params"))
        } else {
            self.dispatch(method, &message["params"])
        };
        Some(match result {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err(error) => json!({"jsonrpc":"2.0","id":id,"error":error}),
        })
    }

    fn serve(&mut self, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        loop {
            let mut line = Vec::new();
            if (&mut input)
                .take((LIMIT + 1) as u64)
                .read_until(b'\n', &mut line)?
                == 0
            {
                return Ok(());
            }
            let reply = if !line.ends_with(b"\n") || line.len() > LIMIT {
                if !line.ends_with(b"\n") {
                    input.skip_until(b'\n')?;
                }
                json!({"jsonrpc":"2.0","id":null,"error":error(-32700,"Expected one newline-terminated message up to 1 MiB")})
            } else if let Ok(message) = serde_json::from_slice(&line) {
                let Some(reply) = self.reply(message) else {
                    continue;
                };
                reply
            } else {
                json!({"jsonrpc":"2.0","id":null,"error":error(-32700,"Parse error")})
            };
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if matches!(args, [flag] if flag=="--help" || flag=="-h") {
        crate::commands::say(&format!("{USAGE}\n"))?;
        return Ok(());
    }
    let mut server = Server {
        scope: Scope::parse(args)?,
        handshake: false,
    };
    Ok(server.serve(io::stdin().lock(), io::stdout().lock())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(scope: Scope, input: &str) -> Vec<Value> {
        let mut out = Vec::new();
        Server {
            scope,
            handshake: false,
        }
        .serve(input.as_bytes(), &mut out)
        .unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn read_only_handshake_exposes_no_layout_tools() {
        let replies = exchange(
            Scope::parse(&[]).unwrap(),
            r#"{"jsonrpc":"2.0","id":"i","method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_activate_tab","arguments":{"tab":1}}}
"#,
        );
        assert_eq!(replies.len(), 3);
        assert_eq!(replies[0]["id"], "i");
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-11-25");
        let tools = replies[1]["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "gladterm_list_windows");
        assert_eq!(replies[2]["error"]["code"], -32602);
    }

    #[test]
    fn layout_requires_explicit_positive_window_id() {
        assert!(Scope::parse(&["--layout".into()]).is_err());
        assert!(Scope::parse(&["--layout".into(), "--window".into(), "0".into()]).is_err());
    }

    #[test]
    fn discovery_negotiates_protocol_on_every_request() {
        let replies = exchange(
            Scope::Read(None),
            r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"unknown","io.modelcontextprotocol/clientCapabilities":{}}}}
{"jsonrpc":"2.0","id":3,"method":"tools/list"}
"#,
        );
        assert_eq!(replies[0]["result"]["resultType"], "complete");
        assert_eq!(replies[0]["result"]["supportedVersions"][0], VERSION);
        assert_eq!(replies[1]["error"]["code"], -32022);
        assert_eq!(replies[2]["error"]["code"], -32602);
    }

    #[test]
    fn oversized_line_is_discarded_before_next_request() {
        let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
        let input = format!("{}{ping}\ninvalid\n{ping}\n", " ".repeat(LIMIT + 1));
        let replies = exchange(Scope::Read(None), &input);
        assert_eq!(replies.len(), 3);
        assert_eq!(replies[0]["error"]["code"], -32700);
        assert_eq!(replies[1]["error"]["code"], -32700);
        assert_eq!(replies[2], json!({"jsonrpc":"2.0","id":2,"result":{}}));
    }
}
