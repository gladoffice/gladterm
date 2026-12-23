//! The SSH process and its private socket live until the last route drops.
pub mod mounts;
use futures_util::lock::Mutex;
use std::{
    fs, io,
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub struct Forward {
    path: String,
    child: Mutex<Option<Session>>,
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
    pub fn new() -> io::Result<Self> {
        // A short, private directory also avoids sockaddr_un path overflow
        // and keeps unrelated socket files out of reconnect cleanup.
        let dir = tempfile::Builder::new()
            .prefix("gladterm-ssh-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")?;
        let path = dir.path().join("control").to_str().unwrap().to_owned();
        Ok(Self {
            path,
            child: Mutex::default(),
            _directory: dir,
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
        if let Err(e) = fs::remove_file(&self.path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        let mut process = self.start(target, socket)?;
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if process.0.try_wait()?.is_some() {
                return Err(io::Error::other(crate::i18n::msg(
                    "SSH failed. Run ssh {} in a terminal to verify its host key and key-based login.",
                    &[&target],
                )));
            }
            if Path::new(&self.path)
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_socket())
            {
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
    fn start(&self, target: &str, socket: &str) -> io::Result<Session> {
        let mut cmd = Command::new("ssh");
        cmd.args([
            "-NT",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oExitOnForwardFailure=yes",
            "-oConnectTimeout=8",
            "-oServerAliveInterval=8",
            "-oServerAliveCountMax=2",
            "-oControlMaster=no",
            "-oControlPath=none",
            "-oForwardAgent=no",
            "-oForwardX11=no",
            "-oPermitLocalCommand=no",
        ])
        // The ssh of macOS 11 does not know this option.
        .args((!cfg!(target_os = "macos")).then_some("-oForkAfterAuthentication=no"))
        .arg("-L")
        .arg(format!("{}:{}", self.path, socket))
        .arg("--")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        super::process::kill_with_parent(&mut cmd);
        cmd.spawn().map(Session)
    }
}
