//! The agent's own loopback ports against the real sandbox-exec (macOS):
//! opened over TCP only, so a UDP service of yours on the same number is not
//! the agent's (F-008, review). Passes trivially without the OS sandbox.

use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tower_supervisor::sandbox::{COMMON_PROXY_PORTS, Loopback, Spec, available, developer_bin, profile};

/// A UDP socket of yours that answers every datagram with `yours` until the
/// returned flag is set.
fn udp_service(socket: UdpSocket) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    socket.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        while !flag.load(Ordering::Relaxed) {
            if let Ok((_, from)) = socket.recv_from(&mut buf) {
                let _ = socket.send_to(b"yours", from);
            }
        }
    });
    stop
}

fn sandboxed(sb: &Path, dir: &Path, cmd: &str) -> (bool, String) {
    let path = format!("{}:/usr/bin:/bin", developer_bin().map(|d| d.display().to_string()).unwrap_or_default());
    let out = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(sb)
        .args(["/bin/sh", "-c", cmd])
        .current_dir(dir)
        .env("PATH", path)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Asks the UDP service on 127.0.0.1:`port`; succeeds when it answers `yours`.
fn ask_udp(port: u16) -> String {
    format!(
        "/usr/bin/perl -e 'use IO::Socket::INET; my $s = IO::Socket::INET->new(PeerAddr => \"127.0.0.1\", \
         PeerPort => $ARGV[0], Proto => \"udp\") or die \"socket: $!\"; $s->send(\"q\") or die \"send: $!\"; \
         my $r = \"\"; eval {{ local $SIG{{ALRM}} = sub {{ die }}; alarm 2; $s->recv($r, 100); alarm 0; }}; \
         exit($r eq \"yours\" ? 0 : 1)' {port}"
    )
}

/// The agent's own ports (its block, its listeners) are reached over TCP
/// only: a datagram to the same number — your UDP service's — is refused,
/// while the agent's own server answers. A port the contract declares is
/// open to both.
#[test]
fn the_agents_own_ports_are_reached_over_tcp_only() {
    if !available() {
        return;
    }
    let (own, yours, port) = (0..20)
        .find_map(|_| {
            let t = TcpListener::bind("127.0.0.1:0").ok()?;
            let p = t.local_addr().ok()?.port();
            Some((t, UdpSocket::bind(("127.0.0.1", p)).ok()?, p))
        })
        .expect("a port free over TCP and UDP");
    let declared = UdpSocket::bind("127.0.0.1:0").unwrap();
    let declared_port = declared.local_addr().unwrap().port();
    let stops = [udp_service(yours), udp_service(declared)];
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root: PathBuf = std::fs::canonicalize(tmp.path()).unwrap();
    for d in ["ws", "tmp", "cache", "home"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let spec = Spec {
        workspace: root.join("ws"),
        tmp: root.join("tmp"),
        cache: root.join("cache"),
        home: root.join("home"),
        read: vec![],
        append: vec![],
        drop: None,
        network: false,
        loopback: Loopback::Agent { ports: vec![declared_port], tcp: vec![port] },
        proxy_ports: COMMON_PROXY_PORTS.to_vec(),
        git_read_only: false,
    };
    let text = profile(&spec);
    assert!(text.contains(&format!("(remote tcp \"localhost:{port}\")")), "the agent's own port, over TCP");
    assert!(!text.contains(&format!("(remote ip \"localhost:{port}\")")), "and no other protocol");
    let sb = root.join("agent.sb");
    std::fs::write(&sb, text).unwrap();
    let ws = root.join("ws");
    let (ok, out) = sandboxed(&sb, &ws, &ask_udp(port));
    assert!(!ok, "your UDP service on the agent's port number stays closed: {out}");
    let (ok, out) = sandboxed(&sb, &ws, &ask_udp(declared_port));
    assert!(ok, "a declared port takes UDP: {out}");
    let (ok, out) = sandboxed(&sb, &ws, &format!("/usr/bin/nc -z -w 3 127.0.0.1 {port}"));
    assert!(ok, "the agent's own server answers over TCP: {out}");
    for s in stops {
        s.store(true, Ordering::Relaxed);
    }
    drop(own);
}
