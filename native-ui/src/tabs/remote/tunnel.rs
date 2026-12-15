//! Only trusted OpenSSH destinations. The application stores no credentials,
//! and a listener lives exactly as long as a picker or tab needs its route.
use crate::{i18n::tr, platform::ssh::Forward};
use serde::{Deserialize, Serialize};
use std::{io, sync::Arc};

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
            return Err(tr(
                "Enter a trusted SSH alias or user@host. Configure the port and keys in ~/.ssh/config.",
            ));
        }
        if !self.socket.starts_with('/')
            || self.socket.len() < 2
            || !self
                .socket
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        {
            return Err(tr(
                "Enter an absolute Linux socket path using letters, numbers, / . _ and -.",
            ));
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
        Ok(Self::Ssh(Arc::new(Tunnel {
            host,
            forward: Forward::new()?,
        })))
    }
    pub fn path(&self) -> &str {
        match self {
            Self::Primary(path) => path,
            Self::Ssh(tunnel) => tunnel.forward.path(),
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
        tunnel
            .forward
            .ensure(&tunnel.host.target, &tunnel.host.socket)
            .await
    }
}

pub struct Tunnel {
    host: Host,
    forward: Forward,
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
