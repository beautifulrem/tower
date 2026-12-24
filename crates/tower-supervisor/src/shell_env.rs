//! The environment Tower hands to child processes (`docs/05` §5.3.6).
//!
//! A desktop app launched from Finder does not inherit the user's shell
//! setup, so Tower reads the login shell's environment once and passes an
//! explicit, closed list onward. Nothing else is inherited.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Child, Command};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Variables passed to the engine. Provider credentials are included so Pi
/// can authenticate; the tower-goal extension strips them again before the
/// agent's shell sees them.
const PASS: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "TMPDIR",
    "TZ",
    "JAVA_HOME",
    "GOPATH",
    "NVM_DIR",
    "PNPM_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "VOLTA_HOME",
    // Version managers and toolchain choice, so the sandbox resolves
    // toolchains as your terminal does (see sandbox::toolchains).
    "FNM_DIR",
    "ASDF_DIR",
    "ASDF_DATA_DIR",
    "MISE_DATA_DIR",
    "PYENV_ROOT",
    "RBENV_ROOT",
    "NODENV_ROOT",
    "N_PREFIX",
    "SDKMAN_DIR",
    "GOROOT",
    "RUSTUP_TOOLCHAIN",
    "DEVELOPER_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
];

fn passes(name: &str) -> bool {
    PASS.contains(&name)
        || name.starts_with("LC_")
        || name.starts_with("PI_")
        || name.ends_with("_API_KEY")
        || name.ends_with("_BASE_URL")
        || name.starts_with("AWS_")
        || name.starts_with("GOOGLE_")
        || name.starts_with("AZURE_")
}

#[derive(Debug, Clone, Default)]
pub struct ShellEnv {
    vars: BTreeMap<String, String>,
}

impl ShellEnv {
    /// Reads the environment your terminal has: an interactive login
    /// shell's, as a new terminal window starts one (version managers such
    /// as nvm, fnm and mise are often set up in the interactive startup
    /// files only). Falls back to a non-interactive login shell, then to
    /// this process's environment, if a shell does not finish in time.
    pub fn capture() -> Self {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let from_shell = run_with_timeout(&shell, &["-l", "-i", "-c"], Duration::from_secs(8))
            .or_else(|| run_with_timeout(&shell, &["-l", "-c"], Duration::from_secs(5)));
        let raw: Vec<(String, String)> = match from_shell {
            Some(out) => parse_null_separated(&out),
            None => std::env::vars().collect(),
        };
        Self::from_pairs(raw)
    }

    pub fn from_pairs(raw: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut vars: BTreeMap<String, String> = raw.into_iter().filter(|(k, _)| passes(k)).collect();
        // Make sure common tool locations are reachable even with a thin PATH.
        let path = vars.entry("PATH".into()).or_default();
        for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
            if !path.split(':').any(|p| p == extra) {
                if !path.is_empty() {
                    path.push(':');
                }
                path.push_str(extra);
            }
        }
        Self { vars }
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.vars.get(k).map(String::as_str)
    }

    pub fn pairs(&self) -> Vec<(String, String)> {
        self.vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// The same environment without credentials, for verifier commands.
    pub fn without_credentials(&self) -> Vec<(String, String)> {
        self.vars
            .iter()
            .filter(|(k, _)| {
                !(k.ends_with("_API_KEY")
                    || k.starts_with("AWS_")
                    || k.starts_with("GOOGLE_")
                    || k.starts_with("AZURE_"))
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Finds an executable on this environment's PATH.
    pub fn which(&self, program: &str) -> Option<std::path::PathBuf> {
        if program.contains('/') {
            let p = std::path::PathBuf::from(program);
            return p.is_file().then_some(p);
        }
        self.get("PATH")?.split(':').map(|d| std::path::Path::new(d).join(program)).find(|p| p.is_file())
    }
}

/// Printed before and after the environment, so whatever the startup files print (a greeting, a prompt's escape codes)
/// is told apart from it, and Tower knows when it has all of it.
const BEGIN: &str = "__TOWER_ENV_BEGIN__";
const END: &str = "__TOWER_ENV_END__";

/// The shell stays in Tower's process group: zsh in a group of its own stops itself when Tower was started from a
/// terminal.
fn run_with_timeout(shell: &str, flags: &[&str], timeout: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(shell)
        .args(flags)
        .arg(format!("printf '\\0{BEGIN}\\0'; env -0 && printf '\\0{END}\\0'"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::sync_channel(1);
    // Read while the shell runs: one that prints more than the pipe holds waits for a reader. The thread ends when
    // the last process holding the pipe does, or at the first output nobody wants any more.
    std::thread::spawn(move || {
        let mut chunk = [0; 1 << 16];
        while let Ok(n) = stdout.read(&mut chunk)
            && n > 0
            && tx.send(chunk[..n].to_vec()).is_ok()
        {}
    });
    let deadline = Instant::now() + timeout;
    let (begin, end) = (format!("\0{BEGIN}\0"), format!("\0{END}\0"));
    let find = |out: &[u8], marker: &str| out.windows(marker.len()).position(|w| w == marker.as_bytes());
    let mut out: Vec<u8> = Vec::new();
    let env = loop {
        // Looked at before every read: output that keeps coming is there at once, whatever the time.
        let left = deadline.saturating_duration_since(Instant::now());
        let Some(chunk) = (!left.is_zero()).then(|| rx.recv_timeout(left).ok()).flatten() else {
            let _ = child.kill();
            break None;
        };
        // The marker may begin in what was read before.
        let unread = out.len().saturating_sub(end.len());
        out.extend(chunk);
        if let Some(to) = find(&out[unread..], &end).map(|at| unread + at) {
            break find(&out, &begin).map(|at| out[at + begin.len()..to].to_vec());
        }
    };
    std::thread::spawn(move || reap(child, timeout));
    env
}

/// Waits for the shell, which has its own time to run the logout files.
fn reap(mut shell: Child, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline && matches!(shell.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = shell.kill();
    let _ = shell.wait();
}

fn parse_null_separated(bytes: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(bytes)
        .split('\0')
        .filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_variables_pass() {
        let env = ShellEnv::from_pairs([
            ("PATH".into(), "/x".into()),
            ("OPENAI_API_KEY".into(), "sk".into()),
            ("SECRET_THING".into(), "s".into()),
            ("EDITOR".into(), "vim".into()),
        ]);
        assert!(env.get("OPENAI_API_KEY").is_some());
        assert!(env.get("SECRET_THING").is_none());
        assert!(env.get("EDITOR").is_none());
        assert!(env.get("PATH").unwrap().starts_with("/x:"));
        assert!(!env.without_credentials().iter().any(|(k, _)| k == "OPENAI_API_KEY"));
    }

    /// The environment is read from after the marker, whatever the shell's
    /// startup files printed first.
    #[test]
    fn the_shell_environment_is_read_after_its_startup_output() {
        let out = run_with_timeout("/bin/sh", &["-c", "echo hello;"], Duration::from_secs(5));
        // `sh -c 'echo hello;' 'printf …'`: the script is the first word only.
        assert!(out.is_none(), "no marker, no environment");
        let out = run_with_timeout("/bin/sh", &["-c"], Duration::from_secs(5)).expect("sh runs");
        let vars = parse_null_separated(&out);
        assert!(vars.iter().any(|(k, _)| k == "PATH"), "{vars:?}");
        assert!(!vars.iter().any(|(k, v)| k.contains(BEGIN) || v.contains(BEGIN)));
    }

    /// A shell that runs `startup` before the command it is given, as startup files do.
    fn shell_with_startup(dir: &std::path::Path, startup: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let shell = dir.join("shell");
        std::fs::write(&shell, format!("#!/bin/sh\n{startup}\nexec /bin/sh \"$@\"\n")).unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        shell.display().to_string()
    }

    /// More output than a pipe holds (64 KB) is read while the shell runs, so the shell does not wait for a reader
    /// until its time is up.
    #[test]
    fn output_larger_than_a_pipe_does_not_stall_the_shell() {
        let tmp = tempfile::tempdir().unwrap();
        let shell = shell_with_startup(tmp.path(), "head -c 300000 /dev/zero | tr '\\0' x\nexport LAST=read");
        let out = run_with_timeout(&shell, &["-c"], Duration::from_secs(10)).expect("read to its end");
        let vars = parse_null_separated(&out);
        assert!(vars.contains(&("LAST".into(), "read".into())), "{vars:?}");
    }

    /// A program the startup files leave running holds the shell's output open; the environment is complete without it.
    #[test]
    fn a_program_left_running_by_the_startup_files_is_not_waited_for() {
        let tmp = tempfile::tempdir().unwrap();
        let shell = shell_with_startup(tmp.path(), "sleep 20 &");
        let start = Instant::now();
        let out = run_with_timeout(&shell, &["-c"], Duration::from_secs(10)).expect("the shell itself finished");
        assert!(start.elapsed() < Duration::from_secs(10), "waited for the program: {:?}", start.elapsed());
        assert!(parse_null_separated(&out).iter().any(|(k, _)| k == "PATH"));
    }

    /// A shell that never gets to the command is given up on, not waited for.
    #[test]
    fn a_shell_that_hangs_is_given_up_on() {
        let tmp = tempfile::tempdir().unwrap();
        let shell = shell_with_startup(tmp.path(), "exec sleep 20");
        let start = Instant::now();
        assert!(run_with_timeout(&shell, &["-c"], Duration::from_millis(300)).is_none());
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    }

    /// So is one that prints without end: output that keeps coming does not put the end of its time off.
    #[test]
    fn a_shell_that_never_stops_printing_is_given_up_on() {
        let tmp = tempfile::tempdir().unwrap();
        let shell = shell_with_startup(tmp.path(), "exec perl -e 'alarm 15; print \"y\" x 60000 while 1'");
        let start = Instant::now();
        assert!(run_with_timeout(&shell, &["-c"], Duration::from_millis(300)).is_none());
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    }

    #[test]
    fn parses_env_dash_zero() {
        let v = parse_null_separated(b"A=1\0B=x=y\0");
        assert_eq!(v, vec![("A".into(), "1".into()), ("B".into(), "x=y".into())]);
    }
}
