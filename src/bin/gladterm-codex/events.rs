//! Only a fresh, private app-server is eligible. No history search, and no
//! guessing the current session from project paths, dates or rendered text.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
    time::Duration,
};
use tokio::{net::UnixStream, time::sleep};
use tokio_tungstenite::{WebSocketStream, client_async, tungstenite::Message};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Socket = WebSocketStream<UnixStream>;
const FAILED: &[u8] = b"{\"event\":\"observer/error\"}\n";

pub struct Log {
    file: File,
    remaining: usize,
}

impl Log {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            file: File::options().append(true).open(path)?,
            remaining: 1024 * 1024 - FAILED.len(),
        })
    }

    pub fn listening(&mut self) -> Result<()> {
        self.send(&json!({"event":"observer/listening"}))
    }

    fn send(&mut self, record: &Value) -> Result<()> {
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        self.remaining = self
            .remaining
            .checked_sub(line.len())
            .ok_or("Event log full")?;
        self.file.write_all(&line)?;
        Ok(())
    }
}

async fn send(ws: &mut Socket, packet: Value) -> Result<()> {
    ws.send(Message::Text(packet.to_string().into())).await?;
    Ok(())
}

async fn read(ws: &mut Socket) -> Result<Value> {
    while let Some(frame) = ws.next().await {
        match frame? {
            Message::Text(s) => return Ok(serde_json::from_str(&s)?),
            Message::Ping(_) => ws.flush().await?,
            Message::Pong(_) => {}
            _ => break,
        }
    }
    Err("Lost the Codex observer connection".into())
}

pub async fn connect(path: &Path) -> Result<Socket> {
    let stream = loop {
        match UnixStream::connect(path).await {
            Ok(stream) => break stream,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                sleep(Duration::from_millis(25)).await
            }
            Err(e) => return Err(e.into()),
        }
    };
    let (mut ws, _) = client_async("ws://localhost/", stream).await?;
    send(&mut ws, json!({"method":"initialize","id":1,"params":{
        "clientInfo":{"name":"gladterm-observer","title":"GladTerm observer","version":env!("CARGO_PKG_VERSION")}
    }})).await?;
    loop {
        let reply = read(&mut ws).await?;
        if reply["id"] == 1 && reply.get("method").is_none() {
            if !reply["result"].is_object() {
                return Err("Codex refused initialization. Check the installed version.".into());
            }
            break;
        }
    }
    send(&mut ws, json!({"method":"initialized"})).await?;
    Ok(ws)
}

fn project(thread: &str, message: &Value) -> Option<Value> {
    let p = &message["params"];
    if p["threadId"] != thread {
        return None;
    }
    let method = message["method"].as_str()?;
    // Deliberately omit user prompts, tool parameters, paths, command
    // output, approval contents and all unrecognized fields.
    let mut event = match method {
        "item/started" | "item/completed" => {
            let item = &p["item"];
            let mut fields = json!({"turnId":p["turnId"],"itemId":item["id"],"item":item["type"]});
            if method == "item/completed" && item["type"] == "agentMessage" {
                fields["text"] = item["text"].clone();
            }
            fields
        }
        "item/agentMessage/delta" => {
            json!({"turnId":p["turnId"],"itemId":p["itemId"],"item":"agentMessage","text":p["delta"]})
        }
        "turn/started" | "turn/completed" => {
            json!({"turnId":p["turn"]["id"],"status":p["turn"]["status"]})
        }
        "thread/status/changed" => json!({"status":p["status"]["type"]}),
        "item/permissions/requestApproval"
        | "item/fileChange/requestApproval"
        | "item/commandExecution/requestApproval"
        | "serverRequest/resolved" => {
            json!({"requestId":p.get("requestId").unwrap_or(&message["id"])})
        }
        "error" => json!({}),
        _ => return None,
    };
    event["event"] = method.into();
    event["threadId"] = thread.into();
    Some(event)
}

fn conversation(id: &str, info: &Value) -> Result<bool> {
    if info["id"] != id || !info["ephemeral"].is_boolean() {
        return Err("Cannot verify Codex thread metadata".into());
    }
    Ok(info["ephemeral"] == false && info["parentThreadId"].is_null())
}

async fn follow(mut ws: Socket, log: &mut Log) -> Result<()> {
    // The TUI creates the thread. A fresh thread may not have a persisted
    // rollout yet, so only join when its first turn becomes active.
    let mut thread: Option<String> = None;
    loop {
        let msg = read(&mut ws).await?;
        let p = &msg["params"];
        if msg["method"] == "thread/status/changed" && p["status"]["type"] == "active" {
            let id = p["threadId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Missing thread ID")?;
            if thread.as_deref() != Some(id) {
                send(&mut ws, json!({"method":"thread/read","id":format!("inspect-{id}"),"params":{"threadId":id,"includeTurns":false}})).await?;
                continue;
            }
        }
        if msg.get("method").is_none()
            && let Some(id) = msg["id"].as_str().and_then(|s| s.strip_prefix("inspect-"))
        {
            let info = &msg["result"]["thread"];
            // Codex can start ephemeral background work with the same
            // source label as the main TUI. A subagent is also not a reply.
            if !conversation(id, info)? {
                continue;
            }
            if let Some(first) = &thread {
                if first != id {
                    log.send(&json!({"event":"observer/changed"}))?;
                    return Ok(());
                }
            } else {
                thread = Some(id.to_owned());
                send(&mut ws, json!({"id":2,"method":"thread/resume","params":{"threadId":id,"excludeTurns":true}})).await?;
            }
            continue;
        }
        let Some(id) = thread.as_deref() else {
            continue;
        };
        if msg["id"] == 2 && msg.get("method").is_none() {
            let joined = &msg["result"]["thread"];
            if joined["id"] != id {
                return Err("Cannot join this Codex thread".into());
            }
            log.send(
                &json!({"event":"observer/ready","threadId":id,"status":joined["status"]["type"]}),
            )?;
        } else if let Some(event) = project(id, &msg) {
            log.send(&event)?;
        }
    }
}

pub async fn observe(ws: Option<Socket>, log: &mut Log) {
    // An adapter fault must not tear down the original TUI. End the feed
    // explicitly so the Reader cannot keep showing a stale ready state.
    if let Some(ws) = ws
        && follow(ws, log).await.is_ok()
    {
        return;
    }
    if let Err(e) = log.file.write_all(FAILED) {
        eprintln!("Cannot update event log ({e}). Use F6 for Terminal.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_verified_persistent_root_is_a_conversation() {
        let mut info = json!({"id":"t","source":"vscode","ephemeral":false});
        assert!(conversation("t", &info).unwrap());
        assert!(conversation("other", &info).is_err());
        assert!(conversation("t", &json!({"id":"t"})).is_err());
        info["ephemeral"] = true.into();
        assert!(!conversation("t", &info).unwrap());
        info["ephemeral"] = false.into();
        info["parentThreadId"] = "parent".into();
        assert!(!conversation("t", &info).unwrap());
    }

    #[test]
    fn project_only_selected_output_and_approval_ids() {
        let mut msg = json!({"method":"item/completed","params":{"threadId":"t","turnId":"turn",
            "item":{"id":"a","type":"agentMessage","text":"answer","raw":"private"}}});
        assert!(project("other", &msg).is_none());
        let reply = project("t", &msg).unwrap();
        assert_eq!(reply["text"], "answer");
        assert!(!reply.to_string().contains("private"));
        for kind in ["userMessage", "commandExecution", "fileChange", "reasoning"] {
            msg["params"]["item"]["type"] = kind.into();
            let event = project("t", &msg).unwrap();
            assert!(event.get("text").is_none());
            assert!(!event.to_string().contains("private"));
        }
        let approval = json!({"id":2,"method":"item/permissions/requestApproval",
             "params":{"threadId":"t","permissions":{"file":"private"}}});
        assert_eq!(
            project("t", &approval),
            Some(json!({"threadId":"t","event":"item/permissions/requestApproval","requestId":2}))
        );
    }

    #[tokio::test]
    async fn reserve_an_explicit_failure_record_at_the_log_limit() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Log::open(file.path()).unwrap();
        let exact = "a".repeat(log.remaining - 3);
        log.send(&json!(exact)).unwrap();
        assert!(log.send(&json!({})).is_err());
        observe(None, &mut log).await;
        let data = std::fs::read(file.path()).unwrap();
        assert_eq!(data.len(), 1024 * 1024);
        assert!(data.ends_with(FAILED));
    }
}
