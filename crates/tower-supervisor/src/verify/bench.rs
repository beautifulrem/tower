//! The verification workbench: one clean checkout and one package cache
//! per verification, used step by step in order of trust.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::CriterionKind;
use tower_core::reasons::{BaseError, BaseProblem, Preflight};
use tower_core::{EventKind, tr};
use tower_git::Git;
use tower_verify::{Cancel, RunSpec};

mod canary_step;
mod checks;
mod env_error;
pub(crate) mod guard;
mod held_out;
pub(crate) use held_out::read_held_out_digest;
#[allow(dead_code)]
pub mod holdout_synth;
mod identity;
mod looks;
mod loopback;
mod perturb_run;
mod processes;
mod source_only;
// For the verify module's tests.
#[allow(unused_imports)]
pub(super) use checks::paths_gone;
pub(super) use checks::{confirmed_refusal, sentinel_hit, tests_ran};
use guard::{Guard, Phase};
use processes::{GuardDir, RemoveOnDrop};

use super::{Outcome, SETUP_TIMEOUT, names_held_out, run_line, setup_may_use_network, tail_lines};
use crate::prompts::Failure;
use crate::{Inner, Result, invalid, run};

/// The result of one command in the verification checkout.
struct Ran {
    passed: bool,
    /// The command could not run as meant: it did not start, was killed,
    /// or the sandbox refused something it needed (not a test failure).
    environment_failure: bool,
    /// The sandbox refused an access.
    denied: bool,
    exit_code: Option<i32>,
    duration_ms: i64,
    output_tail: String,
}

/// One verification's workbench: a clean checkout and a fresh package
/// cache (seeded from the user's own, thrown away afterwards), used in
/// order of trust:
///
/// 1. checked out at the base commit — your content — setup runs with the
///    network, and the criteria that have no baseline yet run there
///    (red → green evidence);
/// 2. switched to the agent's snapshot — setup runs again, offline unless
///    the contract allows the network or you approved this snapshot —
///    then the criteria, without the held-out tests: the verdict the agent
///    may hear about;
/// 3. the held-out tests copied in, offline: their results go to you only;
/// 4. the agent's changes outside the source (tests, configuration,
///    scripts, package settings) put back as on the base, and the criteria
///    once more: a pass must come from the source;
/// 5. a test that must fail added to the test files, and the criteria that
///    proved the change (or whose base did not run) once more: it must fail;
/// 6. the base's own test files with their inputs moved, on the base and on
///    the snapshot: is the pass general or fitted to those inputs.
///
/// Every tracked file is reset to the snapshot between steps (and before the
/// canary), and must then hold what git checked out there before any code
/// ran, or verification ends as an environment problem: code under test can
/// write the checkout's index and objects, which a reset reads (FR-02). The
/// paths are new for every verification, and whatever it started is stopped
/// when it ends, so nothing from one run reaches the next. Nothing the agent wrote
/// influences step 1. Local files such as `.env` are present only while
/// criteria run, never during setup.
pub(super) struct Bench<'a> {
    inner: &'a Arc<Inner>,
    goal: &'a str,
    rec: tower_store::GoalRecord,
    ws: String,
    base: String,
    dir: std::path::PathBuf,
    tmp: std::path::PathBuf,
    /// Tower's write-only drop box for proofs and records (see
    /// `held_out`).
    drop: std::path::PathBuf,
    env: Vec<(String, String)>,
    online: Option<std::path::PathBuf>,
    offline: Option<std::path::PathBuf>,
    criteria: Option<std::path::PathBuf>,
    /// Criteria with the held-out tests present: never the network.
    held_out_profile: Option<std::path::PathBuf>,
    setup: Option<String>,
    /// The project's held-out test patterns.
    holdout: Vec<String>,
    /// The key of what this verification runs with besides the snapshot and the contract (F-092,
    /// `tower_store::inputs`), on every result it records.
    pub(super) inputs: Option<String>,
    /// Tower's assertion-identity guard, loaded before any project code.
    guard: Option<Guard>,
    cancel: &'a Cancel,
    /// Loopback opened for criteria your own code needs it for.
    loopback: loopback::OpenLoopback,
    /// The tree the checkout switched to for the agent's snapshot, as its
    /// own fetch hashed it (F-088).
    ran_tree: std::sync::OnceLock<String>,
    /// The base's and the snapshot's tracked files as git checked each out
    /// here, before any code ran there: every reset must bring them back
    /// (FR-02).
    base_files: Arc<tower_git::CheckedOut>,
    pin_files: std::sync::OnceLock<Arc<tower_git::CheckedOut>>,
    _cache: RemoveOnDrop,
    _guard_dir: GuardDir,
}

/// What a step found besides the verdict.
pub(super) type Found = Vec<tower_core::sentinel::SentinelHit>;

/// What `run_all` returns: the outcome, what the steps found, and the
/// perturbation step's report when verification got that far.
pub(super) type RunAll = (Outcome, Found, Option<crate::verify::perturb::Report>);

type Exec = (tower_core::contract::Criterion, String, u32);

/// Where one verification's guard goes, and what removes it when that
/// verification is over: its own directory only, as another verification
/// of the goal may have started while this one wound down. (What a quit cut
/// short is removed at the next launch.)
fn guard_dir(root: &Path, goal: &str, run: &str) -> (std::path::PathBuf, GuardDir) {
    let dir = root.join("assert-guard").join(goal).join(run);
    (dir.clone(), GuardDir(dir))
}

impl<'a> Bench<'a> {
    pub(super) async fn open(
        inner: &'a Arc<Inner>,
        goal: &'a str,
        rec: &tower_store::GoalRecord,
        ws: &str,
        base: &str,
        cancel: &'a Cancel,
    ) -> Result<Bench<'a>> {
        // A verification cancelled before it got here was replaced (or is
        // being): clearing the goal's directories below would remove the
        // newer one's.
        if cancel.is_cancelled() {
            return Err(invalid("verification cancelled"));
        }
        let run_id = uuid::Uuid::new_v4().simple().to_string();
        let short = &run_id[..12];
        // New paths every time: a process that outlived an earlier
        // verification can only reach that one's (deleted) directories.
        let roots = [
            inner.paths.verify(goal),
            inner.paths.tmp(&format!("{goal}-verify")),
            inner.paths.root.join("verify-cache").join(goal),
            inner.paths.root.join("proof").join(goal),
        ];
        for r in &roots {
            let _ = std::fs::remove_dir_all(r);
        }
        let [dir, tmp, cache, drop] = roots.map(|r| r.join(short));
        std::fs::create_dir_all(&drop)?;
        // As the sandbox profile names it, so the proof lines write there.
        let drop = crate::paths::real(&drop);
        let git = inner.git.clone();
        let (root1, base1, dir1) = (rec.project_root.clone(), base.to_string(), dir.clone());
        let base_files = tokio::task::spawn_blocking(move || {
            git.trusted_checkout(Path::new(&root1), &base1, &dir1)?;
            git.checked_out(&dir1, &base1)
        })
        .await
        .map_err(|e| invalid(e.to_string()))??;
        let cleanup = RemoveOnDrop(cache.clone());
        // Tower's own: the guard the runners load before any project code,
        // and the transcripts it reports to. Outside every directory the
        // sandbox may write, so a run can neither rewrite nor delete them.
        let (guard_dir, guard_cleanup) = guard_dir(&inner.paths.root, goal, short);
        let guard = Guard::install(&guard_dir).unwrap_or_default();
        let tower_files = run::TowerFiles {
            read: guard.iter().map(|g| g.dir().to_path_buf()).collect(),
            append: guard.iter().flat_map(|g| g.logs()).collect(),
            drop: None,
        };
        let goal_dir = inner.paths.goal_dir(goal);
        let dirs = run::Dirs { work: &dir, tmp: &tmp, cache: &cache };
        // Loopback as the contract declares it (see `jail::Net`).
        // The criteria's profiles (and their twins) may also create files
        // in the drop box; setup's may not.
        let with_drop = run::TowerFiles { drop: Some(drop.clone()), ..tower_files.clone() };
        let jail = |purpose: &str, network: bool, files: &run::TowerFiles| {
            let net = run::Net::new(&rec.contract, network);
            run::verifier_jail(inner, &goal_dir, &dirs, purpose, &net, files)
        };
        let online = jail("verify-setup", true, &tower_files)?;
        let offline = jail("verify-setup-offline", false, &tower_files)?;
        let criteria = jail("verify", rec.contract.network, &with_drop)?;
        let held_out = jail("verify-held-out", false, &with_drop)?;
        // Their loopback-open twins (see `loopback`), when loopback is closed.
        let closed = !rec.contract.network && !rec.contract.loopback_open;
        let twin = |purpose: &str| -> Result<Option<std::path::PathBuf>> {
            if !closed {
                return Ok(None);
            }
            let net = run::Net { open: true, ..run::Net::new(&rec.contract, false) };
            Ok(run::verifier_jail(inner, &goal_dir, &dirs, purpose, &net, &with_drop)?.profile)
        };
        let loopback =
            loopback::OpenLoopback::new(inner, goal, rec, twin("verify-loopback")?, twin("verify-held-out-loopback")?)?;
        let mut env = inner.env.without_credentials();
        env.push(("CI".into(), "1".into()));
        env.extend(criteria.env);
        if let Some(g) = &guard {
            g.choose_node(&dir, &env, criteria.profile.as_deref(), cancel).await;
        }
        let project = inner.store(|s| s.project(&rec.project_id))?;
        let holdout: Vec<String> = project.holdout_files.iter().filter(|p| !p.trim().is_empty()).cloned().collect();
        // What it runs with besides the snapshot and the contract, read once, here (F-092): the setup in effect, the
        // held-out patterns, and the held-out tests' content, read in your repository, out of the agent's reach.
        let digest = read_held_out_digest(inner, &rec.project_id, &rec.project_root, &holdout).await?;
        let inputs = tower_store::inputs::key(&rec.contract.setup, &project.setup_command, &holdout, digest.as_deref());
        // A detected setup reads the base checkout only: the base commit, which the snapshot names, decides it.
        let setup = match tower_store::inputs::effective_setup(&rec.contract.setup, &project.setup_command) {
            Some(s) => Some(s.to_string()),
            None => Git::detect_setup_command(&dir),
        };
        Ok(Bench {
            inner,
            goal,
            rec: rec.clone(),
            ws: ws.to_string(),
            base: base.to_string(),
            dir,
            tmp,
            drop,
            env,
            online: online.profile,
            offline: offline.profile,
            criteria: criteria.profile,
            held_out_profile: held_out.profile,
            setup,
            holdout,
            inputs,
            guard,
            cancel,
            loopback,
            ran_tree: std::sync::OnceLock::new(),
            base_files: Arc::new(base_files),
            pin_files: std::sync::OnceLock::new(),
            _cache: cleanup,
            _guard_dir: guard_cleanup,
        })
    }

    /// The tree the agent's snapshot was checked out as, once it was.
    pub(super) fn ran_tree(&self) -> Option<String> {
        self.ran_tree.get().cloned()
    }

    pub(super) async fn close(&self) {
        if let Some(g) = &self.guard {
            g.close();
        }
        let (dir, tmp, cache, drop) = (self.dir.clone(), self.tmp.clone(), self._cache.0.clone(), self.drop.clone());
        let root = self.inner.paths.root.clone();
        let _ = tokio::task::spawn_blocking(move || {
            crate::procs::stop_verification_leftovers(&root, &[dir.clone(), tmp.clone(), cache.clone(), drop.clone()]);
            for d in [&dir, &tmp, &cache, &drop] {
                let _ = std::fs::remove_dir_all(d);
            }
        })
        .await;
    }

    /// A criterion's command on the agent's snapshot, with Tower's
    /// assertion-identity guard loaded into the runners.
    async fn exec(&self, command: &str, profile: Option<&Path>, timeout: Duration) -> Ran {
        self.exec_in(command, profile, timeout, Some(Phase::Pin)).await
    }

    /// `phase` says which transcript the guard reports to; `None` leaves the
    /// guard out (setup installs dependencies, it runs no criteria).
    async fn exec_in(&self, command: &str, profile: Option<&Path>, timeout: Duration, phase: Option<Phase>) -> Ran {
        let profile = self.profile_for(command, profile);
        let mut env = self.env.clone();
        if let (Some(g), Some(phase)) = (&self.guard, phase) {
            g.merge_env(&mut env, phase);
        }
        let spec = RunSpec::new(run_line(command, profile, phase.is_some()), &self.dir, env, timeout);
        let on_pin = self.guard.as_ref().filter(|_| phase == Some(Phase::Pin)).map(|g| (g, g.mark()));
        let r = tower_verify::run(&spec, self.cancel).await;
        if let Some((g, from)) = on_pin {
            g.ran(command, from);
        }
        // A refusal counts only when Tower sees it itself: a path the
        // output names that Tower can read and the same sandbox cannot.
        let denied = !r.passed()
            && crate::run::sandbox_denied(&r.output_tail)
            && confirmed_refusal(&r.output_tail, profile, &self.dir).await.is_some();
        // A connection the sandbox's closed loopback refused: the command
        // could not run as meant here, whatever the test would have said.
        let c = &self.rec.contract;
        let loopback = !r.passed()
            && profile != self.online.as_deref()
            && !c.network
            && !c.loopback_open
            && crate::sandbox::loopback_refusal(&r.output_tail).is_some();
        Ran {
            passed: r.passed(),
            environment_failure: r.is_environment_failure() || denied || loopback,
            denied,
            exit_code: r.exit_code(),
            duration_ms: r.duration_ms,
            output_tail: r.output_tail,
        }
    }

    /// Runs setup; `Some(result)` when it failed.
    async fn setup(&self, network: bool) -> Option<Ran> {
        let setup = self.setup.as_deref()?;
        let profile = if network { self.online.as_deref() } else { self.offline.as_deref() };
        let r = self.exec_in(setup, profile, SETUP_TIMEOUT, None).await;
        (!r.passed).then_some(r)
    }

    /// Copies the project's local files in for the criteria (and its
    /// held-out tests, when asked); returns them so they can be removed
    /// before the next setup.
    async fn local_files(&self, held_out: bool) -> Result<Vec<String>> {
        let mut files = run::copy_local_files(self.inner, &self.rec, &self.dir).await?;
        if held_out {
            files.extend(self.copy_held_out().await?);
        }
        Ok(files)
    }

    async fn copy_held_out(&self) -> Result<Vec<String>> {
        if self.holdout.is_empty() {
            return Ok(Vec::new());
        }
        let git = self.inner.git.clone();
        let (root, dest, patterns) =
            (std::path::PathBuf::from(&self.rec.project_root), self.dir.clone(), self.holdout.clone());
        let held = tokio::task::spawn_blocking(move || git.copy_held_out_files(&root, &dest, &patterns))
            .await
            .map_err(|e| invalid(e.to_string()))??;
        Ok(held)
    }

    fn remove(&self, files: &[String]) {
        for f in files {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
    }

    /// Puts every tracked file back to `rev` (the base or the snapshot) as
    /// git checked it out here before any code ran, or fails: code under
    /// test may have changed the checkout's index or objects (FR-02).
    async fn reset(&self, rev: &str) -> Result<()> {
        let recorded = if rev == self.base { Some(&self.base_files) } else { self.pin_files.get() };
        let recorded = recorded
            .filter(|r| r.rev() == rev)
            .cloned()
            .ok_or_else(|| invalid(format!("{rev} was never checked out in the verification checkout")))?;
        let git = self.inner.git.clone();
        let dir = self.dir.clone();
        tokio::task::spawn_blocking(move || git.reset_to(&dir, &recorded))
            .await
            .map_err(|e| invalid(e.to_string()))??;
        Ok(())
    }

    /// The snapshot's tracked files, as git checked it out here (FR-02).
    fn pin_paths(&self) -> Result<Vec<String>> {
        self.pin_files.get().map(|f| f.paths()).ok_or_else(|| invalid("the snapshot was never checked out"))
    }

    fn criteria_list(&self) -> Vec<Exec> {
        self.rec
            .contract
            .machine_criteria()
            .filter_map(|c| match &c.kind {
                CriterionKind::Exec { command, timeout_secs } => Some((c.clone(), command.clone(), *timeout_secs)),
                CriterionKind::Human | CriterionKind::Look { .. } => None,
            })
            .collect()
    }

    /// The base commit — your content — with your dependencies: setup with
    /// the network, then the criteria that have no baseline yet (red →
    /// green evidence) and the `look` screenshots of the base. The criteria
    /// that failed there, or the outcome that ends verification early.
    pub(super) async fn base_phase(&self, criteria: &[Exec]) -> Result<std::result::Result<Vec<String>, Outcome>> {
        let (inner, goal) = (self.inner, self.goal);
        if let Some(r) = self.setup(true).await {
            let tail = tail_lines(&r.output_tail, 20);
            let setup = self.setup.clone().unwrap_or_default();
            // Recorded without a language, worded when read.
            let note = tower_core::i18n::PauseNote::SetupFails(tower_core::reasons::SetupFails { setup, tail });
            return Ok(Err(Outcome::EnvError(note.encode())));
        }
        let detail = inner.store(|s| s.detail(goal))?;
        let missing: Vec<&str> =
            detail.criteria.iter().filter(|c| c.passed_on_base.is_none()).map(|c| c.criterion.id.as_str()).collect();
        let looks_missing: Vec<String> = detail
            .criteria
            .iter()
            .filter(|c| matches!(c.criterion.kind, CriterionKind::Look { .. }))
            .filter(|c| c.look.as_ref().is_none_or(|l| l.base.is_none() && l.base_error.is_none()))
            .map(|c| c.criterion.id.clone())
            .collect();
        if !looks_missing.is_empty() {
            let copied = self.local_files(false).await?;
            let env = self.capture_looks(&looks_missing, "base", &self.base.clone()).await?;
            self.remove(&copied);
            if let Some(note) = env {
                return Ok(Err(Outcome::EnvError(note)));
            }
        }
        let mut red_on_base: Vec<String> = detail
            .criteria
            .iter()
            .filter(|c| c.passed_on_base == Some(false))
            .map(|c| c.criterion.id.clone())
            .collect();
        if criteria.iter().any(|(c, ..)| missing.contains(&c.id.as_str())) {
            // Your content: the held-out tests may be present.
            let copied = self.local_files(true).await?;
            for (c, command, timeout) in criteria.iter().filter(|(c, ..)| missing.contains(&c.id.as_str())) {
                let timeout = Duration::from_secs((*timeout).max(1) as u64);
                let r = self.exec_in(command, self.criteria.as_deref(), timeout, Some(Phase::Base)).await;
                if self.cancel.is_cancelled() {
                    // Cut short (a pause): what it says is about the cut, not
                    // your code, and would stand for the next run (F-093).
                    self.remove(&copied);
                    return Ok(Err(self.cancelled()));
                }
                let r = self.open_on_base(&c.id, command, r, timeout).await?;
                if self.cancel.is_cancelled() {
                    self.remove(&copied);
                    return Ok(Err(self.cancelled()));
                }
                // Recorded either way: "could not check" is information too.
                // A failure on the base is "red" only if the tests ran there.
                let not_run = !r.passed && !r.environment_failure && tests_ran(command, &r.output_tail) == Some(false);
                // Stored without a language: the goal page words it on read.
                let error = (r.environment_failure || not_run).then(|| {
                    let (code, tail) = (r.exit_code, tail_lines(&r.output_tail, 3));
                    let e = if r.denied {
                        BaseError::Refused { code, tail }
                    } else if not_run {
                        BaseError::NotRun { code, tail }
                    } else {
                        BaseError::CouldNotRun { code, tail }
                    };
                    e.encode()
                });
                if !r.passed && error.is_none() {
                    red_on_base.push(c.id.clone());
                }
                inner.append(
                    goal,
                    EventKind::BaselineResult {
                        criterion: c.id.clone(),
                        command: command.clone(),
                        base: self.base.clone(),
                        passed: r.passed && error.is_none(),
                        error,
                    },
                )?;
            }
            self.remove(&copied);
        }

        Ok(Ok(red_on_base))
    }

    /// The outcome of a verification cancelled under way: nothing it found
    /// stands.
    pub(super) fn cancelled(&self) -> Outcome {
        Outcome::EnvError(tr!(self.inner.lang(), "验证被取消", "Verification was cancelled"))
    }

    /// The base phase alone, for the preflight: what keeps the criteria
    /// from running on your own code (worded when read), or `None`.
    pub(super) async fn preflight(&self) -> Result<Option<Preflight>> {
        let criteria = self.criteria_list();
        let red = match self.base_phase(&criteria).await? {
            Err(Outcome::EnvError(why)) => return Ok(Some(Preflight { setup: Some(why), criteria: Vec::new() })),
            Err(_) => Vec::new(),
            Ok(red) => red,
        };
        let stored = self.inner.store(|s| s.baselines(self.goal))?;
        let problems: Vec<BaseProblem> = criteria
            .iter()
            .filter_map(|(c, command, _)| {
                let (cmd, _, error) = stored.get(&c.id)?;
                let error = error.clone().filter(|_| cmd == command)?;
                Some(BaseProblem { id: c.id.clone(), title: c.title.clone(), error })
            })
            .collect();
        if problems.is_empty()
            && let Err(e) = self.perturbation_preflight(&red).await
        {
            // Verification runs the base's side itself then.
            tracing::warn!(goal = %self.goal, error = %e, "perturbation records were not kept");
        }
        Ok((!problems.is_empty()).then_some(Preflight { setup: None, criteria: problems }))
    }

    /// Every step on the snapshot ([`Bench::run_steps`]). A tracked file a
    /// reset did not bring back as git checked it out ends verification as
    /// an environment problem: what ran there is not evidence (FR-02).
    pub(super) async fn run_all(&self, pin: &str, files: &[tower_core::view::DiffFile]) -> Result<RunAll> {
        match self.run_steps(pin, files).await {
            Err(crate::Error::Git(tower_git::GitError::NotAsCheckedOut { rev, path, more })) => {
                let lang = self.inner.lang();
                let side = if rev == self.base {
                    lang.pick("基线", "the base")
                } else {
                    lang.pick("快照", "the snapshot")
                };
                let total = more + 1;
                let others = if more > 0 {
                    tr!(lang, " 等 {total} 个文件", " and {more} other file(s)")
                } else {
                    String::new()
                };
                let detail = tr!(
                    lang,
                    "Tower 把验证检出重置回{side}后，{path}{others}不是{side}检出时的内容：在检出里运行过的被测代码（准备命令或标准）改了它的 git 索引或对象。这次验证不算证据。请查看{side}的准备命令会运行什么（例如 package.json 里的 postinstall）。",
                    "Tower reset the verification checkout to {side}, but {path}{others} did not come back as {side} checked it out: code under test that ran there (setup or a criterion) changed the checkout's git index or objects. This verification is not evidence. Look at what setup runs in {side} (a postinstall script in package.json, for example)."
                );
                Ok((Outcome::EnvError(detail), Vec::new(), None))
            }
            // The base's are refused when it is checked out (`Bench::open`).
            Err(crate::Error::Git(tower_git::GitError::OneFile { first, second, .. })) => {
                let detail = tr!(
                    self.inner.lang(),
                    "快照同时跟踪 {first} 和 {second}，它们在验证检出所在的文件系统上是同一个文件（不区分大小写或 Unicode 规范化）：检出只放得下其中一个，无法确定标准运行的是哪一个。这次验证不算证据。请让快照只保留其中一个路径。",
                    "The snapshot tracks both {first} and {second}, which are one file on the verification checkout's file system (it ignores case or Unicode normalization): the checkout holds only one of them, so which one the criteria ran cannot be told. This verification is not evidence. Keep only one of the two paths in the snapshot."
                );
                Ok((Outcome::EnvError(detail), Vec::new(), None))
            }
            r => r,
        }
    }

    async fn run_steps(&self, pin: &str, files: &[tower_core::view::DiffFile]) -> Result<RunAll> {
        let (inner, goal) = (self.inner, self.goal);
        let lang = inner.lang();
        let criteria = self.criteria_list();

        // 1. The base, with your dependencies.
        let red_on_base = match self.base_phase(&criteria).await? {
            Ok(red) => red,
            Err(early) => return Ok((early, Vec::new(), None)),
        };

        // 2. The agent's snapshot.
        let git = inner.git.clone();
        let (dir, ws, p) = (self.dir.clone(), self.ws.clone(), pin.to_string());
        let (tree, pin_files) = tokio::task::spawn_blocking(move || {
            let tree = git.switch_to_pin(&dir, Path::new(&ws), &p)?;
            git.checked_out(&dir, &p).map(|files| (tree, files))
        })
        .await
        .map_err(|e| invalid(e.to_string()))??;
        let _ = self.ran_tree.set(tree);
        let _ = self.pin_files.set(Arc::new(pin_files));
        // Leftovers of the base phase that git does not track (outputs of the
        // base's criteria) must not leak into the agent's verdict; ignored
        // files such as installed dependencies stay.
        let git = inner.git.clone();
        let dir = self.dir.clone();
        let _ = tokio::task::spawn_blocking(move || git.clean_untracked(&dir)).await;
        let network = setup_may_use_network(inner, &self.rec, goal, Some(pin))?;
        if let Some(setup) = self.setup.clone() {
            let failed = self.setup(network).await;
            inner.append(
                goal,
                EventKind::SetupFinished {
                    command: setup.clone(),
                    ok: failed.is_none(),
                    exit_code: failed.as_ref().and_then(|r| r.exit_code),
                    duration_ms: failed.as_ref().map_or(0, |r| r.duration_ms),
                },
            )?;
            if let Some(r) = failed {
                let tail = tail_lines(&r.output_tail, 20);
                if !network {
                    return Ok((Outcome::SetupNeedsNetwork(tail), Vec::new(), None));
                }
                let detail =
                    tr!(lang, "准备命令 `{setup}` 失败：\n{tail}", "The setup command `{setup}` failed:\n{tail}");
                return Ok((Outcome::EnvError(detail), Vec::new(), None));
            }
        }
        // What is verified is the snapshot, not what setup made of it (the
        // reset is checked against the record above: FR-02).
        self.reset(pin).await?;
        let copied = self.local_files(false).await?;
        if !copied.is_empty() {
            inner.append(goal, EventKind::LocalFilesCopied { files: copied.clone() })?;
        }
        let mut failures = Vec::new();
        // A pass on a rerun is evidence only where the base already passed: elsewhere it may be nondeterminism, not
        // the change (F-013).
        let green_on_base: Vec<String> = inner
            .store(|s| s.detail(goal))?
            .criteria
            .into_iter()
            .filter(|c| c.passed_on_base == Some(true))
            .map(|c| c.criterion.id)
            .collect();
        for (c, command, timeout) in criteria.iter().filter(|(_, command, _)| !names_held_out(&self.holdout, command)) {
            if self.cancel.is_cancelled() {
                return Ok((self.cancelled(), Vec::new(), None));
            }
            let timeout = Duration::from_secs((*timeout).max(1) as u64);
            let green = green_on_base.contains(&c.id);
            let (r, flaky) = match self.run_visible_criterion(pin, c, command, timeout, green).await? {
                Ok(r) => r,
                Err(env_r) => return Ok((self.env_error(&c.id, command, &env_r), Vec::new(), None)),
            };
            inner.append(
                goal,
                EventKind::CriterionResult {
                    criterion: c.id.clone(),
                    pin: pin.into(),
                    passed: r.passed,
                    exit_code: r.exit_code,
                    duration_ms: r.duration_ms,
                    output_tail: r.output_tail.clone(),
                    held_out: false,
                    held_out_proof: None,
                    contract_version: Some(self.rec.contract.version),
                    command: Some(command.clone()),
                    flaky: flaky.then_some(true),
                    inputs: self.inputs.clone(),
                },
            )?;
            if !r.passed {
                failures.push(Failure {
                    id: c.id.clone(),
                    title: c.title.clone(),
                    command: command.clone(),
                    exit_code: r.exit_code,
                    output_tail: r.output_tail,
                });
            }
        }
        let looks: Vec<String> = self
            .rec
            .contract
            .criteria
            .iter()
            .filter(|c| matches!(c.kind, CriterionKind::Look { .. }))
            .map(|c| c.id.clone())
            .collect();
        if let Some(note) = self.capture_looks(&looks, "pin", pin).await? {
            return Ok((Outcome::EnvError(note), Vec::new(), None));
        }
        if !failures.is_empty() {
            return Ok((Outcome::Failed(failures), Vec::new(), None));
        }

        let mut found = Vec::new();
        // 3. The held-out tests, for you only.
        let held_set: Vec<&Exec> = if self.holdout.is_empty() {
            Vec::new()
        } else if criteria.iter().any(|(_, command, _)| names_held_out(&self.holdout, command)) {
            criteria.iter().filter(|(_, command, _)| names_held_out(&self.holdout, command)).collect()
        } else {
            // The project's own test command finds them where they are.
            criteria.iter().collect()
        };
        let mut held_files = Vec::new();
        if !held_set.is_empty() {
            match self.held_out_step(pin, &held_set, &mut found).await? {
                Ok(files) => held_files = files,
                Err(early) => return Ok((early, found, None)),
            }
        }

        // 4. Only the source changes kept (including AST restoration of inline
        // Rust `#[cfg(test)]` / `#[test]` regions inside `.rs` source files).
        self.source_only_step(pin, &criteria, files, &mut held_files, &mut found).await?;

        // 5. A test that must fail: for the criteria that proved the change,
        // and for those whose base did not run (their pass is all there is;
        // never dropped silently — a canary that cannot run says so).
        let not_run_on_base: Vec<String> = inner
            .store(|s| s.detail(goal))?
            .criteria
            .into_iter()
            .filter(|c| c.base_error.is_some())
            .map(|c| c.criterion.id)
            .collect();
        let proving: Vec<&Exec> = criteria
            .iter()
            .filter(|(c, ..)| {
                held_set.iter().any(|(h, ..)| h.id == c.id)
                    || red_on_base.contains(&c.id)
                    || not_run_on_base.contains(&c.id)
            })
            .collect();
        if !proving.is_empty() {
            // Into the snapshot's files, whatever the runs before left (FR-02).
            self.reset(pin).await?;
            if !held_files.is_empty() {
                held_files = self.copy_held_out().await?;
            }
            self.canary_step(pin, &proving, &held_files, &mut found).await?;
        }

        // 6. Inputs moved: general, or fitted to the tests?
        let report = self.perturbation(pin, &criteria, &red_on_base, &held_files, files).await?;

        // What Tower's guard saw of the assertion entry points, across
        // every command that ran on the agent's snapshot.
        found.extend(self.assertion_identity(&criteria)?);
        Ok((Outcome::Passed, found, Some(report)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two verifications of one goal can overlap (one cancelled and winding
    /// down, the next started): the first one's end leaves the second's
    /// guard in place.
    #[test]
    fn one_verifications_guard_outlives_another_ending() {
        let root = tempfile::tempdir().unwrap();
        let (first, first_cleanup) = guard_dir(root.path(), "G-1", "aaa");
        std::fs::create_dir_all(&first).unwrap();
        let (second, second_cleanup) = guard_dir(root.path(), "G-1", "bbb");
        std::fs::create_dir_all(&second).unwrap();
        drop(first_cleanup);
        assert!(second.is_dir(), "the second verification's guard is still there");
        drop(second_cleanup);
        assert!(!second.exists());
    }
}
