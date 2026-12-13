mod screen;
mod session;

use screen::Size;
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
    },
    Close {
        id: u64,
    },
}
#[derive(Default)]
struct Server {
    next: Cell<u64>,
    sessions: RefCell<HashMap<u64, Rc<Session>>>,
}
impl Server {
    fn session(&self, id: u64) -> io::Result<Rc<Session>> {
        self.sessions
            .borrow()
            .get(&id)
            .cloned()
            .ok_or_else(|| io::Error::other("unknown session; use list"))
    }

    async fn handle(&self, req: Request) -> io::Result<Vec<u8>> {
        match req {
            Request::Spawn { argv, cols, rows } => {
                let s = Session::start(Size(cols, rows), argv)?;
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
                    .map(|(id, s)| json!({"id":id,"pid":s.pid,"exit":s.exit.borrow().as_ref()}))
                    .collect();
                return Ok(json!({"sessions":items}).to_string().into_bytes());
            }

            Request::Poll { id, after, wait } => {
                return match self.session(id)?.poll(after, wait).await? {
                    Some(frame) => Ok(serde_json::to_vec(&frame)?),
                    None => Ok(serde_json::to_vec(&json!({"seq":after}))?),
                };
            }
            Request::Input { id, data, expected } => self.session(id)?.input(data, expected)?,
            Request::Resize { id, cols, rows } => self.session(id)?.resize(Size(cols, rows))?,
            Request::Scroll { id, delta } => self.session(id)?.scroll(delta),
            Request::Close { id } => {
                self.session(id)?.close();
                self.sessions.borrow_mut().remove(&id);
            }
        }
        Ok(b"{\"ok\":true}".to_vec())
    }
    async fn serve(&self, stream: UnixStream) -> io::Result<()> {
        let (r, mut w) = stream.into_split();
        let mut r = BufReader::new(r);
        loop {
            let mut line = vec![];
            (&mut r)
                .take(1024 * 1024)
                .read_until(b'\n', &mut line)
                .await?;
            if !line.ends_with(b"\n") {
                return Ok(());
            }
            let result = match serde_json::from_slice(&line) {
                Ok(req) => self.handle(req).await,
                Err(e) => Err(e.into()),
            };
            let mut reply =
                result.unwrap_or_else(|e| json!({"error":e.to_string()}).to_string().into_bytes());
            reply.push(b'\n');
            timeout(Duration::from_secs(5), w.write_all(&reply)).await??;
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("loomd /private/directory/socket"),
    );
    let dir = std::fs::metadata(path.parent().unwrap())?;
    if dir.mode() & 0o077 != 0 || dir.uid() != rustix_openpty::rustix::process::geteuid().as_raw() {
        return Err(io::Error::other("use a private directory (mode 0700)"));
    }
    let listener = UnixListener::bind(&path)?;
    let server = Rc::new(Server::default());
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
