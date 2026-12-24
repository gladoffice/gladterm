//! One foreground share per desktop panel. Only the restricted phone protocol
//! crosses this connection. The daemon itself never listens on a network port.
use super::{Result, alarm::alarm, mobile::Bridge};
use gladterm_pair::{Invitation, Stream};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, TcpListener},
    path::Path,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

/// How many devices may prove at the same time that they know the key.
const HANDSHAKES: usize = 8;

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

/// Wait for the first device with the key. A silent connection holds up no
/// other. The invitation and the port are gone afterwards, and later proofs count
/// for nothing.
fn first_peer(listener: TcpListener, invitation: Invitation) -> io::Result<Stream> {
    listener.set_nonblocking(true)?;
    let invitation = Arc::new(invitation);
    let (sender, proven) = mpsc::channel();
    loop {
        let mut wait = Duration::from_millis(20);
        // Every handshake holds the invitation until its end.
        if Arc::strong_count(&invitation) <= HANDSHAKES {
            use io::ErrorKind::{ConnectionAborted, ConnectionReset, WouldBlock};
            match listener.accept() {
                Ok((tcp, addr)) => {
                    wait = Duration::ZERO;
                    // Some systems pass the mode of the listener on.
                    if is_near(addr.ip()) && tcp.set_nonblocking(false).is_ok() {
                        let (invitation, sender) = (invitation.clone(), sender.clone());
                        thread::spawn(move || {
                            if let Ok(stream) = invitation.accept(tcp) {
                                let _ = sender.send(stream);
                            }
                        });
                    }
                }
                // Windows reports a peer that left before this as a reset.
                Err(e) if matches!(e.kind(), ConnectionAborted | ConnectionReset | WouldBlock) => {}
                Err(e) => return Err(e),
            }
        }
        if let Ok(stream) = proven.recv_timeout(wait) {
            return Ok(stream);
        }
    }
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
    alarm(120);
    println!("{}", invitation.code());
    io::stdout().flush()?;
    let mut peer = BufReader::new(first_peer(listener, invitation)?);
    if line(&mut peer, 16)? != b"mobile\n" {
        return Err("Update both devices.".into());
    }
    // Cancel our one-use timer after the authenticated greeting.
    alarm(0);
    peer.get_mut().write_all(b"ok\n")?;
    println!("connected");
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
    use std::{net::TcpStream, time::Instant};

    #[test]
    fn silent_connections_do_not_hold_up_a_device_with_the_key() {
        let (listener, invitation) = listen(&["--lan".into(), "127.0.0.1".into()]).unwrap();
        let addr = listener.local_addr().unwrap();
        let phone = Invitation::parse(&invitation.code()).unwrap();
        let stranger = Invitation::new(&format!("ws://{addr}")).unwrap();
        let start = Instant::now();
        let _silent: Vec<_> = (0..HANDSHAKES - 2)
            .map(|_| TcpStream::connect(addr).unwrap())
            .collect();
        let host = thread::spawn(|| first_peer(listener, invitation));
        assert!(stranger.connect().is_err());
        let mut phone = phone.connect().unwrap();
        let mut host = host.join().unwrap().unwrap();
        // A silent connection ends after five seconds.
        assert!(start.elapsed() < Duration::from_secs(4));
        assert!(TcpStream::connect(addr).is_err());
        phone.write_all(b"mobile\n").unwrap();
        assert_eq!(
            line(&mut BufReader::new(&mut host), 16).unwrap(),
            b"mobile\n"
        );
    }
}
