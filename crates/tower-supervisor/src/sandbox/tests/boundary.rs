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

/// The directories the profile opens to the agent (its workspace, TMPDIR and
/// cache) stay where Tower put them: `(subpath d)` covers `d` itself, so
/// without a rule of its own the agent could move one away and put a
/// directory it staged — with its own `.git/config`, which Tower's git then
/// runs outside the sandbox — or a link in its place. A link would be worse:
/// Tower writes the next profile from the real path (`paths::real`), so the
/// link's target, anywhere in your home, would become writable. Only the
/// directory node is fixed: everything inside it, and the node's own
/// metadata, stay the agent's.
#[cfg(target_os = "macos")]
#[test]
fn the_agents_own_directories_stay_where_tower_put_them() {
    if !available() {
        return;
    }
    let (_tmp, sb, ws) = git_workspace();
    let root = ws.parent().unwrap().to_path_buf();
    let elsewhere = root.join("home/elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let config = std::fs::read(ws.join(".git/config")).unwrap();
    let path = tool_path();
    let run = |cmd: &str| {
        let cmd = cmd
            .replace("$WS", &ws.display().to_string())
            .replace("$T", &root.join("tmp").display().to_string())
            .replace("$C", &root.join("cache").display().to_string())
            .replace("$ELSEWHERE", &elsewhere.display().to_string());
        run_with(&sb, &root.join("tmp"), &cmd, &path)
    };
    // `renamex_np(…, RENAME_SWAP)`: both names stay, their directories trade places.
    let swap = "python3 -c 'import ctypes, sys; l = ctypes.CDLL(None); \
                sys.exit(0 if l.renamex_np(sys.argv[1].encode(), sys.argv[2].encode(), 2) == 0 else 1)'";
    let (ok, out) =
        run("mkdir -p $T/stage/.git && printf '[filter \"x\"]\\n\\tclean = touch MARKER\\n' > $T/stage/.git/config");
    assert!(ok, "staging in TMPDIR works: {out}");
    for cmd in [
        "mv $WS $T/old && mv $T/stage $WS".to_string(),
        "mv $WS $T/old".to_string(),
        format!("{swap} $T/stage $WS"),
        "mv $T $WS/t0 && ln -s $ELSEWHERE $T".to_string(),
        "mv $T $WS/t0".to_string(),
        "mv $C $WS/c0 && ln -s $ELSEWHERE $C".to_string(),
        "mv $C $WS/c0".to_string(),
        format!("mkdir -p $WS/cstage && {swap} $WS/cstage $C"),
        "rm -rf $C/* && rmdir $C".to_string(),
        // rename(2) onto the emptied cache replaces it (mv would move into it).
        "mkdir -p $WS/st && python3 -c 'import os, sys; os.rename(sys.argv[1], sys.argv[2])' $WS/st $C".to_string(),
    ] {
        let (ok, out) = run(&cmd);
        assert!(!ok, "must deny: {cmd}: {out}");
    }
    for d in [&ws, &root.join("tmp"), &root.join("cache")] {
        let meta = std::fs::symlink_metadata(d).unwrap();
        assert!(meta.is_dir(), "{} is still a directory, not a link", d.display());
    }
    assert_eq!(std::fs::read(ws.join(".git/config")).unwrap(), config, "the workspace's git config is Tower's");
    // Everything inside, and the directories' own metadata, stay the agent's.
    let (ok, out) = run("touch $WS $T $C && chmod 755 $WS $T $C && mkdir $WS/a && mv $WS/a $WS/b && rm -r $WS/b && \
                         echo x > $T/f && mv $T/f $T/g && rm $T/g && mkdir -p $C/npm/x && mv $C/npm $C/npm2 && \
                         rm -r $C/npm2 && rm -rf $T/stage");
    assert!(ok, "the agent still works inside its directories: {out}");
}

/// The directories that hold what Tower's git must not read from the agent
/// cannot be replaced by ones staged in TMPDIR (a rename is checked only at
/// its own two paths, never at the names inside what moves): `refs` with a
/// `replace/` inside, `info` with `attributes`, `objects/info` with
/// `alternates`, `objects` with both. Each in a fresh repository, so one
/// that got through cannot hide the next.
#[cfg(target_os = "macos")]
#[test]
fn the_directories_holding_gits_metadata_cannot_be_replaced() {
    if !available() {
        return;
    }
    for (what, cmd) in [
        (
            "refs",
            "mkdir -p $T/r/replace && cp -R .git/refs/. $T/r/ && echo $PARENT > $T/r/replace/$HEAD && \
             mv .git/refs .git/r0 && mv $T/r .git/refs",
        ),
        ("info", "mkdir -p $T/i && echo '* -diff' > $T/i/attributes && mv .git/info .git/i0 && mv $T/i .git/info"),
        (
            "objects/info",
            "mkdir -p $T/oi && echo /tmp/elsewhere > $T/oi/alternates && \
             mv .git/objects/info .git/objects/i0 && mv $T/oi .git/objects/info",
        ),
        (
            "objects",
            "mkdir -p $T/o && cp -R .git/objects/. $T/o/ && echo /tmp/elsewhere > $T/o/info/alternates && \
             mv .git/objects .git/o0 && mv $T/o .git/objects",
        ),
    ] {
        let (_tmp, sb, ws) = git_workspace();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=a", "-c", "user.email=a@b"])
                .args(args)
                .current_dir(&ws)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["commit", "--allow-empty", "-qm", "a"]);
        git(&["commit", "--allow-empty", "-qm", "b"]);
        let (head, parent) = (git(&["rev-parse", "HEAD"]), git(&["rev-parse", "HEAD~1"]));
        let cmd = cmd
            .replace("$T", &ws.parent().unwrap().join("tmp").display().to_string())
            .replace("$HEAD", &head)
            .replace("$PARENT", &parent);
        let (ok, out) = run_with(&sb, &ws, &cmd, &tool_path());
        assert!(!ok, "{what}: must deny: {cmd}: {out}");
        for f in ["refs/replace", "info/attributes", "objects/info/alternates"] {
            assert!(!ws.join(".git").join(f).exists(), "{what}: {f} must not exist");
        }
        assert_eq!(git(&["rev-parse", "HEAD"]), head, "{what}: the repository is as it was");
    }
}

/// The screenshot browser's profile, with `/bin/sh` standing in for the
/// browser (its folder, `/bin`, takes the app bundle's place) and a fresh
/// folder as its only writable one.
fn shell_as_browser() -> (tempfile::TempDir, PathBuf, PathBuf, String) {
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    let (own, home) = (root.join("own"), root.join("home"));
    for d in [&own, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let text = browser_profile(&BrowserSpec {
        browser: Path::new("/bin/sh"),
        home: &home,
        readable: &[],
        writable: &[&own],
        user_temp: None,
        ports: &[],
        network: false,
        proxy_ports: &[],
    });
    let sb = root.join("browser.sb");
    std::fs::write(&sb, &text).unwrap();
    (tmp, sb, own, text)
}

/// F-007 for the screenshot browser: the page is the agent's code and
/// Chromium runs with its own sandbox off, so a compromised renderer has
/// what this profile allows. A terminal it did not open (here one this test
/// opens, standing in for your Terminal tab) can be neither read nor
/// reconfigured, and the line typed into it stays for its own reader.
#[cfg(target_os = "macos")]
#[test]
fn the_screenshot_browser_cannot_read_a_foreign_tty() {
    let (_tmp, sb, own, text) = shell_as_browser();
    if !available() {
        assert!(!text.contains("(subpath \"/dev\")"), "not /dev as a whole");
        return;
    }
    // The shell starts under this profile, so a refusal below is the tty's.
    let (ok, out) = sandboxed_out(&sb, &own, "echo alive");
    assert!(ok && out.contains("alive"), "the shell runs under the browser profile: {out}");
    let (mut master, slave, tty) = own_pty();
    // What you type at a password prompt, queued before the reader starts.
    master.write_all(b"hunter2-synthetic\n").unwrap();
    let (ok, out) = sandboxed_out(&sb, &own, &format!("exec 3<'{tty}' && read -t 2 l <&3 && echo \"got=$l\""));
    assert!(!ok && !out.contains("hunter2"), "a foreign terminal must not be readable: {out}");
    assert!(out.contains("Operation not permitted"), "refused by the sandbox: {out}");
    let (ok, out) = sandboxed_out(&sb, &own, &format!("/bin/stty -f '{tty}' -echo"));
    assert!(!ok, "a foreign terminal's settings must not change: {out}");
    // The line is still there for its own reader (the test, unsandboxed).
    let mut reader = std::fs::File::from(slave);
    let mut buf = [0u8; 64];
    let n = reader.read(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"hunter2-synthetic\n", "nothing was taken from the terminal");
    assert!(!text.contains("(subpath \"/dev\")"), "not /dev as a whole");
}

/// What a browser asks of `/dev` still works under the browser profile's
/// narrowed rules: the null, zero and random devices, its own descriptors
/// and the standard streams by name, and the list of names. Only `/bin`
/// tools and the shell's builtins: the profile runs nothing else.
#[cfg(target_os = "macos")]
#[test]
fn the_screenshot_browser_still_reads_the_dev_nodes_it_needs() {
    if !available() {
        return;
    }
    let (_tmp, sb, own, _) = shell_as_browser();
    for cmd in [
        "/bin/dd if=/dev/urandom of=/dev/null bs=16 count=1",
        "/bin/dd if=/dev/random of=/dev/null bs=16 count=1",
        "/bin/dd if=/dev/zero of=/dev/null bs=16 count=1",
        "/bin/cat /dev/null",
        "echo x > /dev/null",
        "echo x > /dev/stderr",
        "echo x > /dev/stdout",
        "echo x | /bin/cat /dev/stdin",
        "/bin/ls /dev/fd >/dev/null",
        "/bin/ls /dev >/dev/null",
    ] {
        let (ok, out) = sandboxed_out(&sb, &own, cmd);
        assert!(ok, "{cmd}: {out}");
    }
}

/// FR-02, review round 3: under a verification checkout's profile (here with
/// the drop box and an append-only file set, as the criteria's have them)
/// nothing under `.git` can be created, written, renamed, removed or have its
/// mode or times changed, in any letter case, and `.git` itself cannot be
/// moved or removed; git still reads there and the rest of the checkout stays
/// writable. The same writes the agent's own commits need are refused.
#[cfg(target_os = "macos")]
#[test]
fn a_verification_checkouts_git_is_read_only() {
    if !available() {
        return;
    }
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = crate::paths::real(tmp.path());
    for d in ["ws/src", "tmp", "cache", "home", "drop"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("log"), "").unwrap();
    let ws = root.join("ws");
    let host_git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&ws)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    host_git(&["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(ws.join("src/a.txt"), "a\n").unwrap();
    host_git(&["add", "."]);
    host_git(&["-c", "user.name=a", "-c", "user.email=a@b", "commit", "--quiet", "-m", "a"]);
    let before = (host_git(&["rev-parse", "HEAD"]), std::fs::read(ws.join(".git/index")).unwrap());
    let checkout = Spec {
        git_read_only: true,
        append: vec![root.join("log")],
        drop: Some(root.join("drop")),
        ..spec(&root, &root.join("home"), false)
    };
    let sb = root.join("verify.sb");
    std::fs::write(&sb, profile(&checkout)).unwrap();
    let run = |cmd: &str| {
        let out = std::process::Command::new("/usr/bin/sandbox-exec")
            .arg("-f")
            .arg(&sb)
            .args(["/bin/sh", "-c", cmd])
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", developer_bin().map(|d| d.display().to_string()).unwrap_or_default()),
            )
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(&ws)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        (
            out.status.success(),
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        )
    };
    // A file whose stat data no longer matches the index: a refresh would want to write it.
    std::fs::write(ws.join("src/a.txt"), "a\n").unwrap();
    for cmd in [
        "git status --porcelain",
        "git diff --exit-code",
        "git ls-files --error-unmatch src/a.txt",
        "git describe --dirty --always",
        "git rev-parse HEAD HEAD^{tree}",
        "echo b > src/b.txt && rm src/b.txt",
        "echo proof > ../drop/p && echo line >> ../log",
    ] {
        let (ok, out) = run(cmd);
        assert!(ok, "must work: {cmd}: {out}");
    }
    for cmd in [
        "echo x > src/a.txt && git add src/a.txt",
        "git -c user.name=a -c user.email=a@b commit --quiet --allow-empty -m x",
        "echo x >> .git/packed-refs",
        "echo x > .GIT/Packed-Refs",
        "echo x > .Git/index",
        "rm -f .git/index",
        "mkdir .git/objects/zz",
        "echo x > .git/objects/info/packs",
        "echo x > .git/refs/heads/other",
        "ln -s /tmp .git/evil",
        "touch .git/HEAD",
        "chmod 600 .git/HEAD",
        "mv src/a.txt .git/a.txt",
        "mv .git .git2",
        "rm -rf .git",
    ] {
        assert!(!run(cmd).0, "must deny: {cmd}");
    }
    assert!(ws.join(".git").is_dir() && !ws.join(".git2").exists(), ".git stays the repository");
    let index = std::fs::read(ws.join(".git/index")).unwrap();
    assert!(index == before.1, "the index is as it was");
    assert_eq!(host_git(&["rev-parse", "HEAD"]), before.0, "HEAD is as it was");
    assert!(!ws.join(".git/packed-refs").exists() && !ws.join(".git/evil").exists());
    assert_eq!(host_git(&["for-each-ref", "refs/heads"]).lines().count(), 1, "no ref was added");
}
