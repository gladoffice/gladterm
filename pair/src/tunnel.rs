use super::*;
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use std::{
    io::Write,
    net::TcpListener,
    process::{Command, Stdio},
    sync::Arc,
    thread,
};

#[test]
fn pair_through_a_tls_terminating_websocket_proxy() {
    // Read both PEM blocks from the pipe to keep the temporary key off disk.
    // The LibreSSL of macOS knows neither -noenc nor "-" as a file name. Its
    // default configuration would add a second basicConstraints extension.
    // The program for Windows has no such file, but knows "-" for the key.
    let config = b"[req]\ndistinguished_name = name\nx509_extensions = host\n[name]\n[host]\n\
        subjectAltName = DNS:localhost\nbasicConstraints = critical, CA:FALSE\n";
    let file = std::env::temp_dir().join(format!("gladterm-pair-{}.cnf", std::process::id()));
    let (key, source) = if cfg!(windows) {
        std::fs::write(&file, config).unwrap();
        ("-", file.to_str().unwrap())
    } else {
        ("/dev/stdout", "/dev/stdin")
    };
    let mut openssl = Command::new("openssl")
        .args(["req", "-x509", "-nodes", "-days", "1"])
        .args(["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"])
        .args(["-subj", "/CN=localhost", "-keyout", key])
        .args(["-config", source])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // An error of the program says more than one of the pipe.
    let _ = openssl.stdin.take().unwrap().write_all(config);
    let pem = openssl.wait_with_output().unwrap();
    let _ = std::fs::remove_file(&file);
    assert!(
        pem.status.success(),
        "Cannot generate a test certificate. {}",
        String::from_utf8_lossy(&pem.stderr)
    );
    let cert = CertificateDer::from_pem_slice(&pem.stdout).unwrap();
    let key = PrivateKeyDer::from_pem_slice(&pem.stdout).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(cert.clone()).unwrap();
    let server = Arc::new(
        ServerConfig::builder_with_provider(provider().into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    );

    let edge = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = origin.local_addr().unwrap();
    let host = Invitation::new(&format!(
        "wss://localhost:{}",
        edge.local_addr().unwrap().port()
    ))
    .unwrap();
    let phone = Invitation::parse(&host.code()).unwrap();
    let proxy = thread::spawn(move || {
        let upgrade = || {
            let tcp = edge.accept().unwrap().0;
            prepare(&tcp).unwrap();
            let tls = ServerConnection::new(server.clone()).unwrap();
            tungstenite::accept(StreamOwned::new(tls, tcp)).map_err(Box::new)
        };
        // The production root store must reject the private test certificate.
        assert!(upgrade().is_err());
        let mut frontend = upgrade().unwrap();
        let tcp = TcpStream::connect(addr).unwrap();
        prepare(&tcp).unwrap();
        let (mut backend, _) = tungstenite::client(format!("ws://{addr}/"), tcp).unwrap();
        // Forward the handshake, client proof and one request and response.
        backend.send(frontend.read().unwrap()).unwrap();
        frontend.send(backend.read().unwrap()).unwrap();
        backend.send(frontend.read().unwrap()).unwrap();
        backend.send(frontend.read().unwrap()).unwrap();
        let screen = backend.read().unwrap();
        assert!(
            !screen
                .clone()
                .into_data()
                .windows(6)
                .any(|w| w == b"screen")
        );
        frontend.send(screen).unwrap();
    });
    let desktop = thread::spawn(move || {
        let mut connected = host.accept(origin.accept().unwrap().0).unwrap();
        let mut request = [0; 4];
        connected.read_exact(&mut request).unwrap();
        assert_eq!(&request, b"poll");
        connected.write_all(b"screen contents").unwrap();
    });
    assert!(phone.connect().is_err());
    let mut stream = phone.connect_with_roots(|| roots).unwrap();
    stream.write_all(b"poll").unwrap();
    let mut screen = [0; 15];
    stream.read_exact(&mut screen).unwrap();
    assert_eq!(&screen, b"screen contents");
    proxy.join().unwrap();
    desktop.join().unwrap();
}

#[test]
fn proxy_pings_do_not_replace_phone_requests() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = Invitation::new(&format!("ws://{}", listener.local_addr().unwrap())).unwrap();
    let phone = Invitation::parse(&host.code()).unwrap();
    let desktop = thread::spawn(move || {
        let mut connected = host.accept(listener.accept().unwrap().0).unwrap();
        connected.set_timeout(Duration::from_secs(1)).unwrap();
        let start = Instant::now();
        assert!(connected.read(&mut [0]).is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    });
    let mut stream = phone.connect().unwrap();
    for _ in 0..20 {
        if stream.socket.send(Message::Ping("proxy".into())).is_err() {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    desktop.join().unwrap();
}
