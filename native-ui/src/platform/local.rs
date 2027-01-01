//! Local byte transport. Authenticate the live ACP helper on the same
//! connected stream that will carry the prompt, before writing any bytes.
#[cfg_attr(windows, path = "local/windows.rs")]
#[cfg_attr(unix, path = "local/unix.rs")]
mod system;
use std::{io, time::Duration};
pub use system::*;

/// The next client. Accepting fails while this process has no free descriptor,
/// and then works again, so a failure never ends a listener.
pub async fn next_client<T>(mut accept: impl AsyncFnMut() -> io::Result<T>) -> T {
    let mut failed = false;
    loop {
        match accept().await {
            Ok(client) => return client,
            Err(e) if !failed => eprintln!("Commands to this window have to wait. {e}"),
            Err(_) => {}
        }
        failed = true;
        // The failed client still waits, so the next try would follow at once.
        async_io::Timer::after(Duration::from_secs(1)).await;
    }
}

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
fn a_listener_goes_on_after_a_failed_accept() {
    let mut results = [Err(io::ErrorKind::Other.into()), Ok(7)].into_iter();
    let client = next_client(async || results.next().unwrap());
    assert_eq!(async_io::block_on(client), 7);
}

#[test]
fn a_peer_is_identified_by_its_process() {
    let (stream, _there) = pair().unwrap();
    assert!(verify_peer(&stream, std::process::id()).is_ok());
    assert!(verify_peer(&stream, 1).is_err());
}
