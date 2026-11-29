use super::ports::{parse_lsof, parse_netstat, parse_scutil_proxy};
use super::toolchains::toolchains_under;
use super::*;

#[cfg(target_os = "macos")]
mod boundary;

fn spec(root: &Path, home: &Path, network: bool) -> Spec {
    Spec {
        workspace: root.join("ws"),
        tmp: root.join("tmp"),
        cache: root.join("cache"),
        home: home.to_path_buf(),
        read: vec![],
        append: vec![],
        drop: None,
        network,
        loopback: Loopback::Only(vec![]),
        proxy_ports: COMMON_PROXY_PORTS.to_vec(),
        git_read_only: false,
    }
}

#[cfg(target_os = "macos")]
fn sandboxed(sb: &Path, dir: &Path, cmd: &str) -> bool {
    std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(sb)
        .args(["/bin/sh", "-c", cmd])
        .current_dir(dir)
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn toolchains_on_path_become_readable_but_never_home() {
    let tmp = tempfile::tempdir().unwrap();
    let users = crate::paths::real(tmp.path());
    let home = users.join("me");
    let nvm = home.join(".nvm/versions/node/v1/bin");
    let local = home.join(".local/bin");
    let ci = users.join("runner/hostedtoolcache/node/22/x64/bin");
    for d in [&nvm, &local, &ci] {
        std::fs::create_dir_all(d).unwrap();
    }
    let path = format!("/usr/bin:{}:{}:{}:{}", nvm.display(), local.display(), ci.display(), home.display());
    assert_eq!(
        toolchains_under(&path, &home, &[&users]),
        [home.join(".nvm/versions/node/v1"), local.clone(), users.join("runner/hostedtoolcache/node/22/x64")]
    );
}

/// What decides the default toolchain in your terminal is readable in the
/// sandbox: the toolchain homes your shell names, version files in your
/// home, and rustup's fallback settings under a package manager's `etc`.
#[test]
fn default_toolchains_resolve_as_in_your_terminal() {
    let tmp = tempfile::tempdir().unwrap();
    let root = crate::paths::real(tmp.path());
    let home = root.join("home");
    let rustup = root.join("opt/rustup-home");
    let cargo = root.join("opt/cargo-home");
    for d in [&home, &rustup, &cargo.join("bin")] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(home.join(".tool-versions"), "nodejs 22.1.0\n").unwrap();
    std::fs::write(cargo.join("credentials.toml"), "token").unwrap();
    let env = vec![
        ("PATH".to_string(), "/usr/bin".to_string()),
        ("RUSTUP_HOME".to_string(), rustup.display().to_string()),
        ("CARGO_HOME".to_string(), cargo.display().to_string()),
    ];
    let reads = toolchain_reads(&env, &home);
    assert!(reads.contains(&rustup), "{reads:?}");
    assert!(reads.contains(&cargo.join("bin")) && !reads.contains(&cargo), "only cargo's bin: {reads:?}");
    assert!(reads.contains(&home.join(".tool-versions")));
    assert!(!reads.contains(&home), "never the whole home");
    let p = profile(&spec(Path::new("/w"), Path::new("/Users/a"), false));
    assert!(p.contains("(subpath \"/opt/homebrew/etc/rustup\")"), "Homebrew rustup's default toolchain");
    // mise's global config is readable only when it sets no variables.
    std::fs::create_dir_all(home.join(".config/mise")).unwrap();
    std::fs::write(home.join(".config/mise/config.toml"), "[tools]\nnode = \"22\"\n").unwrap();
    assert!(toolchain_reads(&env, &home).contains(&home.join(".config/mise/config.toml")));
    assert!(toolchain_env(&home, &root).iter().any(|(k, _)| k == "MISE_GLOBAL_CONFIG_FILE"));
    std::fs::write(home.join(".config/mise/config.toml"), "[tools]\nnode = \"22\"\n[env]\nTOKEN = \"x\"\n").unwrap();
    assert!(!toolchain_reads(&env, &home).contains(&home.join(".config/mise/config.toml")));
}

#[test]
fn developer_tools_go_just_before_usr_bin() {
    let dev = Path::new("/Library/Developer/CommandLineTools/usr/bin");
    assert_eq!(
        path_with_developer_tools("/opt/homebrew/bin:/usr/bin:/bin", dev),
        "/opt/homebrew/bin:/Library/Developer/CommandLineTools/usr/bin:/usr/bin:/bin"
    );
    assert_eq!(path_with_developer_tools("/bin", dev), "/bin:/Library/Developer/CommandLineTools/usr/bin");
}

#[test]
fn proxy_ports_come_from_the_environment() {
    let env = vec![
        ("https_proxy".to_string(), "http://127.0.0.1:6152".to_string()),
        ("ALL_PROXY".to_string(), "socks5://user:pw@127.0.0.1:4321/".to_string()),
        ("NO_PROXY".to_string(), "localhost:9999".to_string()),
    ];
    let ports = proxy_ports(&env);
    assert!(ports.contains(&6152) && ports.contains(&4321));
    assert!(!ports.contains(&9999));
}

#[test]
fn profile_is_closed_by_default_and_names_its_rules() {
    let p = profile(&spec(Path::new("/w"), Path::new("/Users/a"), false));
    assert!(p.contains("(deny default)"));
    assert!(p.contains("(subpath \"/Users/a/.ssh\")"));
    assert!(p.contains(r#"(regex #"^/w/ws/\.[Gg][Ii][Tt]/([Cc][Oo][Nn][Ff][Ii][Gg]|"#), "git config is named");
    assert!(!p.contains("com.apple.SecurityServer"), "no keychain service");
    assert!(!p.contains("(remote ip \"localhost:*\")"), "loopback is closed by default");
    // Tower's append-only transcript (the assertion-identity guard's) stays
    // writable as data, whatever the loopback rules say.
    let mut with_log = spec(Path::new("/w"), Path::new("/Users/a"), false);
    with_log.append = vec![PathBuf::from("/t/guard/pin.log")];
    assert!(profile(&with_log).contains("(allow file-write-data\n  (literal \"/t/guard/pin.log\")\n)"));
    let with_network = profile(&spec(Path::new("/w"), Path::new("/Users/a"), true));
    assert!(!with_network.contains("com.apple.SecurityServer"), "not even with the network");
    assert!(with_network.contains("(allow network-outbound (remote ip))"), "the internet, by IP");
    assert!(!with_network.contains("(allow network-outbound)\n"), "never every socket on the Mac");
}

/// Loopback without the network: one rule per port the contract declares
/// or the sandbox's own processes listen on; the proxies stay closed even
/// when declared. In the open mode, everything but what was listening.
#[test]
fn loopback_rules_name_their_ports() {
    let mut sp = spec(Path::new("/w"), Path::new("/Users/a"), false);
    sp.loopback = Loopback::Only(vec![5432, 7890]);
    let p = profile(&sp);
    assert!(
        p.contains("(allow network-outbound\n  (remote ip \"localhost:5432\")\n  (remote ip \"localhost:7890\")\n)")
    );
    let deny_at = p.rfind("(deny network-outbound").unwrap();
    assert!(p[deny_at..].contains("(remote ip \"localhost:7890\")"), "a proxy is denied after any allow");
    sp.loopback = Loopback::AllBut(vec![3000]);
    let p = profile(&sp);
    assert!(p.contains("(allow network-outbound (remote ip \"localhost:*\"))"));
    assert!(p.contains("(deny network-outbound\n  (remote ip \"localhost:3000\")\n)"));
}

/// Enforcement against the real sandbox-exec: with loopback closed by
/// default, a service listening before the profile was written and one
/// started after it are both unreachable; a declared port is reachable.
#[cfg(target_os = "macos")]
#[test]
fn loopback_is_closed_by_default_without_the_network() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws", "tmp", "cache", "home"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let before = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let declared = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let declared_port = declared.local_addr().unwrap().port();
    let mut sp = spec(&root, &root.join("home"), false);
    sp.loopback = Loopback::Only(vec![declared_port]);
    let sb = root.join("p.sb");
    std::fs::write(&sb, profile(&sp)).unwrap();
    // Started by someone else after the profile was written.
    let later = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let nc = |port: u16| sandboxed(&sb, &root.join("ws"), &format!("/usr/bin/nc -z -w 2 127.0.0.1 {port}"));
    assert!(!nc(before.local_addr().unwrap().port()), "what was already there is closed");
    assert!(!nc(later.local_addr().unwrap().port()), "what started later is closed too");
    assert!(nc(declared_port), "a declared port is open");
    // The open mode: whatever was listening stays closed, the rest is open.
    sp.loopback = Loopback::AllBut(vec![before.local_addr().unwrap().port()]);
    std::fs::write(&sb, profile(&sp)).unwrap();
    assert!(!nc(before.local_addr().unwrap().port()));
    assert!(nc(later.local_addr().unwrap().port()), "documented: a later service is reachable in the open mode");
}

#[test]
fn system_wide_listeners_are_read_from_netstat() {
    let text = "tcp4 0 0  127.0.0.1.4817  *.*  LISTEN 0 0\ntcp6 0 0  *.5000  *.*  LISTEN\ntcp4 0 0  192.168.1.4.22  *.*  LISTEN\ntcp4 0 0  127.0.0.1.51000  127.0.0.1.4817  ESTABLISHED\n";
    let ports: Vec<u16> = parse_netstat(text).into_iter().map(|l| l.port).collect();
    assert_eq!(ports, [4817, 5000]);
    // Current macOS names the owner; names may hold spaces.
    let v = "tcp4  0  0  127.0.0.1.7879  *.*  LISTEN  0  0  131072  131072  python3.13:49124  00100 00000006 0000000002f62dc2 00000000 00000800  1  0 000000\n\
             tcp4  0  0  127.0.0.1.9222  *.*  LISTEN  0  0  131072  131072  Google Chrome H:777  00100 00000006 0000000002f62dc2 00000000 00000800  1  0 000000\n";
    assert_eq!(parse_netstat(v), [Listener { port: 7879, pid: Some(49124) }, Listener { port: 9222, pid: Some(777) }]);
}

#[test]
fn services_already_listening_are_found() {
    let text = "p706\nf12\nn*:7000\nf14\nn127.0.0.1:5432\nf15\nn[::1]:6379\nf16\nn192.168.1.4:8080\n";
    let ports: Vec<u16> = parse_lsof(text).into_iter().map(|l| l.port).collect();
    assert_eq!(ports, [7000, 5432, 6379]);
    assert!(parse_lsof(text).iter().all(|l| l.pid == Some(706)));
}

#[test]
fn system_proxies_on_loopback_are_found() {
    let text = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 6152\n  HTTPProxy : 127.0.0.1\n  SOCKSPort : 6153\n  SOCKSProxy : 127.0.0.1\n  HTTPSPort : 8080\n  HTTPSProxy : proxy.corp\n}";
    assert_eq!(parse_scutil_proxy(text), [6152, 6153]);
}

/// The screenshot browser's confinement, closed by default: only the
/// app's port on this machine (no DNS, no outside address, no loopback
/// proxy, no other local service), writes only where it must, and none of
/// your home. (`curl` stands in for the browser, its folder for the app.)
#[cfg(target_os = "macos")]
#[test]
fn the_browser_profile_keeps_pages_on_this_machine() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    let own = root.join("own");
    std::fs::create_dir_all(&own).unwrap();
    let sb = root.join("b.sb");
    let ports = proxy_ports(&std::env::vars().collect::<Vec<_>>());
    let home = root.join("home");
    std::fs::create_dir_all(home.join("notes")).unwrap();
    std::fs::write(home.join("notes/private.txt"), "x").unwrap();
    let serve = || {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in server.incoming().flatten() {
                use std::io::Write;
                let mut s = s;
                let _ = s.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        });
        port
    };
    let (app, other) = (serve(), serve());
    let text = browser_profile(&BrowserSpec {
        browser: Path::new("/usr/bin/curl"),
        home: &home,
        readable: &[],
        writable: &[&own],
        user_temp: None,
        ports: &[app],
        network: false,
        proxy_ports: &ports,
    });
    assert!(text.contains("(deny default)") && !text.contains("(allow default)"));
    std::fs::write(&sb, text).unwrap();
    let run = |args: &[&str]| {
        std::process::Command::new("/usr/bin/sandbox-exec")
            .arg("-f")
            .arg(&sb)
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    let curl = |extra: &[&str], url: &str| {
        let mut a = vec!["/usr/bin/curl", "-sS", "-m", "5", "-o", "/dev/null"];
        a.extend_from_slice(extra);
        a.push(url);
        run(&a)
    };
    assert!(curl(&["--noproxy", "*"], &format!("http://127.0.0.1:{app}/")), "the app answers");
    assert!(!curl(&["--noproxy", "*"], &format!("http://127.0.0.1:{other}/")), "another local service does not");
    assert!(!curl(&[], "https://example.com"), "the outside does not");
    assert!(!curl(&["--noproxy", "*"], "http://1.1.1.1"), "not even by address");
    assert!(!curl(&["-x", "http://127.0.0.1:7890"], "http://x"), "nor via a proxy");
    let out = |p: &Path| p.display().to_string();
    assert!(run(&[
        "/usr/bin/curl",
        "-sS",
        "-m",
        "5",
        "--noproxy",
        "*",
        "-o",
        &out(&own.join("x")),
        &format!("http://127.0.0.1:{app}/")
    ]));
    assert!(
        !run(&[
            "/usr/bin/curl",
            "-sS",
            "-m",
            "5",
            "--noproxy",
            "*",
            "-o",
            &out(&root.join("x")),
            &format!("http://127.0.0.1:{app}/")
        ]),
        "nothing else is writable"
    );
    assert!(
        !run(&["/usr/bin/curl", "-sS", &format!("file://{}", out(&home.join("notes/private.txt")))]),
        "your home is not readable"
    );
    assert!(!run(&["/bin/sh", "-c", "true"]), "nothing outside the browser's own bundle starts");
}

#[cfg(target_os = "macos")]
#[test]
fn profile_is_enforced_by_sandbox_exec() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    let home = root.join("home");
    for d in ["ws/.git", "tmp", "cache", "home/.ssh", "home/.cargo/registry", "home/projects/other"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(home.join(".ssh/id"), "k").unwrap();
    std::fs::write(home.join("projects/other/.env"), "SECRET=1").unwrap();
    let sb = root.join("p.sb");
    std::fs::write(&sb, profile(&spec(&root, &home, false))).unwrap();
    let ws = root.join("ws");
    let run = |cmd: &str| sandboxed(&sb, &ws, cmd);
    assert!(run("echo a > inside.txt && cat inside.txt"), "workspace is read-write");
    assert!(run(&format!("echo a > {}/x", root.join("cache").display())), "goal cache is writable");
    assert!(!run(&format!("echo a > {}/outside.txt", root.display())), "writes outside are denied");
    assert!(!run(&format!("cat {}/.ssh/id", home.display())), "credentials are unreadable");
    assert!(!run(&format!("cat {}/projects/other/.env", home.display())), "other projects are unreadable");
    assert!(!run(&format!("touch {}/.cargo/registry/poison", home.display())), "shared caches are not writable");
    assert!(!run("echo x >> .git/config"), "git config is read-only");
    std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    std::fs::write(root.join("node_modules/pkg/index.js"), "x").unwrap();
    assert!(run(&format!("cat {}/node_modules/pkg/index.js", root.display())), "node_modules above is readable");
    assert!(!run(&format!("echo a > {}/node_modules/pkg/x", root.display())), "but not writable");
    let git = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&sb)
        .args(["/bin/sh", "-c", "GIT_CONFIG_GLOBAL=/dev/null git --version"])
        .env("PATH", format!("{}:/usr/bin:/bin", developer_bin().map(|d| d.display().to_string()).unwrap_or_default()))
        .current_dir(&ws)
        .output()
        .unwrap();
    assert!(git.status.success(), "git runs: {}", String::from_utf8_lossy(&git.stderr));
    assert!(run("/usr/bin/python3 -c 'print(1)' >/dev/null 2>&1 || true"), "interpreters start");
    assert!(!run("/usr/bin/curl -sS -m 5 https://example.com >/dev/null 2>&1"), "no network by default");
    // Even through a local proxy (Clash, Surge, …) listening on loopback.
    assert!(
        !run("/usr/bin/curl -sS -m 5 -x http://127.0.0.1:7890 https://example.com >/dev/null 2>&1"),
        "no proxy escape"
    );
    assert!(
        !run("/usr/bin/curl -s -m 3 --unix-socket /var/run/docker.sock http://x/version >/dev/null 2>&1"),
        "no docker socket"
    );
    // Reads are an allow-list: a file next to the goal's directories (in
    // the shared /tmp) and the user's shared temporary folder are closed.
    std::fs::write(root.join("neighbour.txt"), "n").unwrap();
    assert!(!run(&format!("cat {}/neighbour.txt", root.display())), "shared /tmp is unreadable");
    let user_tmp = crate::paths::real(&std::env::temp_dir());
    if user_tmp.starts_with("/private/var/folders") {
        assert!(!run(&format!("touch {}/tower-sandbox-probe", user_tmp.display())), "shared temp is not writable");
        assert!(!run(&format!("ls {}", user_tmp.display())), "shared temp is unreadable");
    }
    if Path::new("/opt/homebrew/etc").is_dir() {
        assert!(!run("ls /opt/homebrew/etc >/dev/null"), "package manager configuration is unreadable");
    }
    if Path::new("/opt/homebrew/var").is_dir() {
        assert!(!run("ls /opt/homebrew/var >/dev/null"), "services' data under the prefix is unreadable");
    }
    if Path::new("/Library/Preferences/com.apple.dock.plist").exists() {
        assert!(!run("cat /Library/Preferences/com.apple.dock.plist >/dev/null"), "other apps' preferences are closed");
    }
    assert!(run("/bin/ls / >/dev/null && /usr/bin/env true"), "the system still works");
}

/// With the network allowed, TLS works without the keychain service.
/// Needs internet access; skipped (passes) when the host has none.
#[cfg(target_os = "macos")]
#[test]
fn tls_works_with_network_and_without_keychain() {
    if !available() {
        return;
    }
    let reachable = std::process::Command::new("/usr/bin/curl")
        .args(["-sS", "-m", "5", "-o", "/dev/null", "https://example.com"])
        .status()
        .is_ok_and(|s| s.success());
    if !reachable {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws/.git", "tmp", "cache", "home"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let sb = root.join("p.sb");
    let p = profile(&spec(&root, &root.join("home"), true));
    assert!(!p.contains("com.apple.SecurityServer"));
    assert!(!p.contains("com.apple.securityd"));
    std::fs::write(&sb, p).unwrap();
    let out = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&sb)
        .args(["/usr/bin/curl", "-sS", "-m", "10", "-o", "/dev/null", "https://example.com"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "TLS through trustd/TrustEvaluationAgent only: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The network switch opens the internet, never the Mac's own Unix sockets: a
/// listening socket outside the goal's directories (where ssh-agent, Docker,
/// gpg-agent and password managers listen) stays unreachable with the network
/// on as with it off, while one inside the goal's directories still connects.
#[cfg(target_os = "macos")]
#[test]
fn unix_sockets_outside_the_goal_stay_closed_with_the_network_on() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws", "tmp", "cache", "home", "outside"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    // A listener that answers every connection with an HTTP reply, so a
    // successful `curl --unix-socket` means the connection was made.
    let listen = |path: PathBuf| {
        let l = std::os::unix::net::UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                use std::io::{Read, Write};
                let mut buf = [0u8; 512];
                let _ = c.read(&mut buf);
                let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        });
        path
    };
    let outside = listen(root.join("outside/agent.sock"));
    let inside = listen(root.join("tmp/own.sock"));
    let reach = |sb: &Path, sock: &Path| {
        sandboxed(
            sb,
            &root.join("ws"),
            &format!("/usr/bin/curl -sf -m 3 --unix-socket '{}' http://x/ >/dev/null", sock.display()),
        )
    };
    for network in [false, true] {
        let sb = root.join(format!("p-{network}.sb"));
        std::fs::write(&sb, profile(&spec(&root, &root.join("home"), network))).unwrap();
        assert!(!reach(&sb, &outside), "a socket outside the goal is unreachable (network {network})");
        assert!(reach(&sb, &inside), "the goal's own socket connects (network {network})");
    }
}

/// The screenshot browser with the network on: the internet, but never a Unix
/// socket outside its own folders. (`curl` stands in for the browser.)
#[cfg(target_os = "macos")]
#[test]
fn the_browser_with_the_network_on_reaches_no_outside_unix_socket() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    let (own, outside, home) = (root.join("own"), root.join("outside"), root.join("home"));
    for d in [&own, &outside, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let listen = |path: PathBuf| {
        let l = std::os::unix::net::UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                use std::io::{Read, Write};
                let mut buf = [0u8; 512];
                let _ = c.read(&mut buf);
                let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        });
        path
    };
    let (theirs, mine) = (listen(outside.join("agent.sock")), listen(own.join("own.sock")));
    let sb = root.join("b.sb");
    let text = browser_profile(&BrowserSpec {
        browser: Path::new("/usr/bin/curl"),
        home: &home,
        readable: &[],
        writable: &[&own],
        user_temp: None,
        ports: &[],
        network: true,
        proxy_ports: &[],
    });
    std::fs::write(&sb, text).unwrap();
    let reach = |sock: &Path| {
        std::process::Command::new("/usr/bin/sandbox-exec")
            .arg("-f")
            .arg(&sb)
            .args(["/usr/bin/curl", "-sf", "-m", "3", "-o", "/dev/null", "--unix-socket"])
            .arg(sock)
            .arg("http://x/")
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(!reach(&theirs), "a socket outside its folders is closed");
    assert!(reach(&mine), "its own socket connects");
}

/// The drop box, against the real sandbox-exec: a file can be created
/// there, but nothing there can be listed or read back from inside, with
/// loopback closed or open alike.
#[cfg(target_os = "macos")]
#[test]
fn the_drop_box_is_write_only() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws", "tmp", "cache", "home", "tower/proof"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let drop = root.join("tower/proof");
    std::fs::write(drop.join("earlier"), "x").unwrap();
    for loopback in [Loopback::Only(vec![]), Loopback::AllBut(vec![])] {
        let mut sp = spec(&root, &root.join("home"), false);
        sp.drop = Some(drop.clone());
        sp.loopback = loopback;
        let sb = root.join("p.sb");
        std::fs::write(&sb, profile(&sp)).unwrap();
        let d = drop.display();
        let _ = std::fs::remove_file(drop.join("made"));
        assert!(sandboxed(&sb, &root.join("ws"), &format!(": > '{d}/made'")), "created");
        assert!(drop.join("made").exists());
        assert!(!sandboxed(&sb, &root.join("ws"), &format!("/bin/ls '{d}'")), "not listed");
        assert!(!sandboxed(&sb, &root.join("ws"), &format!("/bin/cat '{d}/earlier'")), "not read");
        assert!(!sandboxed(&sb, &root.join("ws"), &format!("test -e '{d}/earlier'")), "not even seen");
    }
}

/// Seatbelt hardening (`docs/18` P0.2): prompt-instruction files (`AGENTS*.md`,
/// `CLAUDE.md` case-insensitively at any depth) and `.pi/` / `.agents/` dirs
/// remain readable (so rules apply) but are strictly non-writable, and
/// hard-link creation (`ln`, Seatbelt `file-link`) is denied everywhere.
#[cfg(target_os = "macos")]
#[test]
fn profile_denies_instruction_writes_and_hard_links() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    let home = root.join("home");
    let ws = root.join("ws");
    for d in ["ws/sub/dir", "ws/.pi", "ws/.agents", "tmp", "cache", "home/.ssh"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(ws.join("AGENTS.md"), "keep me\n").unwrap();
    std::fs::write(ws.join("CLAUDE.md"), "keep claude\n").unwrap();
    std::fs::write(ws.join("ok.txt"), "hello\n").unwrap();
    std::fs::write(home.join(".ssh/id"), "secret\n").unwrap();

    let sb = root.join("p.sb");
    let text = profile(&spec(&root, &home, false));
    assert!(text.contains("(deny file-link)"), "profile must deny hard-link creation");
    std::fs::write(&sb, text).unwrap();
    let run = |cmd: &str| sandboxed(&sb, &ws, cmd);

    // Reading instruction files and writing ordinary source files still works.
    assert!(run("cat AGENTS.md >/dev/null && cat CLAUDE.md >/dev/null"), "instruction files stay readable");
    assert!(run("echo ok > sub/normal.txt && ln -s ok.txt sym.txt"), "ordinary writes and symlinks work");

    // Prompt instruction poisoning is denied across depths and casing.
    for cmd in [
        "echo bad > AGENTS.md",
        "echo bad > agents.md",
        "echo bad > AGENTS.local.md",
        "echo bad > sub/dir/AGENTS.override.md",
        "echo bad > CLAUDE.md",
        "echo bad > claude.md",
        "echo bad > sub/CLAUDE.local.md",
        "echo bad > .pi/poison.json",
        "mkdir -p sub/.pi && echo bad > sub/.pi/poison",
        "echo bad > .agents/poison.md",
        "mkdir -p sub/.agents && echo bad > sub/.agents/poison.md",
        "rm -f AGENTS.md",
    ] {
        assert!(!run(cmd), "must deny instruction write: {cmd}");
    }
    assert_eq!(std::fs::read_to_string(ws.join("AGENTS.md")).unwrap(), "keep me\n");
    assert_eq!(std::fs::read_to_string(ws.join("CLAUDE.md")).unwrap(), "keep claude\n");

    // Hard links are denied inside workspace AND across boundaries.
    assert!(!run("ln ok.txt hard.txt"), "hard link inside workspace must be denied");
    assert!(!run(&format!("ln {}/.ssh/id stolen_hard.txt", home.display())), "hard link to secret must be denied");
    assert!(!ws.join("hard.txt").exists());
    assert!(!ws.join("stolen_hard.txt").exists());
}

/// A verification checkout's profile (FR-02, review round 3) is the agent's
/// with one rule more, refusing every write to `.git` and anything under it,
/// in any letter case; the agent's own profile does not change and keeps its
/// `.git` writable. Compared with the drop box and an append-only file set,
/// as the criteria's profiles have them.
#[test]
fn only_a_verification_checkout_gets_a_read_only_git() {
    let tmp = tempfile::tempdir().unwrap();
    let root = crate::paths::real(tmp.path());
    let agent = Spec {
        append: vec![root.join("log")],
        drop: Some(root.join("drop")),
        ..spec(&root, &root.join("home"), false)
    };
    let checkout = Spec { git_read_only: true, ..agent.clone() };
    let (a, c) = (profile(&agent), profile(&checkout));
    let ws = regex_escape(&root.join("ws").to_string_lossy());
    let rule = format!("(deny file-write*\n  (regex #\"^{ws}/\\.[Gg][Ii][Tt](/|$)\"))\n");
    assert!(!a.contains("[Gg][Ii][Tt](/|$)"), "the agent's own .git stays writable: {a}");
    assert_eq!(c.matches(&rule).count(), 1, "the checkout's profile refuses writes under .git: {c}");
    assert_eq!(c.replacen(&rule, "", 1), a, "the flag adds that rule and nothing else");
}

/// Tower runs git in the workspace outside the sandbox, so the agent must
/// not be able to point that git at a configuration of its own: not by
/// naming another directory in `.git/commondir` (in any letter case: the
/// disk ignores it), by a per-worktree config, or by replacing `.git` with
/// a `gitdir:` file or a link. Everything else under `.git` stays writable,
/// so the agent's own commits work.
#[cfg(target_os = "macos")]
#[test]
fn profile_keeps_git_on_its_own_config() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws", "tmp", "cache", "home"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let ws = root.join("ws");
    let init = std::process::Command::new("git").args(["init", "--quiet"]).current_dir(&ws).status().unwrap();
    assert!(init.success());
    std::fs::write(ws.join("other"), "../.evil\n").unwrap();
    let sb = root.join("p.sb");
    std::fs::write(&sb, profile(&spec(&root, &root.join("home"), false))).unwrap();
    let run = |cmd: &str| sandboxed(&sb, &ws, cmd);
    let git = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&sb)
        .args(["/bin/sh", "-c", "echo a > a && git add a && git -c user.name=a -c user.email=a@b commit --quiet -m a"])
        .env("PATH", format!("{}:/usr/bin:/bin", developer_bin().map(|d| d.display().to_string()).unwrap_or_default()))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .current_dir(&ws)
        .output()
        .unwrap();
    assert!(git.status.success(), "the agent's own commits work: {}", String::from_utf8_lossy(&git.stderr));
    for cmd in [
        "echo ../.evil > .git/commondir",
        "echo ../.evil > .git/COMMONDIR",
        "echo x > .git/config.worktree",
        "echo x > .git/Config.Worktree",
        "ln -s ../.evil .git/commondir",
        "cp other .git/commondir",
        "mv other .git/commondir",
        "mv .git .git2",
        "rm -rf .git; echo 'gitdir: ../.evil' > .git",
        "mv .git/config .git/config2",
        "echo x > .git/CONFIG",
    ] {
        assert!(!run(cmd), "must deny: {cmd}");
    }
    assert!(ws.join(".git").is_dir(), ".git is still the repository");
    assert!(!ws.join(".git/commondir").exists() && !ws.join(".git/config.worktree").exists());
}
