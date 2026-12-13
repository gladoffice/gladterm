#[cfg(all(test, feature = "ghostty"))]
#[path = "../research/replay/chunks.rs"]
mod chunks;
#[cfg(feature = "ghostty")]
mod ghostty;
mod screen;
mod session;
mod startup;

use screen::{Engine, Frame, Size};
use serde::Deserialize;
use serde_json::json;
use session::Session;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    os::unix::fs::MetadataExt,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    task::{JoinSet, LocalSet},
    time::timeout,
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Spawn {
        argv: Vec<String>,
        cols: u16,
        rows: u16,
    },
    List,
    Claim {
        id: u64,
    },
    Input {
        id: u64,
        data: Vec<u8>,
        expected: Option<u64>,
    },
    Resize {
        id: u64,
        cols: u16,
        rows: u16,
    },
    Scroll {
        id: u64,
        delta: i32,
    },
    Poll {
        id: u64,
        after: u64,
        wait: u64,
        #[serde(default)]
        delta: bool,
    },
    Close {
        id: u64,
    },
}
#[derive(Default)]
struct Server {
    engine: Engine,
    next: Cell<u64>,
    sessions: RefCell<HashMap<u64, Rc<Session>>>,
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    idle_trim: Cell<Option<tokio::task::JoinHandle<()>>>,
}
impl Server {
    fn session(&self, id: u64) -> io::Result<Rc<Session>> {
        self.sessions
            .borrow()
            .get(&id)
            .cloned()
            .ok_or_else(|| io::Error::other("unknown session; use list"))
    }

    async fn handle(
        &self,
        req: Request,
        client: &Rc<()>,
        base: &mut Option<(u64, Rc<Frame>)>,
    ) -> io::Result<Vec<u8>> {
        match req {
            Request::Spawn {
                mut argv,
                cols,
                rows,
            } => {
                if argv.is_empty() {
                    let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty());
                    argv.push(shell.unwrap_or_else(|| "/bin/sh".into()));
                }
                let s = Session::start(Size(cols, rows), argv, self.engine)?;
                #[cfg(all(target_os = "linux", target_env = "gnu"))]
                if let Some(trim) = self.idle_trim.take() {
                    trim.abort();
                }
                let id = self.next.get() + 1;
                self.next.set(id);
                let pid = s.pid;
                self.sessions.borrow_mut().insert(id, s);
                return Ok(json!({"id":id,"pid":pid}).to_string().into_bytes());
            }
            Request::List => {
                let items: Vec<_> = self
                    .sessions
                    .borrow()
                    .iter()
                    .map(|(id, s)| {
                        json!({
                            "id": id, "pid": s.pid, "exit": s.exit.borrow().as_ref(),
                            "controlled": s.controlled(),
                        })
                    })
                    .collect();
                return Ok(json!({"sessions":items}).to_string().into_bytes());
            }

            Request::Poll {
                id,
                after,
                wait,
                delta,
            } => {
                if !delta
                    || base
                        .as_ref()
                        .is_some_and(|(sid, f)| *sid != id || f.seq != after)
                {
                    *base = None;
                }
                let session = self.session(id)?;
                let Some(frame) = session.poll(after, wait).await? else {
                    return Ok(serde_json::to_vec(&json!({"seq":after}))?);
                };
                let bytes = frame.encode(base.as_ref().map(|(_, f)| f.as_ref()))?;
                *base = (delta && frame.cacheable()).then_some((id, frame));
                return Ok(bytes);
            }
            Request::Claim { id } => self.session(id)?.control(client, |_| Ok(()))?,
            Request::Input { id, data, expected } => self
                .session(id)?
                .control(client, |s| s.input(data, expected))?,
            Request::Resize { id, cols, rows } => self
                .session(id)?
                .control(client, |s| s.resize(Size(cols, rows)))?,
            Request::Scroll { id, delta } => self.session(id)?.control(client, |s| {
                s.scroll(delta);
                Ok(())
            })?,
            Request::Close { id } => {
                if base.as_ref().is_some_and(|(sid, _)| *sid == id) {
                    *base = None;
                }
                self.session(id)?.close();
                self.sessions.borrow_mut().remove(&id);
                // Give child reaping and idle delta bases time to release their
                // buffers. Never scan the heap while another session is active.
                #[cfg(all(target_os = "linux", target_env = "gnu"))]
                if self.sessions.borrow().is_empty() {
                    self.idle_trim.set(Some(tokio::task::spawn_local(async {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        // SAFETY: glibc owns the heap and accepts any padding.
                        unsafe { libc::malloc_trim(0) };
                    })));
                }
            }
        }
        Ok(b"{\"ok\":true}".to_vec())
    }
    async fn serve(&self, stream: UnixStream) -> io::Result<()> {
        let (r, mut w) = stream.into_split();
        let mut r = BufReader::new(r);
        let client = Rc::new(());
        let mut base = None;
        loop {
            let mut line = vec![];
            {
                let mut packet = (&mut r).take(1024 * 1024);
                let read = packet.read_until(b'\n', &mut line);
                tokio::pin!(read);
                // A background tab stops requesting frames. Drop only the
                // delta base, never a partial request or the PTY itself.
                if base.is_some() {
                    match timeout(Duration::from_secs(2), &mut read).await {
                        Ok(result) => result?,
                        Err(_) => {
                            base = None;
                            read.await?
                        }
                    }
                } else {
                    read.await?
                };
            }
            if !line.ends_with(b"\n") {
                return Ok(());
            }
            let result = match serde_json::from_slice(&line) {
                Ok(req) => self.handle(req, &client, &mut base).await,
                Err(e) => Err(e.into()),
            };
            let mut reply =
                result.unwrap_or_else(|e| json!({"error":e.to_string()}).to_string().into_bytes());
            reply.push(b'\n');
            match timeout(Duration::from_secs(5), w.write_all(&reply)).await? {
                // Closing a tab cancels its long poll without reading the reply.
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
                result => result?,
            }
        }
    }
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (engine, path) = match args.as_slice() {
        [opt, path, argv @ ..] if opt == "--startup" => startup::run(path.as_ref(), argv),
        [path] => (Engine::default(), path),
        [opt, name, path] if opt == "--engine" && name == "alacritty" => (Engine::Alacritty, path),
        #[cfg(feature = "ghostty")]
        [opt, name, path] if opt == "--engine" && name == "ghostty" => (Engine::Ghostty, path),
        _ => {
            return Err(io::Error::other(
                "gladtermd [--engine alacritty|ghostty] SOCKET (ghostty requires --features ghostty)",
            ));
        }
    };
    serve(engine, PathBuf::from(path))
}

#[tokio::main(flavor = "current_thread")]
async fn serve(engine: Engine, path: PathBuf) -> io::Result<()> {
    let dir = std::fs::metadata(path.parent().unwrap())?;
    if dir.mode() & 0o077 != 0 || dir.uid() != rustix_openpty::rustix::process::geteuid().as_raw() {
        return Err(io::Error::other("use a private directory (mode 0700)"));
    }
    let listener = UnixListener::bind(&path)?;
    let server = Rc::new(Server {
        engine,
        ..Default::default()
    });
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let tasks = LocalSet::new();
    tasks
        .run_until(async {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    _ = terminate.recv() => break,
                    _ = tokio::signal::ctrl_c() => break,
                    Some(result) = clients.join_next() => {
                        if let Err(e) = result { eprintln!("client task failed: {e}"); }
                    }
                    accepted = listener.accept() => {
                        let (stream, _) = accepted?;
                        let srv = server.clone();
                        clients.spawn_local(async move {
                            if let Err(e) = srv.serve(stream).await {
                                eprintln!("client disconnected: {e}");
                            }
                        });
                    }
                }
            }
            clients.shutdown().await;
            for s in server.sessions.borrow().values() {
                s.close();
            }
            std::fs::remove_file(path)
        })
        .await?;
    // Only session tasks remain. Wait for the children to be reaped.
    tasks.await;
    Ok(())
}
