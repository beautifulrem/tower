//! The supervisor: Tower's single writer (`docs/06` §6.2).
//!
//! It owns the store, the goal engines and the verifier, and is the only
//! place lifecycle transitions are applied. The UI talks to it through the
//! async methods on [`Supervisor`] and receives [`UiUpdate`]s through a
//! [`UiSink`].

mod acp_adapter;
mod install;
use install::{install_demo_engine, install_extension, sweep};
mod actions;
pub mod api;
mod attachments;
mod caches;
mod canary;
mod control;
mod demo;
mod desk;
mod edits;
mod environment;
pub mod fs_helper;
mod goal_contract;
mod inner;
mod instructions;
mod jail;
mod learning;
pub mod look;
mod look_cdp;
mod merge_queue;
pub mod paths;
pub mod ports_pool;
mod pr;
mod procs;
mod project_check;
pub mod prompts;
mod recovery;
mod remote;
mod run;
pub mod sandbox;
mod schedule;
mod settings_api;
pub mod shell_env;
pub mod storage;
mod summarize;
mod tree;
mod verify;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;
use tower_core::contract::{Contract, ContractIssue};
use tower_core::view::{
    EnvironmentStatus, GoalDetail, GoalSummary, InboxItem, ModelInfo, ProjectView, ReviewView, Settings, SnapshotPoint,
    TraceEntry,
};
use tower_core::{PauseReason, tr};
use tower_git::{Git, GitError};
use tower_pi::EngineError;
use tower_store::{NewGoal, NewProject, ProjectPatch, ReadPool, Store, StoreError};

pub use api::{
    Envelope, NewGoalInput, NewScheduledGoalInput, NullSink, OpenTarget, ReviewComment, Snapshot, ToastLevel, UiSink,
    UiUpdate,
};
pub(crate) use inner::Inner;
pub use paths::Paths;
use shell_env::ShellEnv;

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Git(#[from] GitError),
    #[error(transparent)]
    Engine(#[from] EngineError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Invalid(String),
    /// Another process holds the data folder's lock (F-036).
    #[error(
        "Another Tower is already using the data folder {0}: quit it first, or start this one with TOWER_HOME set to another folder"
    )]
    InUse(PathBuf),
    /// The workspace is the only copy of work you have not accepted, and you were not told: what would be lost.
    #[error("{0}")]
    Unaccepted(String),
}

impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            // Told apart by the interface, which asks with these words and calls again.
            Self::Unaccepted(lost) => s.serialize_newtype_variant("Error", 0, "unaccepted", lost),
            _ => s.serialize_str(&self.to_string()),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

fn invalid(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}

/// Lowercase hex SHA-256 of `bytes`. sha2 0.11 digests no longer implement
/// `LowerHex`, so hex is written out byte by byte.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    Sha256::digest(bytes).iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[derive(Debug, Clone)]
pub struct Config {
    pub paths: Paths,
    /// Directory containing the tower-goal extension sources to install.
    pub extension_source: PathBuf,
    /// Captured login-shell environment; `None` captures it now.
    pub env: Option<ShellEnv>,
    /// The demo engine script (`tools/demo-engine/demo_pi.py`) to install,
    /// enabling the in-app demo. `None` disables it.
    pub demo_engine: Option<PathBuf>,
}

/// Cheap to clone; all clones share one supervisor.
#[derive(Clone)]
pub struct Supervisor {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Supervisor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Supervisor").finish_non_exhaustive()
    }
}

/// How long a Tower starting waits for its data folder: an update's restart starts the new Tower a moment before the
/// old one's process has ended, and the folder is free only then (F-036).
const FOLDER_WAIT: Duration = Duration::from_secs(5);

/// Takes the data folder, waiting up to [`FOLDER_WAIT`] for a Tower that is ending; `Error::InUse` if another one
/// keeps it.
async fn take_folder(paths: &Paths) -> Result<paths::DataLock> {
    let until = std::time::Instant::now() + FOLDER_WAIT;
    loop {
        if let Some(lock) = paths.lock()? {
            return Ok(lock);
        }
        if std::time::Instant::now() >= until {
            return Err(Error::InUse(paths.root.clone()));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

impl Supervisor {
    /// Opens the store, installs the extension, recovers goals interrupted
    /// by the last exit and starts the background loops.
    pub async fn start(config: Config, sink: Arc<dyn UiSink>) -> Result<Self> {
        config.paths.ensure()?;
        // One Tower per data folder, before anything in it is touched: a second one would stop the first one's
        // agents, remove its checkouts and recover the goals it is running (F-036).
        let data_lock = take_folder(&config.paths).await?;
        install_extension(&config.extension_source, &config.paths.extension_dir())?;
        if let Some(src) = config.demo_engine.as_deref().filter(|p| p.is_file()) {
            install_demo_engine(src, &config.paths.demo_engine())?;
        }
        let env = match config.env {
            Some(e) => e,
            None => tokio::task::spawn_blocking(ShellEnv::capture).await.map_err(|e| invalid(e.to_string()))?,
        };
        let git = Git::new(env.which("git").unwrap_or_else(|| PathBuf::from("git")), env.pairs());
        let db_path = config.paths.db();
        // Whether this folder was Tower's before this start: opening the store creates the file.
        let had_store = db_path.is_file();
        let store = Store::open(&db_path)?;
        let read_pool = ReadPool::open(&db_path, 4).ok();
        config.paths.restrict_store()?;
        let inner = Arc::new_cyclic(|me| Inner {
            me: me.clone(),
            paths: config.paths,
            env,
            git,
            store: Mutex::new(store),
            read_pool,
            sink,
            rev: Mutex::default(),
            runtime: tokio::runtime::Handle::current(),
            runs: Mutex::default(),
            verifications: Mutex::default(),
            verify_again: Mutex::default(),
            quitting: std::sync::atomic::AtomicBool::default(),
            live_verifications: Mutex::default(),
            dirty: Mutex::default(),
            traces: Mutex::default(),
            models: Mutex::default(),
            keep_awake: Mutex::default(),
            remote: remote::Remote::default(),
            remote_applied: Mutex::default(),
            remote_apply: Mutex::default(),
            push_status: Mutex::default(),
            desk: Mutex::default(),
            desk_check: tokio::sync::Mutex::default(),
            counted: Default::default(),
            quiet_since: Mutex::default(),
            starting: Mutex::default(),
            data_lock,
        });
        let sup = Self { inner };
        sup.spawn_loops();
        // What a crash or a forced quit left running in any goal's sandbox
        // (before `sweep` removes the directories that identify it).
        procs::ensure_marker(&sup.inner.paths.root)?;
        let paths = sup.inner.paths.clone();
        let _ = tokio::task::spawn_blocking(move || procs::stop_all_leftovers(&paths)).await;
        sweep(&sup.inner.paths, had_store);
        if let Err(e) = sup.apply_remote() {
            tracing::warn!(error = %e, "phone page not started");
            sup.inner.emit(|| Some(UiUpdate::Toast { level: ToastLevel::Warning, text: e.to_string(), goal_id: None }));
        }
        sup.recover().await;
        sup.look_again();
        Ok(sup)
    }

    fn spawn_loops(&self) {
        // Coalescer: summaries of busy goals at most 10 times a second.
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            loop {
                tick.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                inner.flush_dirty();
            }
        });
        // The phone page follows Tailscale: started when it connects, moved
        // when its address changes, stopped (with the reason) when it goes.
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(20));
            tick.tick().await;
            loop {
                tick.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                let s = inner.settings();
                inner::quiet_digest(&inner, &s);
                if s.remote_enabled {
                    let sup = Supervisor { inner };
                    let _ = tokio::task::spawn_blocking(move || sup.apply_remote()).await;
                }
            }
        });
        // Overlap radar: which files each unfinished goal changes, so goals
        // of one project that touch the same files can say so early.
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(15));
            loop {
                tick.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                if let Err(e) = inner::refresh_touched(&inner).await {
                    tracing::warn!(error = %e, "overlap radar failed");
                }
            }
        });
        // Integration watcher: accepted goals whose branch reached the base.
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            loop {
                tick.tick().await;
                let Some(inner) = weak.upgrade() else { break };
                // Snoozed items whose time came show up again.
                inner.emit_inbox();
                merge_queue::check_all(&inner).await;
                if let Err(e) = pr::check_integrations(&inner).await {
                    tracing::warn!(error = %e, "integration check failed");
                }
            }
        });
        // Scheduled goals watcher (`docs/18` P2.2).
        schedule::spawn_scheduler(self.inner.clone());
    }

    /// Pauses every running goal so it resumes on next launch (`ADR-017`).
    pub async fn shutdown(&self) {
        // First, so no slot freed below goes to a goal that waited for one. Under the store's lock, as a run begins:
        // each has begun by now, and is paused here, or does not begin (F-052).
        let _ = self.inner.store(|_| {
            self.inner.quitting.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        });
        {
            let _remote = self.inner.remote_apply.lock().unwrap_or_else(PoisonError::into_inner);
            self.inner.remote.stop();
        }
        let runs: Vec<String> =
            self.inner.runs.lock().unwrap_or_else(PoisonError::into_inner).keys().cloned().collect();
        let note = tr!(self.inner.lang(), "Tower 退出", "Tower quit");
        for id in runs {
            let _ = run::pause(&self.inner, &id, PauseReason::AppQuit, &note).await;
        }
        {
            // Under the lock every start takes, so none is queued meanwhile: what was asked for behind the ones cut off
            // here does not start once they have wound down, and nothing asked for since the quit began starts (F-141:
            // a hand-in recorded just before it). The next start verifies what needs it.
            let mut verifications = self.inner.verifications();
            self.inner.verify_again.lock().unwrap_or_else(PoisonError::into_inner).clear();
            for (_, c) in verifications.drain() {
                c.cancel();
            }
        }
        // Nothing an agent or a verification started outlives Tower.
        let paths = self.inner.paths.clone();
        let _ = tokio::task::spawn_blocking(move || procs::stop_all_leftovers(&paths)).await;
        // Not free for another process before this one ends: what is winding down may still write (F-036).
        self.inner.data_lock.quit();
    }

    // ---- reads --------------------------------------------------------------

    /// Looks at the environment again (`Desk`).
    pub async fn environment(&self) -> Result<EnvironmentStatus> {
        environment::check(&self.inner).await
    }

    /// Everything the interface keeps. The number is read before the rest: an update sent meanwhile may be in it
    /// already, and carries the whole object, so applying it again does no harm.
    pub fn snapshot(&self) -> Result<Snapshot> {
        let rev = *self.inner.rev.lock().unwrap_or_else(PoisonError::into_inner);
        let (settings, counts) = (self.inner.settings(), self.inner.counts()?);
        let desk = self.inner.desk.lock().unwrap_or_else(PoisonError::into_inner).clone();
        self.inner.read_store(|s| {
            Ok(Snapshot {
                rev,
                goals: s.summaries()?,
                inbox: s.open_inbox_items()?,
                snoozed: s.snoozed_inbox_items()?,
                projects: s.projects()?,
                settings,
                desk,
                counts,
            })
        })
    }

    pub fn projects(&self) -> Result<Vec<ProjectView>> {
        self.inner.read_store(|s| s.projects())
    }

    pub fn goals(&self) -> Result<Vec<GoalSummary>> {
        self.inner.read_store(|s| s.summaries())
    }

    /// The goal page. Does not mark the goal viewed; call [`Self::mark_viewed`]
    /// when the human leaves the page so the next briefing starts there.
    pub fn goal(&self, id: &str) -> Result<GoalDetail> {
        let mut detail = self.inner.read_store(|s| s.detail(id))?;
        detail.branch_preview = actions::branch_name(&self.inner.read_store(|s| s.goal(id))?);
        Ok(detail)
    }

    pub fn mark_viewed(&self, id: &str) -> Result<()> {
        self.inner.store(|s| s.mark_viewed(id))?;
        self.inner.emit_goal_now(id);
        Ok(())
    }

    /// One file of a goal as it was on the base commit (`old`) or is in the
    /// reviewed snapshot, for expanding context around a hunk. Large files
    /// are refused; with `edit`, so is one that could not be written back as it was.
    pub async fn file_text(
        &self,
        id: &str,
        path: &str,
        old: bool,
        pin: Option<String>,
        edit: bool,
    ) -> Result<Option<String>> {
        let rec = self.inner.store(|s| s.goal(id))?;
        let lang = self.inner.lang();
        let (Some(ws), Some(base)) = (rec.workspace.clone(), rec.base_commit.clone()) else {
            return Err(invalid(tr!(lang, "这个目标还没有工作区", "This goal has no workspace yet")));
        };
        let rev = if old { base } else { pin.or(rec.pin).ok_or_else(|| invalid("no snapshot"))? };
        let git = self.inner.git.clone();
        let path = path.to_string();
        let text = tokio::task::spawn_blocking(move || {
            if edit {
                edits::editable_text(Path::new(&ws), &path, lang)?;
            }
            Ok::<_, Error>(git.ws_file_at(Path::new(&ws), &rev, &path))
        })
        .await
        .map_err(|e| invalid(e.to_string()))??;
        if text.as_ref().is_some_and(|t| t.len() > 2 * 1024 * 1024) {
            return Err(invalid(tr!(lang, "文件太大，无法展开", "The file is too large to expand")));
        }
        Ok(text)
    }

    /// The interface's per-goal state (viewed files, draft comments, last
    /// reviewed snapshot), as stored JSON strings by key.
    pub fn ui_state(&self, id: &str) -> Result<std::collections::BTreeMap<String, String>> {
        self.inner.read_store(|s| s.ui_state(id))
    }

    pub fn set_ui_state(&self, id: &str, key: &str, value: Option<&str>) -> Result<()> {
        self.inner.store(|s| s.set_ui_state(id, key, value))
    }

    pub fn trace(&self, id: &str, before: Option<i64>, limit: u32) -> Result<Vec<TraceEntry>> {
        self.inner.read_store(|s| s.trace(id, before, limit.min(500)))
    }

    pub fn inbox(&self) -> Result<Vec<InboxItem>> {
        self.inner.read_store(|s| s.open_inbox_items())
    }

    /// The diff for review: from the base, or from `since` (an earlier pin)
    /// to show only what changed since the human last reviewed.
    pub async fn review(&self, id: &str, since: Option<String>) -> Result<ReviewView> {
        edits::review_range(&self.inner, id, since, None).await
    }

    /// Diffs two arbitrary snapshots (`from_rev` -> `to_rev`) on a goal's timeline.
    pub async fn compare_snapshots(&self, id: &str, from_rev: &str, to_rev: &str) -> Result<ReviewView> {
        edits::review_range(&self.inner, id, Some(from_rev.into()), Some(to_rev.into())).await
    }

    /// Lists comparable snapshot points along a goal's timeline.
    pub async fn list_snapshots(&self, id: &str) -> Result<Vec<SnapshotPoint>> {
        edits::list_snapshots(&self.inner, id).await
    }

    pub async fn models(&self) -> Result<Vec<ModelInfo>> {
        actions::models(&self.inner).await
    }

    pub fn validate_contract(&self, contract: &Contract) -> Vec<ContractIssue> {
        contract.validate(self.inner.lang())
    }

    // ---- projects -----------------------------------------------------------

    /// Starts the in-app demo: creates the demo repository (once), adds it
    /// as a project and starts one goal on the demo engine. Returns the goal.
    pub async fn start_demo(&self) -> Result<GoalSummary> {
        let lang = self.inner.lang();
        if !self.inner.paths.demo_engine().is_file() {
            return Err(invalid(tr!(lang, "这个版本没有附带演示引擎", "This build does not include the demo engine")));
        }
        if self.inner.env.which("node").is_none() {
            return Err(invalid(tr!(
                lang,
                "演示项目的测试需要 Node.js，请先安装 Node",
                "The demo project's tests need Node.js; install Node first"
            )));
        }
        if !environment::usable(&self.inner, "python3") {
            return Err(invalid(tr!(
                lang,
                "演示引擎需要 python3（安装 Xcode 命令行工具即可：xcode-select --install）",
                "The demo engine needs python3 (install the Xcode command line tools: xcode-select --install)"
            )));
        }
        let dir = self.inner.paths.demo_projects().join("shop");
        let inner = self.inner.clone();
        let d = dir.clone();
        tokio::task::spawn_blocking(move || demo::ensure_repo(&inner, &d))
            .await
            .map_err(|e| invalid(e.to_string()))??;
        let root = paths::real(&dir).display().to_string();
        let project = match self.inner.store(|s| s.project_by_root(&root))? {
            Some(p) => p,
            None => {
                let p = self.add_project(&root).await?;
                project_check::spawn(self.inner.clone(), p.id.clone());
                p
            }
        };
        let (title, contract) = demo::goal(lang);
        self.create_goal(NewGoalInput { project_id: project.id, title, contract, ratify: true }).await
    }

    pub async fn add_project(&self, path: &str) -> Result<ProjectView> {
        let git = self.inner.git.clone();
        let p = PathBuf::from(path);
        let lang = self.inner.lang();
        let (root, branch) = tokio::task::spawn_blocking(move || -> Result<(PathBuf, String)> {
            let root = git
                .repo_root(&p)
                .map_err(|_| invalid(tr!(lang, "这个文件夹不是 git 仓库", "This folder is not a git repository")))?;
            let branch = match git.current_branch(&root) {
                Ok(branch) => branch,
                Err(_) if git.resolve(&root, "refs/heads/main").is_ok() => "main".into(),
                Err(_) => {
                    return Err(invalid(tr!(
                        lang,
                        "仓库现在不在任何分支上（detached HEAD），也没有 main。先检出目标要基于的分支，再添加它。",
                        "The repository is on no branch (detached HEAD) and has no main. Check out the branch goals should start from, then add it again."
                    )));
                }
            };
            git.resolve(&root, &branch)
                .map_err(|_| invalid(tr!(lang, "仓库还没有任何提交", "The repository has no commits yet")))?;
            Ok((root, branch))
        })
        .await
        .map_err(|e| invalid(e.to_string()))??;
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
        let test_command = Git::detect_test_command(&root);
        let project = self.inner.store(|s| {
            s.add_project(NewProject { name, root: root.display().to_string(), base_branch: branch, test_command })
        })?;
        self.inner.emit_projects();
        // The base check runs your setup with the network, so it waits for
        // you to ask for it (check_project); the demo asks for itself.
        Ok(project)
    }

    /// Runs the project's test command on its base branch again.
    pub fn check_project(&self, id: &str) -> Result<()> {
        self.inner.store(|s| s.project(id))?;
        project_check::spawn(self.inner.clone(), id.to_string());
        Ok(())
    }

    pub fn update_project(&self, id: &str, patch: &ProjectPatch) -> Result<ProjectView> {
        let lang = self.inner.lang();
        if patch.base_branch.trim().is_empty() {
            return Err(invalid(tr!(lang, "基线分支不能为空", "The base branch cannot be empty")));
        }
        for p in patch.local_files.iter().chain(&patch.holdout_files) {
            globset::Glob::new(p).map_err(|e| {
                invalid(tr!(lang, "无效的本地文件模式 {p}：{e}", "Invalid local file pattern {p}: {e}"))
            })?;
        }
        let p = self.inner.store(|s| s.update_project(id, patch))?;
        self.inner.emit_projects();
        Ok(p)
    }

    /// Opens or closes loopback for a project's goals (Settings). Tower
    /// opens it itself when your own tests needed it on the base.
    pub fn set_project_loopback(&self, id: &str, open: bool) -> Result<ProjectView> {
        let p = self.inner.store(|s| s.set_project_loopback_open(id, open).and_then(|_| s.project(id)))?;
        self.inner.emit_projects();
        Ok(p)
    }

    /// Removes a project whose goals have all ended, with their records and
    /// folders. The folders go off the main thread (they can be gigabytes of
    /// packages), after any verification still winding down has stopped, so
    /// nothing recreates them behind the removal.
    pub async fn remove_project(&self, id: &str) -> Result<()> {
        let (inner, project) = (self.inner.clone(), id.to_string());
        let only_copies = tokio::task::spawn_blocking(move || desk::only_copies(&inner, |g| g.project_id == project))
            .await
            .map_err(|e| invalid(e.to_string()))??;
        if !only_copies.is_empty() {
            let lang = self.inner.lang();
            let goals = only_copies.join(lang.pick("、", ", "));
            return Err(invalid(tr!(
                lang,
                "这些目标的改动没有写进任何分支，移除项目会一起删掉：{goals}。先逐个删除它们的工作区",
                "The changes of these goals are in no branch, and removing the project would delete them: {goals}. Delete their workspaces one by one first"
            )));
        }
        let goals = self.inner.store(|s| s.remove_project(id))?;
        self.inner.emit_projects();
        self.inner.recount();
        // Their records are gone, so nothing could reach or reclaim these later.
        for g in &goals {
            self.stop_verification(g).await;
            let _ = crate::ports_pool::release_for_root(&self.inner.paths.root, g);
        }
        let paths = self.inner.paths.clone();
        let _ = tokio::task::spawn_blocking(move || goals.iter().for_each(|g| storage::remove_goal(&paths, g))).await;
        Ok(())
    }

    /// Cancels a goal's verification or preflight and waits (≤10 s) until every
    /// one winding down, cancelled earlier too, has let go of the goal's folders.
    pub(crate) async fn stop_verification(&self, id: &str) {
        if let Some(c) = self.inner.verifications().get(id) {
            c.cancel();
        }
        // Nothing queued behind it starts once it has wound down (RT-13).
        self.inner.verify_again.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        for _ in 0..200 {
            let running = self.inner.verifications().contains_key(id)
                || self.inner.live_verifications.lock().unwrap_or_else(PoisonError::into_inner).contains_key(id);
            if !running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    // ---- goals --------------------------------------------------------------

    pub async fn create_goal(&self, input: NewGoalInput) -> Result<GoalSummary> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(invalid(tr!(self.inner.lang(), "标题不能为空", "The title cannot be empty")));
        }
        let mut contract = input.contract;
        contract.version = 1;
        let pasted = contract.attachments.clone();
        let rec = self.inner.store(|s| {
            s.create_goal(NewGoal { project_id: input.project_id.clone(), title: title.into(), contract })
        })?;
        self.adopt_draft_attachments(&rec.id, &pasted);
        if input.ratify {
            self.ratify(&rec.id).await?;
        }
        self.inner.emit_goal_now(&rec.id);
        self.inner.store(|s| s.summary(&rec.id))
    }

    /// The one-line quick path: intent in, ratified minimal contract out.
    pub async fn quick_goal(&self, project_id: &str, intent: &str) -> Result<GoalSummary> {
        let intent = intent.trim();
        let settings = self.inner.settings();
        if intent.is_empty() {
            return Err(invalid(tr!(
                settings.lang(),
                "写一句你想要的结果",
                "Write one sentence about the result you want"
            )));
        }
        let project = self.inner.store(|s| s.project(project_id))?;
        let mut contract = Contract::quick(intent, project.test_command.clone(), settings.lang());
        contract.model = settings.default_model.clone();
        contract.thinking = settings.default_thinking.clone();
        contract.escalation_model = settings.default_escalation_model.clone();
        contract.escalation_after_reworks = settings.default_escalation_after_reworks;
        contract.sandbox_tier = settings.default_sandbox_tier;
        let title = tower_core::text::title_from_intent(intent);
        self.create_goal(NewGoalInput { project_id: project_id.into(), title, contract, ratify: true }).await
    }

    pub async fn pause(&self, id: &str) -> Result<()> {
        let note = tr!(self.inner.lang(), "你暂停了它", "You paused it");
        run::pause(&self.inner, id, PauseReason::Human, &note).await
    }

    pub async fn resume(&self, id: &str) -> Result<()> {
        run::resume(&self.inner, id).await
    }

    pub async fn abandon(&self, id: &str) -> Result<()> {
        run::abandon(&self.inner, id).await
    }

    /// Sends a steering message to a running goal. Returns Pi's disposition
    /// (the delivery receipt).
    pub async fn steer(&self, id: &str, text: &str) -> Result<String> {
        run::steer(&self.inner, id, text).await
    }

    /// Sends a steering directive either immediately (`queue = false`) or queued
    /// for the next turn/run without interrupting the active turn (`queue = true`).
    pub async fn steer_with_queue(&self, id: &str, text: &str, queue: bool) -> Result<String> {
        control::steer_with_queue(&self.inner, id, text, None, queue).await
    }

    pub async fn answer(&self, inbox_id: &str, response: &str) -> Result<()> {
        self.answer_with_note(inbox_id, response, "").await
    }

    /// Answers with an option and what you wrote beside it, for the agent. An option that does not set the agent to
    /// work is refused with a note, and the item stays open.
    pub async fn answer_with_note(&self, inbox_id: &str, response: &str, note: &str) -> Result<()> {
        actions::answer(&self.inner, inbox_id, response, note).await
    }

    /// Puts the workspace back to where run `run_no` started.
    pub async fn rollback(&self, id: &str, run_no: u32) -> Result<()> {
        edits::rollback(&self.inner, id, run_no).await
    }

    pub async fn undo_rollback(&self, id: &str) -> Result<()> {
        edits::undo_rollback(&self.inner, id).await
    }

    /// Writes one workspace file with the human's text (an edit in review).
    pub async fn write_file(&self, id: &str, path: &str, text: &str) -> Result<()> {
        edits::write_file(&self.inner, id, path, text).await
    }

    /// Undoes one hunk (0-based, as in the review's base → snapshot diff).
    pub async fn revert_hunk(&self, id: &str, path: &str, hunk: usize) -> Result<()> {
        edits::revert_hunk(&self.inner, id, path, hunk).await
    }

    /// "Remind me later": hides a Needs-You item until `until` (ms since
    /// the epoch); it comes back, and notifies again, then.
    pub fn snooze(&self, inbox_id: &str, until: Option<i64>) -> Result<()> {
        let goal = self.inner.store(|s| {
            s.snooze_inbox(inbox_id, until)?;
            Ok(s.inbox_item(inbox_id)?.goal_id)
        })?;
        self.inner.emit_goal_now(&goal);
        self.inner.emit_inbox();
        Ok(())
    }

    /// Sends the inbox again, and the goals of the items that came back from being put aside: they need you again.
    pub fn refresh_inbox(&self) {
        for item in self.inbox().unwrap_or_default().iter().filter(|i| i.snoozed_until.is_some()) {
            self.inner.emit_goal_now(&item.goal_id);
        }
        self.inner.emit_inbox();
    }

    pub async fn answer_assumption(&self, inbox_id: &str, approved: bool, note: &str) -> Result<()> {
        actions::answer_assumption(&self.inner, inbox_id, approved, note).await
    }

    pub async fn request_changes(&self, id: &str, summary: &str, comments: Vec<ReviewComment>) -> Result<()> {
        actions::request_changes(&self.inner, id, summary, comments).await
    }

    pub async fn accept(&self, id: &str) -> Result<String> {
        actions::accept(&self.inner, id).await
    }

    /// Archives a goal. Work you have not accepted is refused with what would be lost, unless `unaccepted` says you
    /// were told.
    pub async fn archive(&self, id: &str, unaccepted: bool) -> Result<()> {
        if !unaccepted && let Some(lost) = self.only_copy(id).await? {
            return Err(Error::Unaccepted(tr!(
                self.inner.lang(),
                "{lost}，清理时会被删掉",
                "{lost}; cleaning up deletes them"
            )));
        }
        control::archive(&self.inner, id, "").await
    }

    pub async fn check_integration(&self) -> Result<()> {
        pr::check_integrations(&self.inner).await
    }

    /// Deletes an ended goal's workspace, package cache, verification checkout
    /// and temporary folders. The event log, trace, Pi session and screenshots
    /// stay; nothing in the user's repository is touched. Work you have not accepted is refused with what would be
    /// lost, unless `unaccepted` says you were told.
    pub async fn remove_workspace(&self, id: &str, unaccepted: bool) -> Result<()> {
        let rec = self.inner.store(|s| s.goal(id))?;
        if !rec.state.is_terminal() {
            return Err(invalid(tr!(
                self.inner.lang(),
                "只有已归档或已放弃的目标可以删除工作区",
                "Only an archived or abandoned goal's workspace can be removed"
            )));
        }
        if !unaccepted && let Some(lost) = self.only_copy(id).await? {
            return Err(Error::Unaccepted(tr!(
                self.inner.lang(),
                "{lost}，删掉就找不回来",
                "{lost}; deleted, they cannot be brought back"
            )));
        }
        self.reclaim(id).await.map(drop)
    }

    /// Pushes an accepted goal's branch to `origin`, optionally opening a pull
    /// request with the GitHub CLI. Returns the PR URL when one was opened.
    pub async fn push(&self, id: &str, open_pr: bool) -> Result<Option<String>> {
        pr::push(&self.inner, id, open_pr).await
    }

    pub async fn review_claim(&self, id: &str, claim_id: &str, approved: bool, note: &str) -> Result<()> {
        actions::review_claim(&self.inner, id, claim_id, approved, note).await
    }

    fn no_workspace(&self) -> Error {
        invalid(tr!(self.inner.lang(), "这个目标还没有工作区", "This goal has no workspace yet"))
    }
}

/// Whether notifications and pushes wait now: quiet for a while, or inside
/// the daily quiet hours.
pub fn is_quiet(settings: &Settings) -> bool {
    settings.quiet_until.is_some_and(|t| t > tower_store::system_now())
        || settings.quiet_hours.is_some_and(|q| inner::local_minute().is_some_and(|m| q.contains(m)))
}
