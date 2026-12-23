//! The set-up the flow tests share: a repository, and a supervisor over an engine of the test's choice.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tower_core::view::Settings;
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, Paths, Supervisor, UiSink};

/// Runs git without this machine's own configuration, and returns what it printed.
pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A folder of the test's own, with its path as the system resolves it (macOS links `/tmp` and `/var`).
pub(crate) fn temp_root() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    (tmp, root)
}

/// The repository `root/repo`, holding a README and `files` in one commit on `main`. A file of the same name replaces
/// the README.
pub(crate) fn new_repo(root: &Path, files: &[(&str, &str)]) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    for (path, text) in files {
        let p = repo.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    repo
}

/// Tower's data in `root/tower` and a home in `root/home`, with this process's PATH; `env` adds to that or replaces it.
pub(crate) fn config(root: &Path, env: &[(&str, &str)]) -> Config {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let path = std::env::var("PATH").unwrap();
    let base = [("PATH", path.as_str()), ("HOME", home.to_str().unwrap())];
    let env = base.iter().chain(env).map(|(k, v)| (k.to_string(), v.to_string()));
    Config {
        paths: Paths::new(root.join("tower")),
        extension_source: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
        env: Some(ShellEnv::from_pairs(env)),
        demo_engine: None,
    }
}

/// Starts a supervisor on [`config`] whose engine is `pi`: the name of a script in `tests/fixtures`, or the full path
/// of one the test wrote. In English, so the flows do not depend on the machine's language.
pub(crate) async fn start(root: &Path, pi: &str, env: &[(&str, &str)], sink: Arc<dyn UiSink>) -> Supervisor {
    let sup = Supervisor::start(config(root, env), sink).await.unwrap();
    let pi = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(pi);
    let settings = Settings { pi_path: pi.display().to_string(), language: "en".into(), ..sup.settings() };
    sup.save_settings(settings).unwrap();
    sup
}
