//! The SSH process and its private socket live until the last route drops.
pub mod mounts;
use futures_util::lock::Mutex;
use std::{
    io,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub struct Forward {
    path: String,
    child: Mutex<Option<Session>>,
    #[cfg(unix)]
    _directory: tempfile::TempDir,
}

struct Session(Child);

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Forward {
    #[cfg(unix)]
    pub fn new() -> io::Result<Self> {
        // A short, private directory also avoids sockaddr_un path overflow
        // and keeps unrelated socket files out of reconnect cleanup.
        let dir = tempfile::Builder::new()
            .prefix("gladterm-ssh-")
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in("/tmp")?;
        let path = dir.path().join("control").to_str().unwrap().to_owned();
        Ok(Self {
            path,
            child: Mutex::default(),
            _directory: dir,
        })
    }

    /// The ssh of Windows cannot make a socket file. A random address avoids
    /// others in use, and Windows picks a port that it did not reserve. This keeps
    /// nobody out: every user of this computer can list and open it, as
    /// `docs/windows.md` says.
    #[cfg(windows)]
    pub fn new() -> io::Result<Self> {
        let [a, b, c] = gladterm_control::random()?;
        let address = std::net::Ipv4Addr::new(127, a, b, c.clamp(1, 254));
        let free = std::net::TcpListener::bind((address, 0))?.local_addr()?;
        Ok(Self {
            path: format!("{}{free}", super::local::PORT),
            child: Mutex::default(),
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub async fn ensure(&self, target: &str, socket: &str) -> io::Result<()> {
        // A reconnect and a session picker can share one route. Keep the
        // lock until the socket is ready so neither unlinks the other's listener.
        let mut slot = self.child.lock().await;
        if let Some(ssh) = slot.as_mut()
            && ssh.0.try_wait()?.is_none()
        {
            return Ok(());
        }
        slot.take();
        #[cfg(unix)]
        if let Err(e) = std::fs::remove_file(&self.path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        let mut process = self.start(target, socket)?;
        // ssh itself gives up on a network that does not answer. The rest is for a
        // person whom the agent or the security key asks.
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if process.0.try_wait()?.is_some() {
                return Err(io::Error::other(crate::i18n::msg(
                    "SSH failed. Run ssh {} in a terminal to verify its host key and key-based login.",
                    &[&target],
                )));
            }
            if self.listening().await {
                *slot = Some(process);
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other(crate::i18n::tr(
                    "SSH timed out. Check the network and SSH configuration.",
                )));
            }
            async_io::Timer::after(Duration::from_millis(35)).await;
        }
    }

    #[cfg(unix)]
    async fn listening(&self) -> bool {
        use std::os::unix::fs::FileTypeExt;
        std::path::Path::new(&self.path)
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_socket())
    }

    #[cfg(windows)]
    async fn listening(&self) -> bool {
        let wait = async {
            async_io::Timer::after(Duration::from_millis(300)).await;
            Err(io::ErrorKind::TimedOut.into())
        };
        futures_lite::future::or(super::local::connect(&self.path), wait)
            .await
            .is_ok()
    }

    fn start(&self, target: &str, socket: &str) -> io::Result<Session> {
        let mut cmd = Command::new("ssh");
        gladterm_control::without_console(&mut cmd);
        cmd.args([
            "-NT",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            // The user's own forwards for this host can fail, for example because
            // another ssh has the port. `ensure` waits for ours.
            "-oExitOnForwardFailure=no",
            // Input and screens are JSON. A pasted text takes almost four times its
            // size without this, and a slow upload would exceed the time limits.
            "-oCompression=yes",
            "-oConnectTimeout=8",
            "-oServerAliveInterval=8",
            "-oServerAliveCountMax=2",
            "-oControlMaster=no",
            "-oControlPath=none",
            "-oForwardAgent=no",
            "-oForwardX11=no",
            "-oPermitLocalCommand=no",
        ])
        // The ssh of macOS 11 and Windows 10 does not know this option.
        .args(cfg!(target_os = "linux").then_some("-oForkAfterAuthentication=no"))
        .arg("-L")
        .arg(format!(
            "{}:{}",
            self.path.trim_start_matches("tcp:"),
            socket
        ))
        .arg("--")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        super::process::kill_with_parent(&mut cmd);
        let session = Session(cmd.spawn()?);
        super::process::adopt(&session.0)?;
        Ok(session)
    }
}

/// Hyper-V, WSL and Docker reserve blocks of ports that nobody else can open. See
/// `netsh int ipv4 show excludedportrange tcp`.
#[cfg(windows)]
#[test]
fn a_forward_never_gets_a_reserved_port() {
    for _ in 0..2000 {
        let forward = Forward::new().unwrap();
        let address = forward.path().strip_prefix(super::local::PORT).unwrap();
        std::net::TcpListener::bind(address).unwrap_or_else(|e| panic!("{address}: {e}"));
    }
}
