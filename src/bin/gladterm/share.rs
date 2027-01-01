//! One foreground share per desktop panel. Only the restricted phone protocol
//! crosses this connection. The daemon itself never listens on a network port.
use super::{
    Result,
    alarm::{alarm, clock},
    mobile::Bridge,
};
use gladterm_pair::{Invitation, Stream};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::Path,
    sync::{Arc, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};

/// How many devices may prove at the same time that they know the key.
const HANDSHAKES: usize = 32;
/// Seconds until an invitation without a device ends.
const LIFETIME: u32 = 120;

/// A device that has not proven yet that it knows the key.
struct Guest {
    ip: IpAddr,
    tcp: TcpStream,
    proof: JoinHandle<()>,
}

/// Who leaves when another device needs the place: the oldest connection from
/// the address that has the most.
fn crowding(ips: &[IpAddr]) -> usize {
    let count = |ip| ips.iter().filter(|other| *other == ip).count();
    // max_by_key returns the last of several equal ones, so look from the end.
    (0..ips.len())
        .rev()
        .max_by_key(|i| count(&ips[*i]))
        .unwrap_or(0)
}

fn line(input: &mut impl BufRead, limit: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    input.take(limit).read_until(b'\n', &mut data)?;
    if !data.ends_with(b"\n") {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(data)
}

fn listen(args: &[String]) -> Result<(TcpListener, Invitation)> {
    match args {
        [kind, addr] if kind == "--lan" => {
            let ip = addr.parse::<Ipv4Addr>()?;
            if !is_near(ip.into()) {
                return Err("Choose a private LAN address".into());
            }
            let listener = TcpListener::bind((ip, 0))?;
            let invite = Invitation::new(&format!("ws://{}", listener.local_addr()?))?;
            Ok((listener, invite))
        }
        [kind, url] if kind == "--tunnel" && url.starts_with("wss://") => {
            let invite = Invitation::new(url)?;
            Ok((TcpListener::bind((Ipv4Addr::LOCALHOST, 7676))?, invite))
        }
        _ => Err("Open Hosts and choose how to share this computer.".into()),
    }
}

/// Wait for the first device with the key. Silent connections hold up no
/// other, however many there are. The invitation and the port are gone
/// afterwards, and later proofs count for nothing.
fn first_peer(
    listener: TcpListener,
    invitation: Invitation,
    expired: impl Fn() -> bool,
) -> io::Result<Stream> {
    listener.set_nonblocking(true)?;
    let invitation = Arc::new(invitation);
    let (sender, proven) = mpsc::channel();
    let mut guests: Vec<Guest> = Vec::new();
    while !expired() {
        use io::ErrorKind::{ConnectionAborted, ConnectionReset, WouldBlock};
        let mut wait = Duration::from_millis(20);
        guests.retain(|guest| !guest.proof.is_finished());
        match listener.accept() {
            Ok((tcp, addr)) => {
                wait = Duration::ZERO;
                // Some systems pass the mode of the listener on.
                if is_near(addr.ip())
                    && tcp.set_nonblocking(false).is_ok()
                    && let Ok(copy) = tcp.try_clone()
                {
                    if guests.len() == HANDSHAKES {
                        // The one to end may have just shown the key.
                        if let Ok(stream) = proven.try_recv() {
                            return Ok(stream);
                        }
                        let ips: Vec<_> = guests.iter().map(|guest| guest.ip).collect();
                        let guest = guests.remove(crowding(&ips));
                        let _ = guest.tcp.shutdown(Shutdown::Both);
                    }
                    let (invitation, sender) = (invitation.clone(), sender.clone());
                    guests.push(Guest {
                        ip: addr.ip(),
                        tcp: copy,
                        proof: thread::spawn(move || {
                            if let Ok(stream) = invitation.accept(tcp) {
                                let _ = sender.send(stream);
                            }
                        }),
                    });
                }
            }
            // Windows reports a peer that left before this as a reset.
            Err(e) if matches!(e.kind(), ConnectionAborted | ConnectionReset | WouldBlock) => {}
            Err(e) => return Err(e),
        }
        if let Ok(stream) = proven.recv_timeout(wait) {
            return Ok(stream);
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

fn expired(start: Duration, now: Duration) -> bool {
    now.saturating_sub(start) >= Duration::from_secs(LIFETIME.into())
}

fn is_near(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() || ip.is_loopback())
}

pub(super) fn host(socket: &Path, args: &[String]) -> Result<()> {
    let (args, writable) = match args {
        [args @ .., last] if last == "--control" => (args, true),
        _ => (args, false),
    };
    let mut bridge = Bridge::open(socket, writable)?;
    let (listener, invitation) = listen(args)?;
    // EOF on the parent pipe revokes the share even during a blocking handshake.
    thread::spawn(|| {
        let _ = io::stdin().read(&mut [0]);
        std::process::exit(0);
    });
    // This dedicated helper has no other timers. Bound the total invitation
    // lifetime, including incomplete connection attempts.
    alarm(LIFETIME);
    let start = clock();
    // The alarm stands still while the computer sleeps.
    let expired = || expired(start, clock());
    writeln!(io::stdout(), "{}", invitation.code())?;
    io::stdout().flush()?;
    let mut peer = BufReader::new(first_peer(listener, invitation, expired)?);
    if line(&mut peer, 16)? != b"mobile\n" {
        return Err("Update both devices.".into());
    }
    if expired() {
        return Err("Code expired. Create a new one and scan within two minutes.".into());
    }
    // Cancel our one-use timer after the authenticated greeting.
    alarm(0);
    peer.get_mut().write_all(b"ok\n")?;
    writeln!(io::stdout(), "connected")?;
    io::stdout().flush()?;
    loop {
        let request = line(&mut peer, 32 * 1024)?;
        let mut reply = serde_json::to_vec(&bridge.reply(&request)?)?;
        reply.push(b'\n');
        peer.get_mut().write_all(&reply)?;
    }
}

pub(super) fn join() -> Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut stream =
        Invitation::parse(std::str::from_utf8(&line(&mut input, 2048)?)?)?.connect()?;
    stream.write_all(b"mobile\n")?;
    let mut peer = BufReader::new(stream);
    if line(&mut peer, 16)? != b"ok\n" {
        return Err("Check both GladTerm versions.".into());
    }
    loop {
        peer.get_mut().write_all(&line(&mut input, 32 * 1024)?)?;
        output.write_all(&line(&mut peer, 16 * 1024 * 1024)?)?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_address_with_the_most_connections_makes_room() {
        let [phone, a, b] = [1, 2, 3].map(|n| IpAddr::from([192, 168, 0, n]));
        assert_eq!(crowding(&[phone, a, b, a]), 1);
        assert_eq!(crowding(&[b, phone, a, b, a]), 0);
        assert_eq!(crowding(&[phone, a, b]), 0);
    }

    #[test]
    fn a_share_listens_only_on_a_private_address() {
        for public in ["0.0.0.0", "8.8.8.8", "172.32.0.1", "192.169.0.1", "::"] {
            assert!(
                listen(&["--lan".into(), public.into()]).is_err(),
                "{public}"
            );
        }
        assert!(!is_near("8.8.8.8".parse().unwrap()));
        assert!(!is_near("2001:db8::1".parse().unwrap()));
        let (listener, _) = listen(&["--lan".into(), "127.0.0.1".into()]).unwrap();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
        // The connector of the tunnel runs on this computer.
        let tunnel = ["--tunnel".into(), "wss://gladterm.example".into()];
        match listen(&tunnel) {
            Ok((listener, _)) => {
                let address = listener.local_addr().unwrap();
                assert_eq!(address, (Ipv4Addr::LOCALHOST, 7676).into());
            }
            Err(e) => assert!(e.to_string().contains("in use"), "{e}"),
        }
    }

    /// Another test can have the port next, or a process that one starts.
    fn closes(addr: std::net::SocketAddr) -> bool {
        let start = Instant::now();
        while TcpStream::connect(addr).is_ok() {
            if start.elapsed() > Duration::from_secs(5) {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }

    #[test]
    fn an_invitation_ends_after_two_minutes() {
        let start = Duration::from_secs(1000);
        for (later, ends) in [(0, false), (119, false), (120, true), (9000, true)] {
            assert_eq!(expired(start, start + Duration::from_secs(later)), ends);
        }
    }

    #[test]
    fn an_expired_invitation_closes_its_port_without_a_device() {
        let (listener, invitation) = listen(&["--lan".into(), "127.0.0.1".into()]).unwrap();
        let addr = listener.local_addr().unwrap();
        let start = Instant::now();
        let expired = || start.elapsed() >= Duration::from_millis(100);
        let result = first_peer(listener, invitation, expired);
        assert_eq!(result.err().unwrap().kind(), io::ErrorKind::TimedOut);
        assert!(closes(addr));
    }

    #[test]
    fn silent_connections_do_not_hold_up_a_device_with_the_key() {
        let (listener, invitation) = listen(&["--lan".into(), "127.0.0.1".into()]).unwrap();
        let addr = listener.local_addr().unwrap();
        let phone = Invitation::parse(&invitation.code()).unwrap();
        let stranger = Invitation::new(&format!("ws://{addr}")).unwrap();
        let start = Instant::now();
        let _silent: Vec<_> = (0..2 * HANDSHAKES)
            .map(|_| TcpStream::connect(addr).unwrap())
            .collect();
        let host = thread::spawn(|| first_peer(listener, invitation, || false));
        assert!(stranger.connect().is_err());
        let mut phone = phone.connect().unwrap();
        let mut host = host.join().unwrap().unwrap();
        // A silent connection ends after five seconds.
        assert!(start.elapsed() < Duration::from_secs(4));
        assert!(closes(addr));
        phone.write_all(b"mobile\n").unwrap();
        assert_eq!(
            line(&mut BufReader::new(&mut host), 16).unwrap(),
            b"mobile\n"
        );
    }
}
