//! Trusted Python extensions share the GTK wire format. One outstanding request,
//! one IO thread per enabled Reader. Python stdout is never a protocol stream.
use crate::rules;
use async_channel::Receiver;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::{
        fd::AsRawFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{self, Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
const LIMIT: usize = 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Block {
    pub style: String,
    pub text: String,
    #[serde(default)]
    pub links: Vec<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    Screen { blocks: Vec<Block>, readonly: bool },
    Draft { text: String },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Request {
    Screen { lines: Vec<String> },
    Draft { text: String },
}

fn decode(request: &Request, bytes: &[u8]) -> Result<Reply, String> {
    let (error, result): (Option<String>, Option<Reply>) =
        serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if let Some(error) = error {
        return Err(error);
    }
    let result = result.ok_or("Empty plugin result")?;
    match (request, &result) {
        (Request::Screen { .. }, Reply::Screen { blocks, .. }) => {
            if blocks.len() > 200 {
                return Err("Plugin returned more than 200 paragraphs".into());
            }
            let mut size = 0;
            let mut buttons = 0;
            for block in blocks {
                let n = block.text.chars().count();
                size += n;
                if size > 65536
                    || block.text.contains(['\0', '\r', '\n', '\u{2029}'])
                    || !rules::valid_style(&block.style)
                {
                    return Err("Invalid plugin paragraph, style or document size".into());
                }
                if block.links.is_empty() {
                    continue;
                }
                let edges = rules::boundaries(&block.text);
                let split = |i| edges.binary_search_by_key(&i, |p| p.1).is_err();
                let mut pos = 0;
                for &(start, end) in &block.links {
                    buttons += 1;
                    if start < pos
                        || start >= end
                        || end > n
                        || buttons > 64
                        || split(start)
                        || split(end)
                    {
                        return Err("Invalid copy range or too many buttons".into());
                    }
                    pos = end;
                }
            }
        }
        (Request::Draft { .. }, Reply::Draft { text })
            if !text.contains('\0') && text.len() <= 65536 => {}
        _ => return Err("Invalid plugin result for this request".into()),
    }
    Ok(result)
}

struct ChildGroup(Child);
impl Drop for ChildGroup {
    fn drop(&mut self) {
        // SAFETY: process_group(0) below creates a private group. The leader
        // has not been reaped, so its PID cannot have been reused.
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
        }
        let _ = self.0.wait();
    }
}

pub struct Worker {
    send: mpsc::SyncSender<Request>,
    socket: UnixStream,
}

type Response = Result<Reply, String>;

impl Worker {
    pub fn start(plugin: &str, paths: Vec<String>) -> io::Result<(Self, Receiver<Response>)> {
        let (mut channel, peer) = UnixStream::pair()?;
        let socket = channel.try_clone()?;
        let fd = peer.as_raw_fd();
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.args(["-I", "-B"])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/worker.py"))
            .arg(plugin)
            .arg(fd.to_string())
            .arg(process::id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        // SAFETY: fcntl is async-signal-safe. Inherit just the worker socket,
        // in this child only, without exposing it to concurrent spawns.
        unsafe {
            cmd.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = ChildGroup(cmd.spawn()?);
        drop(peer);
        let (send, requests) = mpsc::sync_channel(1);
        let (results, rx) = async_channel::bounded(1);
        thread::Builder::new()
            .name("loom-plugin".into())
            .spawn(move || {
                let _guard = child;
                let rules = match rules::load(&paths) {
                    Ok(rules) => rules,
                    Err(message) => {
                        let _ = results.send_blocking(Err(message));
                        return;
                    }
                };
                for (index, request) in requests.into_iter().enumerate() {
                    let ms = if index == 0 { 1000 } else { 350 };
                    let result = exchange(&mut channel, &request, ms).and_then(|mut reply| {
                        if let Reply::Screen { blocks, readonly } = &mut reply {
                            rules::apply(&rules, blocks, readonly)?;
                        }
                        Ok(reply)
                    });
                    let failed = result.is_err();
                    if results.send_blocking(result).is_err() || failed {
                        break;
                    }
                }
            })?;
        Ok((Self { send, socket }, rx))
    }
    fn enqueue(&self, request: Request) -> Result<(), String> {
        self.send
            .try_send(request)
            .map_err(|_| "Plugin busy or stopped. Reload with F5.".into())
    }
    pub fn screen(&self, lines: Vec<String>) -> Result<(), String> {
        self.enqueue(Request::Screen { lines })
    }
    pub fn draft(&self, text: String) -> Result<(), String> {
        self.enqueue(Request::Draft { text })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Wake a blocked read immediately on F5/F6, including a hung handle().
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

fn exchange(stream: &mut UnixStream, request: &Request, ms: u64) -> Response {
    let end = Instant::now() + Duration::from_millis(ms);
    let remaining = || {
        end.checked_duration_since(Instant::now())
            .filter(|t| !t.is_zero())
            .ok_or(io::ErrorKind::TimedOut)
    };
    let mut run = || -> io::Result<Vec<u8>> {
        let mut message = serde_json::to_vec(request)?;
        message.push(b'\n');
        if message.len() > LIMIT {
            return Err(io::Error::other("Plugin request exceeds 1 MiB"));
        }
        let mut data = &message[..];
        while !data.is_empty() {
            stream.set_write_timeout(Some(remaining()?))?;
            let n = stream.write(data)?;
            if n == 0 {
                return Err(io::Error::other("Plugin disconnected"));
            }
            data = &data[n..];
        }
        message.clear();
        let mut buf = [0; 16384];
        while message.len() < LIMIT {
            stream.set_read_timeout(Some(remaining()?))?;
            let n = stream.read(&mut buf)?;
            if n == 0 {
                return Err(io::Error::other("Plugin exited without replying"));
            }
            message.extend_from_slice(&buf[..n]);
            if message.ends_with(b"\n") && message.len() <= LIMIT {
                return Ok(message);
            }
        }
        Err(io::Error::other("Plugin reply exceeds 1 MiB"))
    };
    let bytes = run().map_err(|e| match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            format!("Plugin timed out after {ms} ms")
        }
        _ => e.to_string(),
    })?;
    decode(request, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_ranges_count_scalars_and_cannot_overlap() {
        let req = Request::Screen { lines: vec![] };
        for (pairs, accepted) in [
            ("[[1,3]]", true),
            ("[[0,4]]", false),
            ("[[0,2],[1,3]]", false),
        ] {
            let json = format!(
                r#"[null,{{"blocks":[{{"style":"body","text":"中👍e","links":{pairs}}}],"readonly":false}}]"#
            );
            assert_eq!(decode(&req, json.as_bytes()).is_ok(), accepted);
        }
    }

    #[test]
    fn copy_does_not_split_a_grapheme_after_the_renderer() {
        let request = Request::Screen { lines: vec![] };
        let json =
            r#"[null,{"blocks":[{"style":"body","text":"é","links":[[0,1]]}],"readonly":false}]"#;
        assert!(decode(&request, json.as_bytes()).is_err());
    }

    #[test]
    fn lens_reads_the_screen_and_transforms_the_local_draft() {
        let plugin = concat!(env!("CARGO_MANIFEST_DIR"), "/../plugins/lens.py");
        let (worker, rx) = Worker::start(plugin, vec![]).unwrap();
        worker
            .screen(vec!["中 https://example.org".into()])
            .unwrap();
        let Reply::Screen { blocks, .. } = rx.recv_blocking().unwrap().unwrap() else {
            panic!()
        };
        assert_eq!(blocks[0].links, [(2, 21)]);
        worker.draft("/upper coding".into()).unwrap();
        assert_eq!(
            rx.recv_blocking().unwrap().unwrap(),
            Reply::Draft {
                text: "CODING".into()
            }
        );
    }
}
