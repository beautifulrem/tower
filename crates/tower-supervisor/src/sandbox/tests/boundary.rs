//! The agent profile's edges against the real sandbox-exec (macOS): other
//! terminals, and what ordinary tools still need from `/dev` and `.git`.

use super::*;

use std::io::{Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};

/// A pseudo-terminal this test opens for itself (never one of yours): the
/// master end, the slave end (held open, so what the master writes waits
/// in the line discipline), and the slave's path.
#[allow(unsafe_code)]
fn own_pty() -> (std::fs::File, OwnedFd, String) {
    use std::ffi::{CStr, c_char, c_int, c_void};
    unsafe extern "C" {
        fn openpty(
            master: *mut c_int,
            slave: *mut c_int,
            name: *mut c_char,
            termp: *const c_void,
            winp: *const c_void,
        ) -> c_int;
    }
    let (mut m, mut s) = (-1, -1);
    let mut name = [0 as c_char; 1024];
    // SAFETY: both fds are out-parameters; `name` has room for any path
    // (openpty copies at most a device path into it); no terminal settings.
    let rc = unsafe { openpty(&mut m, &mut s, name.as_mut_ptr(), std::ptr::null(), std::ptr::null()) };
    assert_eq!(rc, 0, "openpty");
    // SAFETY: openpty returned two fresh descriptors this function now owns;
    // `name` is NUL-terminated by openpty.
    unsafe {
        let path = CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned();
        (std::fs::File::from_raw_fd(m), OwnedFd::from_raw_fd(s), path)
    }
}

fn sandboxed_out(sb: &Path, dir: &Path, cmd: &str) -> (bool, String) {
    let out = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(sb)
        .args(["/bin/sh", "-c", cmd])
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

fn agent_profile() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws", "tmp", "cache", "home"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let sb = root.join("agent.sb");
    std::fs::write(&sb, profile(&spec(&root, &root.join("home"), false))).unwrap();
    (tmp, sb, root)
}

/// F-007: a terminal the sandbox did not open itself (here one this test
/// opens, standing in for your Terminal tab, same user, mode 0620) can be
/// neither read nor reconfigured from inside the agent's profile — not by
/// opening its device, not by `stty -f` on it. The line typed into it stays
/// there for its own reader.
#[cfg(target_os = "macos")]
#[test]
fn agent_cannot_read_a_foreign_tty() {
    if !available() {
        return;
    }
    let (_tmp, sb, root) = agent_profile();
    let (mut master, slave, tty) = own_pty();
    // What you type at a password prompt, queued before the reader starts.
    master.write_all(b"hunter2-synthetic\n").unwrap();
    let (ok, out) =
        sandboxed_out(&sb, &root.join("ws"), &format!("exec 3<'{tty}' && read -t 2 l <&3 && echo \"got=$l\""));
    assert!(!ok && !out.contains("hunter2"), "a foreign terminal must not be readable: {out}");
    let (ok, out) = sandboxed_out(&sb, &root.join("ws"), &format!("/bin/stty -f '{tty}' -echo"));
    assert!(!ok, "a foreign terminal's settings must not change: {out}");
    let (ok, out) = sandboxed_out(&sb, &root.join("ws"), "/bin/ls /dev/ttys* >/dev/null && /bin/ls -l /dev/ttys*");
    assert!(!ok || !out.contains("crw"), "foreign terminals are not even looked at: {out}");
    // The line is still there for its own reader (the test, unsandboxed).
    let mut reader = std::fs::File::from(slave);
    let mut buf = [0u8; 64];
    let n = reader.read(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"hunter2-synthetic\n", "nothing was taken from the terminal");
}

/// `PATH` for a sandboxed command: the developer tools' real binaries
/// (the `/usr/bin` shims need the shared cache the sandbox closes), then
/// the system's.
fn tool_path() -> String {
    format!("{}:/usr/bin:/bin", developer_bin().map(|d| d.display().to_string()).unwrap_or_default())
}

fn run_with(sb: &Path, dir: &Path, cmd: &str, path: &str) -> (bool, String) {
    let out = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(sb)
        .args(["/bin/bash", "-c", cmd])
        .current_dir(dir)
        .env("PATH", path)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

/// What ordinary tools need of `/dev` still works under the narrowed
/// rules: the standard streams by name, process substitution, the random
/// devices, a terminal the command opens for itself (read, write, settings,
/// its name), interpreters, and Node's test runner when Node is installed.
#[cfg(target_os = "macos")]
#[test]
fn ordinary_tools_still_get_what_they_need_from_dev() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws", "tmp", "cache", "home"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let mut sp = spec(&root, &root.join("home"), false);
    // Node from wherever it is installed (the agent's jail makes the
    // toolchains on your PATH readable the same way).
    let node = std::process::Command::new("/usr/bin/which").arg("node").output().ok().and_then(|o| {
        let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
        (o.status.success() && !p.is_empty()).then(|| std::fs::canonicalize(p).ok()).flatten()
    });
    if let Some(prefix) = node.as_ref().and_then(|n| n.parent()?.parent().map(Path::to_path_buf)) {
        sp.read.push(prefix);
    }
    let sb = root.join("agent.sb");
    std::fs::write(&sb, profile(&sp)).unwrap();
    let ws = root.join("ws");
    let path = tool_path();
    let run = |cmd: &str| run_with(&sb, &ws, cmd, &path);
    for cmd in [
        "echo x > /dev/stderr",
        "echo x > /dev/stdout",
        "echo x | cat /dev/stdin",
        "cat <(echo substituted) | grep -q substituted",
        "test \"$(head -c 16 /dev/urandom | wc -c | tr -d ' ')\" = 16",
        "test \"$(head -c 16 /dev/random | wc -c | tr -d ' ')\" = 16",
        "head -c 4 /dev/zero | od -An | grep -q 000",
        "ls /dev/fd >/dev/null",
        "python3 -c 'print(1)'",
        "perl -e 'print 1'",
    ] {
        let (ok, out) = run(cmd);
        assert!(ok, "{cmd}: {out}");
    }
    // A terminal the command opens for itself is as usable as outside.
    let pty = "import os, pty, termios\n\
               m, s = pty.openpty()\n\
               os.write(m, b'own\\n')\n\
               assert os.read(s, 8) == b'own\\n'\n\
               termios.tcsetattr(s, termios.TCSANOW, termios.tcgetattr(s))\n\
               assert os.isatty(s) and os.ttyname(s).startswith('/dev/ttys')\n\
               print('pty ok')\n";
    std::fs::write(ws.join("pty_check.py"), pty).unwrap();
    let (ok, out) = run("python3 pty_check.py");
    assert!(ok && out.contains("pty ok"), "a terminal of its own: {out}");
    if let Some(node) = node {
        std::fs::write(
            ws.join("a.test.mjs"),
            "import test from 'node:test';\nimport assert from 'node:assert';\n\
             test('adds', () => assert.equal(1 + 1, 2));\n",
        )
        .unwrap();
        let (ok, out) = run(&format!("'{}' --test a.test.mjs", node.display()));
        assert!(ok, "node --test: {out}");
    }
}

fn git_workspace() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (tmp, sb, root) = agent_profile();
    let ws = root.join("ws");
    let init = std::process::Command::new("git").args(["init", "--quiet"]).current_dir(&ws).status().unwrap();
    assert!(init.success());
    (tmp, sb, ws)
}

/// What would make the git Tower runs outside the sandbox see another tree
/// than the one on disk is closed to the agent (defence in depth beside
/// Tower's own git ignoring it): replacement objects, the repository-wide
/// attributes, grafts, alternate object stores and the shallow list.
#[cfg(target_os = "macos")]
#[test]
fn the_agent_cannot_change_what_towers_git_reads() {
    if !available() {
        return;
    }
    let (_tmp, sb, ws) = git_workspace();
    let path = tool_path();
    let run = |cmd: &str| run_with(&sb, &ws, cmd, &path);
    let (ok, out) = run("echo a > a && git add a && git -c user.name=a -c user.email=a@b commit -qm a && \
         echo b > b && git add b && git -c user.name=a -c user.email=a@b commit -qm b");
    assert!(ok, "the agent's own commits work: {out}");
    for cmd in [
        "git replace HEAD HEAD~1",
        "git update-ref refs/replace/$(git rev-parse HEAD) $(git rev-parse HEAD~1)",
        "mkdir -p .git/refs/replace/x",
        "echo '* -diff' > .git/info/attributes",
        "echo '* -diff' > .git/INFO/Attributes",
        "echo x > .git/info/grafts",
        "echo /tmp/elsewhere > .git/objects/info/alternates",
        "git rev-parse HEAD > .git/shallow",
        "mv .git/refs .git/refs2 && mkdir -p .git/refs/replace",
    ] {
        let (ok, out) = run(cmd);
        assert!(!ok, "must deny: {cmd}: {out}");
    }
    assert!(!ws.join(".git/refs/replace").exists(), "no replacement objects");
    for f in ["info/attributes", "info/grafts", "objects/info/alternates", "shallow"] {
        assert!(!ws.join(".git").join(f).exists(), "{f} must not exist");
    }
}

/// The agent's own git housekeeping still writes what it needs under
/// `.git`: many commits, `git gc`, `git repack -ad`, the commit graph and
/// the dumb-transport indexes (`objects/info/packs`, `info/refs`).
#[cfg(target_os = "macos")]
#[test]
fn the_agents_git_housekeeping_still_works() {
    if !available() {
        return;
    }
    let (_tmp, sb, ws) = git_workspace();
    let path = tool_path();
    let run = |cmd: &str| run_with(&sb, &ws, cmd, &path);
    let (ok, out) = run("for i in $(seq 1 60); do echo $i > f$i && git add f$i && \
         git -c user.name=a -c user.email=a@b commit -qm c$i || exit 1; done");
    assert!(ok, "60 commits: {out}");
    for cmd in [
        "git gc --quiet",
        "git repack -adq",
        "git gc --auto --quiet",
        "git commit-graph write --reachable",
        "git update-server-info",
        "git -c user.name=a -c user.email=a@b tag -a v1 -m v1 && git pack-refs --all",
        "test \"$(git rev-list --count HEAD)\" = 60 && git fsck --no-progress",
    ] {
        let (ok, out) = run(cmd);
        assert!(ok, "{cmd}: {out}");
    }
    for f in ["objects/info/packs", "objects/info/commit-graph", "info/refs", "packed-refs"] {
        assert!(ws.join(".git").join(f).exists(), "{f} was written");
    }
}
