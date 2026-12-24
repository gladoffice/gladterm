//! Local byte transport. Authenticate the live ACP helper on the same
//! connected stream that will carry the prompt, before writing any bytes.
#[cfg_attr(windows, path = "local/windows.rs")]
#[cfg_attr(unix, path = "local/unix.rs")]
mod system;
use std::io;
pub use system::*;

pub fn verify_peer(stream: &Stream, pid: u32) -> io::Result<()> {
    if system::peer(stream)? != pid {
        return Err(io::Error::other(
            "ACP process changed. Reopen this session.",
        ));
    }
    Ok(())
}

pub fn suggested_remote_socket() -> String {
    // The remote UID can differ. The host editor always shows this value.
    let uid = system::remote_user();
    format!("/run/user/{uid}/gladterm-{uid}/control")
}

pub fn lan_addresses() -> Vec<(String, String)> {
    let mut list = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if let std::net::IpAddr::V4(ip) = interface.ip()
                && (ip.is_private() || ip.is_link_local())
            {
                list.push((interface.name, ip.to_string()));
            }
        }
    }
    list.sort_by_key(|(name, _)| !name.starts_with(['w', 'e']));
    list
}

#[test]
fn a_peer_is_identified_by_its_process() {
    let (stream, _there) = pair().unwrap();
    assert!(verify_peer(&stream, std::process::id()).is_ok());
    assert!(verify_peer(&stream, 1).is_err());
}
