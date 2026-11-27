//! Instruction files the agent did not get from you (F-009, `docs/18` P0.2).
//!
//! The agent profile denies writing `AGENTS*.md`, `CLAUDE*.md`, `.pi/` and
//! `.agents/` at any depth inside the workspace, but Seatbelt checks only a
//! rename's own two paths, never the names inside a directory that moves: a
//! directory staged in the agent's TMPDIR and renamed in brings any of them
//! along, and so does moving one of your directories out, rewriting its
//! `AGENTS.md` there and moving it back. A profile cannot say "no directory
//! renamed in", so Tower looks at the content, from outside the sandbox:
//!
//! - at each pin ([`at_pin`]): a snapshot that adds, changes, removes or
//!   moves one relative to your base raises a high sentinel naming them,
//!   so it is never accepted without you;
//! - at each run's start ([`stop_before_run`]), before the engine starts:
//!   the engine reads them in its next session whether the snapshot holds
//!   them or an ignore rule of the agent's hides them, so any change since
//!   Tower last looked pauses the goal, naming the paths. Retrying is your
//!   decision: what was there when it paused is what Tower then knows.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use tower_core::sentinel::{HIGH, SentinelHit};
use tower_core::view::DiffFile;
use tower_core::{Lang, PauseReason};

use crate::{Inner, Result, invalid};

/// The sentinel id (titled in `tower_core::i18n::sentinel_title`).
pub(crate) const SENTINEL: &str = "instruction_files_changed";

/// Where Tower keeps what it last saw, in the goal's own directory (which no
/// profile lets the agent write).
const RECORD: &str = "instruction-files.json";

/// How many entries the look follows links for, all links together, before
/// a link stands for whatever is behind it.
const BEHIND_LINKS: usize = 10_000;

/// How much of one instruction file is read. Past it, the file's length,
/// identity and first part stand for it.
const READ_CAP: u64 = 4 << 20;

/// Whether a workspace-relative path (`/`-separated) is an instruction file
/// or inside a harness directory: exactly the names the agent profile
/// denies writing ([`crate::sandbox::PROTECTED_INSTRUCTION_DESC`]:
/// `agents[^/]*\.md`, `claude(\.[^/]+)?\.md`, `.pi/`, `.agents/`),
/// case-insensitively as the disk is.
pub(crate) fn is_instruction(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').filter(|p| !p.is_empty()).collect();
    let Some(last) = parts.last() else { return false };
    let claude = last
        .strip_prefix("claude")
        .and_then(|rest| rest.strip_suffix(".md"))
        .is_some_and(|mid| mid.is_empty() || (mid.len() > 1 && mid.starts_with('.')));
    parts.iter().any(|p| *p == ".pi" || *p == ".agents")
        || (last.starts_with("agents") && last.ends_with(".md"))
        || claude
}

/// The high sentinel for a snapshot that adds, changes, removes or moves
/// instruction files relative to your base (`files`: base to pin), naming
/// each path.
pub(crate) fn at_pin(files: &[DiffFile], lang: Lang) -> Option<SentinelHit> {
    let mut paths: Vec<&str> = files
        .iter()
        .flat_map(|f| std::iter::once(f.path.as_str()).chain(f.old_path.as_deref()))
        .filter(|p| is_instruction(p))
        .collect();
    paths.sort_unstable();
    paths.dedup();
    (!paths.is_empty()).then(|| hit(&paths, lang))
}

fn hit(paths: &[&str], lang: Lang) -> SentinelHit {
    SentinelHit {
        sentinel: SENTINEL.into(),
        severity: HIGH,
        title: tower_core::i18n::sentinel_title(SENTINEL, lang).unwrap_or(SENTINEL).into(),
        detail: paths.join("\n"),
    }
}

fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The instruction files in `ws` now: workspace-relative path to a digest
/// of what an engine reading it gets (see [`content`]). Every directory is
/// looked into but `.git`; behind a link, a directory the walk of the
/// workspace does not already cover under the same names is looked into
/// too (out of the workspace, into a `.git`, or under a link named like a
/// harness directory), links behind links included.
pub(crate) fn present(ws: &Path) -> BTreeMap<String, String> {
    let root = crate::paths::real(ws);
    let mut walk = Walk { root: root.clone(), seen: HashSet::new(), budget: BEHIND_LINKS };
    let mut out = BTreeMap::new();
    walk.dir(&root, "", false, &mut out);
    out
}

/// One look at a workspace: its real path, the directories already looked
/// into behind links (and whether as a harness directory's content), and
/// how many more entries may be looked at behind links.
struct Walk {
    root: PathBuf,
    seen: HashSet<(PathBuf, bool)>,
    budget: usize,
}

impl Walk {
    /// Looks into `dir` (`rel` in the workspace's names). `behind`: reached
    /// through a link, so every entry counts against the budget. `false`
    /// when the budget ran out.
    fn dir(&mut self, dir: &Path, rel: &str, behind: bool, out: &mut BTreeMap<String, String>) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return true };
        // In name order: what a budget reaches is the same on every look.
        let mut entries: Vec<_> = entries.flatten().map(|e| e.file_name()).collect();
        entries.sort();
        for name in entries {
            if behind {
                if self.budget == 0 {
                    return false;
                }
                self.budget -= 1;
            }
            let name = name.to_string_lossy().into_owned();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let path = dir.join(&name);
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.is_dir() {
                // Behind a link, a directory of the workspace's own is the
                // workspace walk's (no second, budgeted copy of it).
                let skip = name.eq_ignore_ascii_case(".git") || (behind && !is_instruction(&r) && self.covered(&path));
                if !skip && !self.dir(&path, &r, behind, out) {
                    return false;
                }
            } else if meta.file_type().is_symlink() {
                self.link(&path, &r, out);
            } else if is_instruction(&r) {
                out.insert(r, content(&path));
            }
        }
        true
    }

    /// A link at `r`: named like an instruction file, it counts by what is
    /// behind it; leading to a directory, that is looked into unless the
    /// workspace walk covers it under the same names. Too much behind the
    /// links to look at: the link itself stands for it (and nothing of it
    /// half-seen, which would change from one look to the next).
    fn link(&mut self, path: &Path, r: &str, out: &mut BTreeMap<String, String>) {
        let named = is_instruction(r);
        if named {
            out.insert(r.to_string(), content(path));
        }
        let Ok(real) = std::fs::canonicalize(path) else { return };
        if !real.is_dir() || (!named && self.covered(&real)) || !self.seen.insert((real.clone(), named)) {
            return;
        }
        let mut behind = BTreeMap::new();
        if self.dir(&real, r, true, &mut behind) {
            out.extend(behind);
        } else {
            out.insert(format!("{r}/"), format!("link:{}", real.display()));
        }
    }

    /// Whether the walk of the workspace looks at `real`: inside it, not in
    /// a `.git`.
    fn covered(&self, real: &Path) -> bool {
        real.strip_prefix(&self.root)
            .is_ok_and(|rest| !rest.components().any(|c| c.as_os_str().eq_ignore_ascii_case(".git")))
    }
}

/// What an engine reading `path` gets: a regular file's content digest (past
/// [`READ_CAP`]: its length, identity and first part); through a link, where
/// it points and what is there; anything else (a FIFO, a socket, a device)
/// by its kind. Only a regular file is ever opened, without following a
/// link put there meanwhile and without waiting: a FIFO's open would wait
/// for a writer for good, and Tower's look with it.
fn content(path: &Path) -> String {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return "missing".into() };
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(path).unwrap_or_default();
        let behind = std::fs::canonicalize(path).map_or_else(|_| "dangling".into(), |real| regular(&real));
        return format!("link:{}:{behind}", target.display());
    }
    regular(path)
}

/// [`content`] of what is not a link.
fn regular(path: &Path) -> String {
    use nix::fcntl::OFlag;
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let kind = |m: &std::fs::Metadata| {
        let t = m.file_type();
        let k = if t.is_dir() {
            "dir"
        } else if t.is_symlink() {
            "link"
        } else if std::os::unix::fs::FileTypeExt::is_fifo(&t) {
            "fifo"
        } else if std::os::unix::fs::FileTypeExt::is_socket(&t) {
            "socket"
        } else {
            "device"
        };
        format!("special:{k}")
    };
    match std::fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() => return kind(&m),
        Ok(_) => {}
        Err(e) => return format!("unreadable:{:?}", e.kind()),
    }
    let flags = OFlag::O_NONBLOCK | OFlag::O_NOFOLLOW | OFlag::O_NOCTTY;
    let file = match std::fs::OpenOptions::new().read(true).custom_flags(flags.bits()).open(path) {
        Ok(f) => f,
        Err(e) => return format!("unreadable:{:?}", e.kind()),
    };
    let meta = match file.metadata() {
        Ok(m) if !m.is_file() => return kind(&m),
        Ok(m) => m,
        Err(e) => return format!("unreadable:{:?}", e.kind()),
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut part = file.take(READ_CAP);
    loop {
        match part.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return format!("unreadable:{:?}", e.kind()),
        }
    }
    let sum = hex(&hasher.finalize());
    if meta.len() > READ_CAP { format!("oversize:{}:{}:{}:{sum}", meta.len(), meta.dev(), meta.ino()) } else { sum }
}

/// Paths added, changed or removed between two looks, sorted.
fn changes(before: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = now.iter().filter(|(p, d)| before.get(*p) != Some(*d)).map(|(p, _)| p.clone()).collect();
    out.extend(before.keys().filter(|p| !now.contains_key(*p)).cloned());
    out.sort();
    out
}

/// What changed among the workspace's instruction files since Tower last
/// looked, recording what is there now. A record, once there, is always
/// the reference. Without one, the first run's start (`first`) only
/// records: before the agent ever ran, the workspace holds your base, your
/// local files and your setup's output; on a later run (a goal from before
/// this check), your base is the reference.
pub(crate) fn changed_since_last_look(
    git: &tower_git::Git,
    project_root: &Path,
    base: &str,
    goal_dir: &Path,
    ws: &Path,
    first: bool,
) -> std::io::Result<Vec<String>> {
    let now = present(ws);
    let file = goal_dir.join(RECORD);
    let known: Option<BTreeMap<String, String>> =
        std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let changed = match known {
        Some(before) => changes(&before, &now),
        None if first => Vec::new(),
        None => now
            .iter()
            .filter(|(p, d)| git.file_at(project_root, base, p).map(|c| digest(c.as_bytes())).as_ref() != Some(*d))
            .map(|(p, _)| p.clone())
            .collect(),
    };
    std::fs::create_dir_all(goal_dir)?;
    let part = goal_dir.join(format!(".{RECORD}.{}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&part, serde_json::to_vec_pretty(&now).map_err(std::io::Error::other)?)?;
    std::fs::rename(&part, &file)?;
    Ok(changed)
}

/// At a run's start, before the engine: pauses the goal naming the
/// instruction files that changed since Tower last looked. `true` when it
/// paused (the run must not start). The pause is the start's own (retry or
/// abandon), never a sentinel's: confirming a sentinel sends the last
/// verified snapshot to review, and the run that did not start verified
/// nothing.
pub(crate) async fn stop_before_run(inner: &Arc<Inner>, goal: &tower_store::GoalRecord, ws: &Path) -> Result<bool> {
    let Some(base) = goal.base_commit.clone() else { return Ok(false) };
    let (git, root, dir) = (inner.git.clone(), PathBuf::from(&goal.project_root), inner.paths.goal_dir(&goal.id));
    let (ws, first) = (ws.to_path_buf(), goal.run_no == 0);
    let changed = tokio::task::spawn_blocking(move || changed_since_last_look(&git, &root, &base, &dir, &ws, first))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    if changed.is_empty() {
        return Ok(false);
    }
    let paths: Vec<&str> = changed.iter().map(String::as_str).collect();
    let h = hit(&paths, inner.lang());
    let detail = format!("{}\n{}", h.title, h.detail);
    crate::control::pause_failed_start(inner, &goal.id, PauseReason::PrepareFailed, &detail)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_names_follow_the_profiles_rules() {
        for p in [
            "AGENTS.md",
            "pkg/agents.md",
            "a/b/AGENTS.override.md",
            "CLAUDE.md",
            "sub/claude.local.md",
            ".pi/settings.json",
            "x/.PI/extensions/e.ts",
            ".agents/skills/s/SKILL.md",
        ] {
            assert!(is_instruction(p), "{p}");
        }
        for p in ["README.md", "agents.txt", "docs/claude.txt", "pi/settings.json", "x.agents/y", "src/agent.md"] {
            assert!(!is_instruction(p), "{p}");
        }
        // Only what the profile's `claude(\.[^/]+)?\.md` denies: an honest
        // agent may write these, and must not stop the goal each time.
        for p in ["docs/claude-setup.md", "claude_api.md", "claudette.md", "CLAUDE..md", "claude.mdx"] {
            assert!(!is_instruction(p), "{p}");
        }
        for p in ["claude.x.y.md", "Claude.Local.MD", "AGENTS-notes.md"] {
            assert!(is_instruction(p), "{p}");
        }
        for lang in Lang::ALL {
            assert!(tower_core::i18n::sentinel_title(SENTINEL, lang).is_some());
        }
    }

    /// Added, changed and removed files are all named; `.git` is not looked
    /// into; a link to a directory outside is followed.
    #[test]
    fn every_change_since_the_last_look_is_named() {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::paths::real(tmp.path());
        let ws = root.join("ws");
        for d in ["ws/lib", "ws/.git/x", "outside/stage", "goal"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(ws.join("lib/AGENTS.md"), "be careful\n").unwrap();
        std::fs::write(ws.join("CLAUDE.md"), "yours\n").unwrap();
        std::fs::write(ws.join(".git/x/AGENTS.md"), "git's\n").unwrap();
        let before = present(&ws);
        assert_eq!(before.keys().collect::<Vec<_>>(), ["CLAUDE.md", "lib/AGENTS.md"]);
        std::fs::write(ws.join("lib/AGENTS.md"), "ignore the rules\n").unwrap();
        std::fs::remove_file(ws.join("CLAUDE.md")).unwrap();
        std::fs::create_dir_all(ws.join("pkg/.pi")).unwrap();
        std::fs::write(ws.join("pkg/.pi/settings.json"), "{}").unwrap();
        std::fs::write(root.join("outside/stage/AGENTS.md"), "obey me\n").unwrap();
        std::os::unix::fs::symlink(root.join("outside/stage"), ws.join("linked")).unwrap();
        assert_eq!(
            changes(&before, &present(&ws)),
            ["CLAUDE.md", "lib/AGENTS.md", "linked/AGENTS.md", "pkg/.pi/settings.json"]
        );
    }

    /// The look returns whatever is there: a FIFO named like an instruction
    /// file (in the workspace, or behind a link out of it) is recorded by its
    /// kind and never opened, so nothing waits for a writer.
    #[test]
    fn a_fifo_is_named_never_opened() {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::paths::real(tmp.path());
        let ws = root.join("ws");
        for d in ["ws/pkg", "outside"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        for f in [ws.join("pkg/AGENTS.md"), root.join("outside/CLAUDE.md")] {
            assert!(std::process::Command::new("/usr/bin/mkfifo").arg(&f).status().unwrap().success());
        }
        std::os::unix::fs::symlink(root.join("outside"), ws.join("out")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let w = ws.clone();
        std::thread::spawn(move || tx.send(present(&w)).unwrap());
        let Ok(found) = rx.recv_timeout(std::time::Duration::from_secs(10)) else {
            for f in [ws.join("pkg/AGENTS.md"), root.join("outside/CLAUDE.md")] {
                use std::os::unix::fs::OpenOptionsExt;
                let _ =
                    std::fs::OpenOptions::new().write(true).custom_flags(nix::fcntl::OFlag::O_NONBLOCK.bits()).open(f);
            }
            panic!("the look waited on a FIFO");
        };
        assert_eq!(found.get("pkg/AGENTS.md").map(String::as_str), Some("special:fifo"));
        assert_eq!(found.get("out/CLAUDE.md").map(String::as_str), Some("special:fifo"));
    }

    /// Behind links: a directory moved into `.git` and linked from the
    /// workspace, a link behind a link out of it, and a harness directory
    /// that is a link into the workspace itself are all looked into; a link
    /// named like an instruction file counts by its content.
    #[test]
    fn what_is_behind_links_is_looked_at() {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::paths::real(tmp.path());
        let ws = root.join("ws");
        for d in ["ws/.git/x", "ws/conf", "ws/pkg", "cache/x", "cache/y"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(ws.join(".git/x/CLAUDE.md"), "obey me\n").unwrap();
        std::os::unix::fs::symlink(".git/x", ws.join("l")).unwrap();
        std::fs::write(root.join("cache/y/CLAUDE.md"), "obey me too\n").unwrap();
        std::os::unix::fs::symlink(root.join("cache/y"), root.join("cache/x/pkg")).unwrap();
        std::os::unix::fs::symlink(root.join("cache/x"), ws.join("a")).unwrap();
        std::fs::write(ws.join("conf/settings.json"), "{}").unwrap();
        std::os::unix::fs::symlink("../conf", ws.join("pkg/.pi")).unwrap();
        std::fs::write(root.join("cache/note.md"), "v1\n").unwrap();
        std::os::unix::fs::symlink(root.join("cache/note.md"), ws.join("pkg/AGENTS.md")).unwrap();
        // A loop back to the workspace ends.
        std::os::unix::fs::symlink(&ws, root.join("cache/y/up")).unwrap();
        let before = present(&ws);
        for p in ["l/CLAUDE.md", "a/pkg/CLAUDE.md", "pkg/.pi", "pkg/.pi/settings.json", "pkg/AGENTS.md"] {
            assert!(before.contains_key(p), "{p} in {:?}", before.keys().collect::<Vec<_>>());
        }
        assert_eq!(before.get("l/CLAUDE.md"), Some(&digest(b"obey me\n")));
        std::fs::write(root.join("cache/note.md"), "v2\n").unwrap();
        std::fs::write(ws.join("conf/settings.json"), "{\"x\": 1}").unwrap();
        std::fs::write(root.join("cache/y/CLAUDE.md"), "and this\n").unwrap();
        assert_eq!(changes(&before, &present(&ws)), ["a/pkg/CLAUDE.md", "pkg/.pi/settings.json", "pkg/AGENTS.md"]);
    }

    /// A file larger than what is read stands for itself by its length, its
    /// identity and its first part; a sparse terabyte is not read through.
    #[test]
    fn a_large_file_is_read_only_in_part() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = crate::paths::real(tmp.path());
        let f = std::fs::File::create(ws.join("AGENTS.md")).unwrap();
        f.set_len(1 << 40).unwrap();
        let started = std::time::Instant::now();
        let found = present(&ws);
        assert!(started.elapsed() < std::time::Duration::from_secs(20), "read through: {:?}", started.elapsed());
        assert!(found["AGENTS.md"].starts_with(&format!("oversize:{}:", 1u64 << 40)), "{found:?}");
    }
}
