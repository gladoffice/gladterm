//! Only trusted OpenSSH destinations. The application stores no credentials,
//! and a listener lives exactly as long as a picker or tab needs its route.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub target: String,
    pub socket: String,
}

impl Host {
    pub fn validate(&self) -> Result<(), &'static str> {
        let mut parts = self.target.split('@');
        if !parts.by_ref().take(2).all(crate::plugin_paths::valid_name) || parts.next().is_some() {
            return Err(
                "Enter a trusted SSH alias or user@host. Configure the port and keys in ~/.ssh/config.",
            );
        }
        if !self.socket.starts_with('/')
            || self.socket.len() < 2
            || !self
                .socket
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        {
            return Err("Enter an absolute Linux socket path using letters, numbers, / . _ and -.");
        }
        Ok(())
    }
}

#[derive(Clone)]
pub enum Route {
    Primary(String),
    Ssh(Arc<Tunnel>),
}
impl PartialEq for Route {
    fn eq(&self, other: &Self) -> bool {
        self.path() == other.path()
    }
}
impl Route {
    pub fn new(host: Host) -> io::Result<Self> {
        // A short, private directory also avoids sockaddr_un path overflow
        // and keeps unrelated socket files out of reconnect cleanup.
        let dir = tempfile::Builder::new()
            .prefix("gladterm-ssh-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")?;
        let path = dir.path().join("control").to_str().unwrap().to_owned();
        Ok(Self::Ssh(Arc::new(Tunnel {
            host,
            path,
            child: Mutex::default(),
            _directory: dir,
        })))
    }
    pub fn path(&self) -> &str {
        match self {
            Self::Primary(path) => path,
            Self::Ssh(tunnel) => &tunnel.path,
        }
    }
    pub fn host(&self) -> Option<&Host> {
        match self {
            Self::Primary(_) => None,
            Self::Ssh(tunnel) => Some(&tunnel.host),
        }
    }
    pub async fn ensure(&self) -> io::Result<()> {
        let Self::Ssh(tunnel) = self else {
            return Ok(());
        };
        let mut process = {
            let mut slot = tunnel.child.lock().unwrap();
            if let Some(ssh) = slot.as_mut()
                && ssh.0.try_wait()?.is_none()
            {
                return Ok(());
            }
            slot.take();
            if let Err(e) = fs::remove_file(&tunnel.path)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e);
            }
            tunnel.start()?
        };
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if process.0.try_wait()?.is_some() {
                return Err(io::Error::other(format!(
                    "SSH failed. Run ssh {} in a terminal to verify its host key and key-based login.",
                    tunnel.host.target,
                )));
            }
            if Path::new(&tunnel.path)
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_socket())
            {
                *tunnel.child.lock().unwrap() = Some(process);
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other(
                    "SSH timed out. Check the network and SSH configuration.",
                ));
            }
            async_io::Timer::after(Duration::from_millis(35)).await;
        }
    }
}

pub struct Tunnel {
    host: Host,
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

impl Tunnel {
    fn start(&self) -> io::Result<Session> {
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
            "-oForkAfterAuthentication=no",
            "-oForwardAgent=no",
            "-oForwardX11=no",
            "-oPermitLocalCommand=no",
            "-L",
        ])
        .arg(format!("{}:{}", self.path, self.host.socket))
        .arg("--")
        .arg(&self.host.target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        {
            let parent = std::process::id();
            // SAFETY: only the prctl and getppid syscalls execute after fork.
            // Recheck the parent in case the GUI exited while installing the signal.
            unsafe {
                cmd.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    if libc::getppid() as u32 != parent {
                        return Err(io::Error::from_raw_os_error(libc::ESRCH));
                    }
                    Ok(())
                });
            }
        }
        cmd.spawn().map(Session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_destination_and_an_absolute_remote_socket_are_accepted() {
        let valid = |target: &str, socket: &str| {
            Host {
                target: target.to_owned(),
                socket: socket.to_owned(),
            }
            .validate()
            .is_ok()
        };
        assert!(valid("me@lab-01", "/run/user/1000/gladterm-1000/control"));
        assert!(valid("desk", "/tmp/gt/session"));
        for target in ["-V", "@server", "a@b@c", "a@", "host\n", "$(id)", "a b"] {
            assert!(!valid(target, "/tmp/test"));
        }
        for path in ["~/control", "a:22", "/tmp/x:22", "/tmp/%h", "/tmp/x\n"] {
            assert!(!valid("lab", path));
        }
    }
}
