//! The state every part of the supervisor shares, and its write paths:
//! every change to a goal goes through here, so updates reach the interface.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use tower_core::lifecycle::Transition;
use tower_core::ops::{Counts, Desk, MergeQueueStatus, ProposalStatus};
use tower_core::reasons::PushError;
use tower_core::view::{InboxItem, InboxKind, ModelInfo, PushStatus, Settings, TraceEntry};
use tower_core::{EventKind, Lang, Mode, PauseReason, tr};
use tower_git::Git;
use tower_store::{NewInboxItem, ReadPool, Store, StoreError};
use tower_verify::Cancel;

use crate::Result;
use crate::api::{Envelope, ToastLevel, UiSink, UiUpdate};
use crate::paths::{self, Paths};
use crate::run::Run;
use crate::shell_env::ShellEnv;

/// A model query begun before a change of Pi or its extensions must not repopulate the cleared cache.
#[derive(Default)]
pub(crate) struct ModelCache {
    pub generation: u64,
    pub saved: Option<(std::time::Instant, Vec<ModelInfo>)>,
}

pub(crate) struct Inner {
    /// Itself, for a thread that may outlive the call that starts it.
    pub(crate) me: Weak<Inner>,
    pub paths: Paths,
    pub env: ShellEnv,
    pub git: Git,
    pub(crate) store: Mutex<Store>,
    /// Concurrent read-only WAL connection pool so read-heavy UI/remote queries
    /// never wait behind single-writer event appends (`docs/18` P1.3).
    pub(crate) read_pool: Option<ReadPool>,
    pub sink: Arc<dyn UiSink>,
    /// The number of the latest update sent to the interface.
    pub(crate) rev: Mutex<u64>,
    /// Where Tower's background work runs. What a caller without a runtime can reach (the desktop app's main thread:
    /// saving settings, checking a project) starts its work here, never on the caller's own.
    pub runtime: tokio::runtime::Handle,
    pub runs: Mutex<HashMap<String, Arc<Run>>>,
    pub verifications: Mutex<HashMap<String, Cancel>>,
    /// Verification and preflight tasks still running per goal, cancelled or
    /// not (a pause takes a cancelled one out of `verifications` at once, but
    /// it may still be writing into the goal's folders as it winds down).
    pub(crate) live_verifications: Mutex<HashMap<String, usize>>,
    /// Goals that asked for verification while one was still winding down
    /// (a quick rework can submit before the last one has cleaned up), and
    /// whether you asked (an answer, a resume, "verify again"): yours is run
    /// whatever state the winding-down one left the goal in, short of its end.
    pub verify_again: Mutex<HashMap<String, bool>>,
    /// Set once, first thing in the quit (`Supervisor::shutdown`), which then cancels the verifications under the lock
    /// every start of one takes: no run (F-052), verification or preflight (F-141) starts after it. A hand-in recorded
    /// just before the quit leaves its goal claimed, and the next start verifies it (`recovery`).
    pub(crate) quitting: std::sync::atomic::AtomicBool,
    pub(crate) dirty: Mutex<HashSet<String>>,
    /// Trace entries not yet sent to the interface.
    pub(crate) traces: Mutex<Vec<TraceEntry>>,
    pub(crate) models: Mutex<ModelCache>,
    /// `caffeinate` while any engine runs, so a sleeping Mac does not stall goals.
    pub(crate) keep_awake: Mutex<Option<std::process::Child>>,
    /// Goals whose run is being started right now.
    pub(crate) starting: Mutex<HashSet<String>>,
    /// The phone page's server, when enabled.
    pub(crate) remote: crate::remote::Remote,
    /// When the current quiet period began (pushes waiting for a digest).
    pub(crate) quiet_since: Mutex<Option<tower_core::Millis>>,
    /// The outcome of the last push, its error not yet in words: `desk` has it in the interface's language.
    pub(crate) push_status: Mutex<Option<PushStatus>>,
    /// What the interface was last told about this Mac (`set_desk`).
    pub(crate) desk: Mutex<Desk>,
    /// Held while the environment is looked at (`environment::check`): of two looks the later one has the last word.
    pub(crate) desk_check: tokio::sync::Mutex<()>,
    /// `Counts::rev`.
    pub(crate) counted: AtomicU64,
    /// What the phone page was last started with (`settings_api::remote_fields`).
    pub(crate) remote_applied: Mutex<Option<(bool, bool, u16, String)>>,
    /// Held while the phone page is started or stopped by the settings (`apply_remote`, F-143).
    pub(crate) remote_apply: Mutex<()>,
    /// The data folder, held until this process ends (`Paths::lock`, F-036).
    pub(crate) data_lock: crate::paths::DataLock,
}

impl Inner {
    /// The verification or preflight each goal runs now. The store may be locked while this is held, never the reverse.
    pub(crate) fn verifications(&self) -> std::sync::MutexGuard<'_, HashMap<String, Cancel>> {
        self.verifications.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `f` with the single-writer store locked. Never hold across an await.
    pub(crate) fn store<T>(&self, f: impl FnOnce(&mut Store) -> Result<T, StoreError>) -> Result<T> {
        let mut s = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(f(&mut s)?)
    }

    /// Runs a read-only query on the concurrent WAL reader pool when file-backed,
    /// falling back to the writer store for in-memory test databases.
    pub(crate) fn read_store<T>(&self, f: impl FnOnce(&Store) -> Result<T, StoreError>) -> Result<T> {
        if let Some(pool) = &self.read_pool {
            return Ok(pool.read(f)?);
        }
        let s = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(f(&s)?)
    }

    /// Computes the effective `(model, escalated)` for `goal` taking rework
    /// escalation policy (`Contract.escalation_model` / `Settings.default_escalation_model`)
    /// into account (`docs/18` P1.2).
    pub(crate) fn effective_model_for(
        &self,
        goal: &tower_store::GoalRecord,
        rework_cycles: u32,
    ) -> (Option<String>, bool) {
        let s = self.settings();
        goal.contract.effective_model(
            &s.default_model,
            &s.default_escalation_model,
            s.default_escalation_after_reworks,
            rework_cycles,
        )
    }

    pub(crate) fn append(&self, goal: &str, e: EventKind) -> Result<TraceEntry> {
        let entry = self.store(|s| s.append(goal, e))?;
        self.traces.lock().unwrap_or_else(PoisonError::into_inner).push(entry.clone());
        self.mark_dirty(goal);
        Ok(entry)
    }

    pub(crate) fn mark_dirty(&self, goal: &str) {
        self.dirty.lock().unwrap_or_else(PoisonError::into_inner).insert(goal.to_string());
    }

    /// The one way out to the interface. `read` makes the update, if there is one to send, under the lock that numbers
    /// it: the numbers are in the order of the sending, and a later one never carries an earlier reading.
    pub(crate) fn emit(&self, read: impl FnOnce() -> Option<UiUpdate>) {
        self.emit_reading(|| (read(), ()));
    }

    /// A command that also returns its reading uses the same number on both paths to the renderer.
    fn emit_reading<T>(&self, read: impl FnOnce() -> (Option<UiUpdate>, T)) -> (u64, T) {
        let mut rev = self.rev.lock().unwrap_or_else(PoisonError::into_inner);
        let (update, reading) = read();
        if let Some(update) = update {
            *rev += 1;
            self.sink.emit(Envelope { rev: *rev, update });
        }
        (*rev, reading)
    }

    pub(crate) fn emit_goal_now(&self, goal: &str) {
        self.dirty.lock().unwrap_or_else(PoisonError::into_inner).remove(goal);
        self.emit(|| Some(UiUpdate::Goal { goal: self.read_store(|s| s.summary(goal)).ok()? }));
        self.remote.notify();
    }

    pub(crate) fn emit_projects(&self) {
        self.emit(|| Some(UiUpdate::Projects { projects: self.read_store(|s| s.projects()).ok()? }));
    }

    pub(crate) fn emit_settings(&self) -> (u64, Settings) {
        self.emit_reading(|| {
            let settings = self.settings();
            (Some(UiUpdate::Settings { settings: settings.clone() }), settings)
        })
    }

    /// Changes what the interface knows about this Mac, and tells it if that made a difference. Run no external programs
    /// while holding the locks. Read mutable inputs such as the language in the numbered update.
    pub(crate) fn set_desk(&self, change: impl FnOnce(&mut Desk)) {
        self.emit(|| {
            let mut desk = self.desk.lock().unwrap_or_else(PoisonError::into_inner);
            let before = desk.clone();
            change(&mut desk);
            (*desk != before).then(|| UiUpdate::Desk { desk: desk.clone() })
        });
    }

    /// To be called after every write to proposals, calibration, the merge queue or the schedules.
    pub(crate) fn recount(&self) {
        self.emit(|| {
            self.counted.fetch_add(1, Ordering::SeqCst);
            Some(UiUpdate::Counts { counts: self.counts().ok()? })
        });
    }

    pub(crate) fn counts(&self) -> Result<Counts> {
        // Before the rest: a write between the two is then told of by its own number.
        let rev = self.counted.load(Ordering::SeqCst);
        self.read_store(|s| {
            let conflicts = s.merge_queue(None)?.iter().filter(|e| e.status == MergeQueueStatus::Conflict).count();
            let proposals = s.memory_proposals(Some(ProposalStatus::Pending))?.len();
            Ok(Counts { rev, proposals: proposals as u32, conflicts: conflicts as u32, missed: 0 })
        })
    }

    pub(crate) fn emit_inbox(&self) {
        self.emit(|| {
            let read = self.read_store(|s| Ok((s.open_inbox_items()?, s.snoozed_inbox_items()?)));
            read.ok().map(|(items, snoozed)| UiUpdate::Inbox { items, snoozed })
        });
        self.remote.notify();
    }

    /// A transient message about one goal.
    pub(crate) fn toast(&self, goal: &str, level: ToastLevel, text: impl Into<String>) {
        self.emit(|| Some(UiUpdate::Toast { level, text: text.into(), goal_id: Some(goal.into()) }));
    }

    /// Sends pending trace entries in one update.
    pub(crate) fn flush_traces(&self) {
        self.emit(|| {
            let entries = std::mem::take(&mut *self.traces.lock().unwrap_or_else(PoisonError::into_inner));
            (!entries.is_empty()).then_some(UiUpdate::Traces { entries })
        });
    }

    pub(crate) fn flush_dirty(&self) {
        self.flush_traces();
        let ids: Vec<String> = self.dirty.lock().unwrap_or_else(PoisonError::into_inner).drain().collect();
        let changed = !ids.is_empty();
        for id in ids {
            self.emit(|| Some(UiUpdate::Goal { goal: self.read_store(|s| s.summary(&id)).ok()? }));
        }
        if changed {
            self.remote.notify();
        }
    }

    /// Applies a lifecycle transition and pushes the result immediately.
    pub(crate) fn transition(&self, goal: &str, t: Transition, reason: Option<PauseReason>, note: &str) -> Result<()> {
        let entry = self.store(|s| s.transition(goal, t, reason, note))?;
        self.traces.lock().unwrap_or_else(PoisonError::into_inner).push(entry);
        self.flush_traces();
        self.emit_goal_now(goal);
        Ok(())
    }

    /// A transition and the card it raises, in one store transaction: no one
    /// (the interface, the phone page) ever sees the goal paused without its card.
    pub(crate) fn transition_with_item(
        &self,
        goal: &str,
        t: Transition,
        reason: Option<PauseReason>,
        note: &str,
        item: Option<NewInboxItem>,
    ) -> Result<()> {
        let (entry, opened) = self.store(|s| {
            s.atomically(|s| {
                let entry = s.transition(goal, t, reason, note)?;
                Ok((entry, item.map(|i| s.open_inbox(i)).transpose()?))
            })
        })?;
        self.traces.lock().unwrap_or_else(PoisonError::into_inner).push(entry);
        self.flush_traces();
        self.emit_goal_now(goal);
        if let Some(opened) = opened {
            self.emit_inbox();
            self.push(&opened);
        }
        Ok(())
    }

    pub(crate) fn set_mode(&self, goal: &str, mode: Mode) -> Result<()> {
        let current = self.store(|s| s.goal(goal))?.mode;
        if current != mode {
            self.append(goal, EventKind::ModeChanged { mode })?;
        }
        Ok(())
    }

    pub(crate) fn open_inbox(&self, item: NewInboxItem) -> Result<InboxItem> {
        let goal = item.goal_id.clone();
        let opened = self.store(|s| s.open_inbox(item))?;
        self.emit_goal_now(&goal);
        self.emit_inbox();
        self.push(&opened);
        Ok(opened)
    }

    /// Sends a push (ntfy) for an item that blocks a goal, when configured.
    /// Only Tower's own words leave the machine — the goal's id and title
    /// (yours) and a fixed sentence for the kind of item, never the agent's
    /// text — and the link opens the phone page without its token (a
    /// paired phone keeps it).
    pub(crate) fn push(&self, item: &InboxItem) {
        let s = self.settings();
        if item.kind == InboxKind::Assumption || (item.kind == InboxKind::ReviewReady && !s.push_ready) {
            return;
        }
        let url = s.push_url.trim().to_string();
        if url.is_empty() || crate::is_quiet(&s) || s.muted_goals.contains(&item.goal_id) {
            return;
        }
        let lang = s.lang();
        let title = format!("{} {}", item.goal_id, item.goal_title);
        let body = push_sentence(item.kind, lang).to_string();
        let click = self
            .remote
            .hosts()
            .into_iter()
            .find(|h| h != "127.0.0.1")
            .map(|addr| format!("http://{addr}:{}/", s.remote_port));
        self.push_in_background(url, title, body, click);
    }

    fn push_in_background(&self, url: String, title: String, body: String, click: Option<String>) {
        let me = self.me.clone();
        std::thread::spawn(move || {
            let result = send_push(&url, &title, &body, click.as_deref());
            if let Err(e) = &result {
                tracing::warn!(error = ?e, "push failed");
            }
            if let Some(inner) = me.upgrade() {
                inner.record_push(result);
            }
        });
    }

    pub(crate) fn record_push(&self, result: Result<(), PushError>) {
        *self.push_status.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(PushStatus { at: tower_store::system_now(), error: result.err().map(|e| e.encode()) });
        self.say_push();
    }

    /// The last push in the interface's language, which may have changed since.
    pub(crate) fn say_push(&self) {
        self.set_desk(|d| {
            let lang = self.lang();
            d.push = self.push_status.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(push) = &mut d.push {
                push.error = push.error.take().map(|e| PushError::render(&e, lang));
            }
        });
    }

    pub(crate) fn open_inbox_ids(&self, goal: &str, kind: InboxKind) -> Result<Vec<String>> {
        self.store(|s| s.open_inbox_ids(goal, kind))
    }

    pub(crate) fn withdraw(&self, goal: &str, kinds: &[InboxKind], reason: &str) -> bool {
        self.try_withdraw(goal, kinds, reason).unwrap_or(false)
    }

    pub(crate) fn try_withdraw(&self, goal: &str, kinds: &[InboxKind], reason: &str) -> Result<bool> {
        let withdrawn = self.store(|s| s.withdraw_inbox(goal, kinds, reason))? > 0;
        if withdrawn {
            self.emit_goal_now(goal);
            self.emit_inbox();
        }
        Ok(withdrawn)
    }

    /// Withdraws only the specified pre-captured open inbox items of `kind` for `goal`.
    pub(crate) fn withdraw_inbox_ids(
        &self,
        goal: &str,
        kind: InboxKind,
        item_ids: &[String],
        reason: &str,
    ) -> Result<bool> {
        let withdrawn = self.store(|s| s.withdraw_inbox_ids(goal, kind, item_ids, reason))? > 0;
        if withdrawn {
            self.emit_goal_now(goal);
            self.emit_inbox();
        }
        Ok(withdrawn)
    }

    /// Atomically rechecks whether `goal`'s current pin is still verified and withdraws
    /// open `ReviewReady` items only when it is not. Preserves valid unchanged-pin cards
    /// and any fresh replacement `ReviewReady` card posted by a concurrent verification.
    pub(crate) fn withdraw_review_ready_if_invalid(&self, goal: &str, reason: &str) -> Result<bool> {
        let withdrawn = self.store(|s| {
            s.atomically(|s| {
                let rec = s.goal(goal)?;
                if rec.pin.is_some() && rec.verified_now() == rec.pin.as_deref() {
                    return Ok(0);
                }
                s.withdraw_inbox(goal, &[InboxKind::ReviewReady], reason)
            })
        })? > 0;
        if withdrawn {
            self.emit_goal_now(goal);
            self.emit_inbox();
        }
        Ok(withdrawn)
    }

    /// Appends an event and, in the same transaction, withdraws open `ReviewReady` items
    /// only if `goal`'s current pin is no longer verified.
    pub(crate) fn append_and_withdraw_review_ready_if_invalid(
        &self,
        goal: &str,
        e: EventKind,
        reason: &str,
    ) -> Result<bool> {
        let (entry, withdrawn) = self.store(|s| {
            s.atomically(|s| {
                let entry = s.append(goal, e)?;
                let rec = s.goal(goal)?;
                let withdrawn = if rec.pin.is_some() && rec.verified_now() == rec.pin.as_deref() {
                    0
                } else {
                    s.withdraw_inbox(goal, &[InboxKind::ReviewReady], reason)?
                };
                Ok((entry, withdrawn))
            })
        })?;
        self.traces.lock().unwrap_or_else(PoisonError::into_inner).push(entry);
        self.mark_dirty(goal);
        if withdrawn > 0 {
            self.emit_inbox();
        }
        Ok(withdrawn > 0)
    }

    pub(crate) fn forget_models(&self) {
        let mut cache = self.models.lock().unwrap_or_else(PoisonError::into_inner);
        cache.generation += 1;
        cache.saved = None;
    }

    pub(crate) fn settings(&self) -> Settings {
        self.read_store(|s| s.settings()).unwrap_or_default()
    }

    /// The interface language, for text created now (inbox items, notes,
    /// toasts, errors). Stored text keeps the language it was written in.
    pub(crate) fn lang(&self) -> Lang {
        self.settings().lang()
    }

    /// The engine for a goal: the demo engine for demo projects, Pi otherwise.
    /// The engine a goal runs on: its contract's, else the settings default.
    pub(crate) fn engine_of(&self, goal: &tower_store::GoalRecord) -> String {
        let e = goal.contract.engine.trim();
        if e.is_empty() { self.settings().engine } else { e.to_string() }
    }

    /// The program to start for a goal: the demo engine for demo projects,
    /// the ACP bridge for Claude Code, Pi otherwise.
    pub(crate) fn engine_program(&self, goal: &tower_store::GoalRecord) -> Option<PathBuf> {
        if Path::new(&goal.project_root).starts_with(paths::real(&self.paths.demo_projects())) {
            let demo = self.paths.demo_engine();
            return demo.is_file().then_some(demo);
        }
        if self.engine_of(goal) == "claude-code" {
            let bridge = self.paths.extension_dir().join("acp.ts");
            return bridge.is_file().then_some(bridge);
        }
        self.pi_program()
    }

    /// How to start Claude Code's ACP adapter.
    pub(crate) fn claude_acp_command(&self) -> String {
        let configured = self.settings().claude_acp_command;
        if !configured.trim().is_empty() {
            return configured;
        }
        if let Some(p) = self.env.which("claude-agent-acp") {
            return p.display().to_string();
        }
        // The copy Tower installed from its lockfile (`acp_adapter::ensure_for`
        // runs before every Claude Code run); never a download at run time.
        let installed = crate::acp_adapter::entry(&self.paths);
        let node = self.env.which("node").map_or_else(|| "node".to_string(), |n| n.display().to_string());
        // A shell command line (the bridge runs it with `sh -c`).
        let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        format!("{} {}", q(&node), q(&installed.display().to_string()))
    }

    pub(crate) fn pi_program(&self) -> Option<PathBuf> {
        let configured = self.settings().pi_path;
        if !configured.trim().is_empty() {
            return Some(PathBuf::from(configured.trim()));
        }
        self.env.which("pi")
    }

    /// Extensions every engine loads: tower-goal first, then the ones the
    /// user listed explicitly (`~` expanded).
    pub(crate) fn extensions(&self, settings: &Settings) -> Vec<PathBuf> {
        let home = self.env.get("HOME").map(PathBuf::from);
        let mut list = vec![self.paths.extension_dir().join("index.ts")];
        for raw in settings.extra_extensions.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let path = match (raw.strip_prefix("~/"), &home) {
                (Some(rest), Some(h)) => h.join(rest),
                _ => PathBuf::from(raw),
            };
            list.push(path);
        }
        list
    }

    /// Keeps the Mac awake exactly while engines run (macOS `caffeinate`,
    /// tied to this process so it never outlives Tower).
    pub(crate) fn update_keep_awake(&self) {
        let running = self.running_count() > 0;
        let mut guard = self.keep_awake.lock().unwrap_or_else(PoisonError::into_inner);
        match (running, guard.is_some()) {
            (true, false) if cfg!(target_os = "macos") => {
                *guard = std::process::Command::new("/usr/bin/caffeinate")
                    .args(["-i", "-w", &std::process::id().to_string()])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .ok();
            }
            (false, true) => {
                if let Some(mut c) = guard.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
            _ => {}
        }
    }

    pub(crate) fn running_count(&self) -> usize {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// Goals that hold a slot: running, or being started (setting up a
    /// workspace can take minutes). A run is inserted while its start is
    /// still marked, so the two are counted once.
    pub(crate) fn busy_count(&self) -> usize {
        let starting = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
        busy(&starting, &self.runs.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Marks `goal` as being started, unless it already is or, with `max`,
    /// that many goals already hold a slot (checked under the same lock).
    pub(crate) fn claim_start(&self, goal: &str, max: Option<usize>) -> std::result::Result<(), Unclaimed> {
        let mut starting = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
        if starting.contains(goal) {
            return Err(Unclaimed::Starting);
        }
        if let Some(max) = max
            && busy(&starting, &self.runs.lock().unwrap_or_else(PoisonError::into_inner)) >= max
        {
            return Err(Unclaimed::Full);
        }
        starting.insert(goal.to_string());
        Ok(())
    }

    pub(crate) fn is_quitting(&self) -> bool {
        self.quitting.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(crate) fn run_of(&self, goal: &str) -> Option<Arc<Run>> {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner).get(goal).cloned()
    }
}

/// Why a goal's start could not be claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unclaimed {
    /// The goal is already being started.
    Starting,
    /// Every slot is taken.
    Full,
}

fn busy(starting: &HashSet<String>, runs: &HashMap<String, Arc<Run>>) -> usize {
    runs.len() + starting.iter().filter(|g| !runs.contains_key(*g)).count()
}

/// Updates the files each unfinished goal changes; when any list changed,
/// every unfinished goal of that project is re-sent (overlaps are mutual).
pub(crate) async fn refresh_touched(inner: &Arc<Inner>) -> Result<()> {
    let goals = inner.store(|s| s.unmerged_goals())?;
    let mut changed_projects = HashSet::new();
    for g in &goals {
        let (Some(ws), Some(base)) = (g.workspace.clone(), g.base_commit.clone()) else { continue };
        if !Path::new(&ws).is_dir() {
            continue;
        }
        let git = inner.git.clone();
        let files = match tokio::task::spawn_blocking(move || git.touched(Path::new(&ws), &base)).await {
            Ok(Ok(f)) => f,
            _ => continue,
        };
        match inner.store(|s| s.set_touched(&g.id, &files)) {
            Ok(true) => _ = changed_projects.insert(g.project_id.clone()),
            Ok(false) => {}
            Err(e) => tracing::warn!(goal = %g.id, error = %e, "could not record the files a goal touches"),
        }
    }
    for g in goals.iter().filter(|g| changed_projects.contains(&g.project_id)) {
        inner.mark_dirty(&g.id);
    }
    Ok(())
}

/// When a quiet period ends, one push says how many items waited in it
/// (each was held back while it was quiet).
pub(crate) fn quiet_digest(inner: &Inner, s: &Settings) {
    let quiet = crate::is_quiet(s);
    let mut since = inner.quiet_since.lock().unwrap_or_else(PoisonError::into_inner);
    // Kept in the store as well, so a quiet time that spans a restart still
    // ends with its digest.
    const KEY: (&str, &str) = ("_tower", "quiet_since");
    if since.is_none() {
        *since = inner.store(|st| st.ui_state(KEY.0)).ok().and_then(|m| m.get(KEY.1).and_then(|v| v.parse().ok()));
    }
    match (*since, quiet) {
        (None, true) => {
            let now = tower_store::system_now();
            *since = Some(now);
            let _ = inner.store(|st| st.set_ui_state(KEY.0, KEY.1, Some(&now.to_string())));
        }
        (Some(start), false) => {
            *since = None;
            let _ = inner.store(|st| st.set_ui_state(KEY.0, KEY.1, None));
            // The desk announces what waited (one notification if several).
            inner.emit_inbox();
            let url = s.push_url.trim().to_string();
            if url.is_empty() {
                return;
            }
            let waited = inner
                .store(|st| st.open_inbox_items())
                .unwrap_or_default()
                .into_iter()
                .filter(|i| i.created_at >= start && !matches!(i.kind, InboxKind::Assumption))
                .filter(|i| i.kind != InboxKind::ReviewReady || s.push_ready)
                .filter(|i| !s.muted_goals.contains(&i.goal_id))
                .count();
            if waited == 0 {
                return;
            }
            let lang = s.lang();
            let body =
                tr!(lang, "安静时段里有 {waited} 件事在等你", "{waited} item(s) waited for you while it was quiet");
            inner.push_in_background(url, "Tower".into(), body, None);
        }
        _ => {}
    }
}

/// Minutes after local midnight, now.
pub(crate) fn local_minute() -> Option<u16> {
    let out = std::process::Command::new("/bin/date").arg("+%H %M").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut it = text.split_whitespace().map(|p| p.parse::<u16>().ok());
    Some(it.next()?? * 60 + it.next()??)
}

/// The fixed sentence a push carries for each kind of item.
fn push_sentence(kind: InboxKind, lang: Lang) -> &'static str {
    match kind {
        InboxKind::Question => lang.pick("Agent 有一个问题等你回答", "The agent has a question for you"),
        InboxKind::Approval => lang.pick("有一个操作等你批准", "An action is waiting for your approval"),
        InboxKind::Paused => lang.pick("目标已暂停，需要你决定", "The goal is paused and needs your decision"),
        InboxKind::Stalled => lang.pick("目标可能卡住了", "The goal may be stuck"),
        InboxKind::CiFailed => lang.pick("CI 没有通过", "CI failed"),
        InboxKind::ReviewReady => lang.pick("可以验收了", "Ready to accept"),
        InboxKind::Assumption => lang.pick("Agent 做了一个假设", "The agent made an assumption"),
    }
}

/// Whether pushes may go to `url`: https, or plain http only to this Mac
/// or a Tailscale address (encrypted underneath).
pub(crate) fn push_url_allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // Anything before an `@` is a user name, not the host curl connects to;
    // a push URL has no use for one, so it is refused outright.
    if authority.contains(['@', '\\']) {
        return false;
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        Some(_) => return false,
        None => authority,
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || (host.ends_with(".ts.net") && host.len() > ".ts.net".len())
        || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| {
            let [a, b, ..] = ip.octets();
            a == 127 || (a == 100 && (64..128).contains(&b))
        })
}

/// The outcome of a push, kept for Settings; a failure is kept without a
/// language and worded when Settings reads it.
/// One push: the text goes to curl on standard input and the headers lose
/// any line breaks, so nothing in them can become an option, a file
/// reference or another header.
pub(crate) fn send_push(url: &str, title: &str, body: &str, click: Option<&str>) -> Result<(), PushError> {
    use std::io::Write;
    if !push_url_allowed(url) {
        return Err(PushError::NotAllowed);
    }
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(160).collect::<String>();
    let mut cmd = std::process::Command::new("/usr/bin/curl");
    cmd.args(["-sS", "-m", "10", "-o", "/dev/null", "-w", "%{http_code}", "--proto", "=https,http"])
        .arg("-H")
        .arg(format!("Title: {}", clean(title)))
        .args(["-H", "Tags: tower"]);
    if let Some(click) = click {
        cmd.arg("-H").arg(format!("Click: {}", clean(click)));
    }
    cmd.args(["--data-binary", "@-", "--"])
        .arg(url)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|_| PushError::NoCurl)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| PushError::NoCurl)?;
    let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && code.starts_with('2') {
        Ok(())
    } else if !out.status.success() {
        // curl's own message is English and names the host; its exit code
        // says the same in any language.
        tracing::debug!(stderr = %String::from_utf8_lossy(&out.stderr).trim(), "push failed");
        Err(PushError::Curl(out.status.code().unwrap_or(-1)))
    } else {
        Err(PushError::Status(code))
    }
}

#[cfg(test)]
mod push_tests {
    use super::*;

    #[test]
    fn pushes_go_only_to_encrypted_or_private_addresses() {
        assert!(push_url_allowed("https://ntfy.sh/topic"));
        assert!(push_url_allowed("http://localhost:8080/t"));
        assert!(push_url_allowed("http://100.101.1.2/t"));
        assert!(push_url_allowed("http://box.tail1234.ts.net/t"));
        assert!(!push_url_allowed("http://ntfy.sh/topic"));
        assert!(!push_url_allowed("http://100.200.1.2/t"));
        assert!(!push_url_allowed("file:///etc/passwd"));
        // A local-looking name before `@` is a user name: the host is after it.
        assert!(!push_url_allowed("http://127.0.0.1@evil.com/"));
        assert!(!push_url_allowed("http://localhost:1@evil.com/"));
        assert!(!push_url_allowed("http://box.ts.net@evil.com/t"));
        // `127.` must be an address, not the start of a name.
        assert!(!push_url_allowed("http://127.evil.com/"));
        assert!(push_url_allowed("http://127.0.0.1:8080/t"));
        assert!(push_url_allowed("http://127.1.2.3/t"));
        assert!(push_url_allowed("http://box.tail1234.ts.net:80/t"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was sent, in order. It takes its time over each, as a window does: another thread may come in between.
    #[derive(Default)]
    struct Sent(Mutex<Vec<Envelope>>);

    impl UiSink for Sent {
        fn emit(&self, envelope: Envelope) {
            std::thread::yield_now();
            self.0.lock().unwrap().push(envelope);
        }
    }

    /// Four threads send at once, and one of them changes the goal all of them send. The numbers are 1, 2, 3… in the
    /// order of the sending, and a later one never carries an earlier reading of the goal.
    #[tokio::test]
    async fn every_update_carries_the_next_number() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, project_id) = crate::schedule::tests::supervisor_with(&tmp, sink.clone()).await;
        let contract = tower_core::contract::Contract::quick("x", None, Lang::En);
        let input = crate::NewGoalInput { project_id, title: "x".into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let inner = &sup.inner;
        std::thread::scope(|threads| {
            threads.spawn(|| {
                for n in 1..=200 {
                    inner.append(&goal, EventKind::CostUpdated { total_usd: f64::from(n), unmeasured: None }).unwrap();
                    inner.emit_goal_now(&goal);
                }
            });
            for _ in 0..3 {
                threads.spawn(|| {
                    for _ in 0..200 {
                        inner.emit_goal_now(&goal);
                        inner.toast(&goal, ToastLevel::Info, "x");
                    }
                });
            }
        });

        let before = sink.0.lock().unwrap().len() as u64;
        let snapshot = sup.snapshot().unwrap();
        let sent = sink.0.lock().unwrap();
        let revs: Vec<u64> = sent.iter().map(|e| e.rev).collect();
        assert_eq!(revs, (1..=sent.len() as u64).collect::<Vec<_>>());
        let spent = sent.iter().filter_map(|e| match &e.update {
            UiUpdate::Goal { goal } => Some(goal.cost_usd),
            _ => None,
        });
        assert!(spent.is_sorted(), "a later number carried an earlier reading");
        assert!(
            (before..=sent.len() as u64).contains(&snapshot.rev),
            "a snapshot has the latest number: {}",
            snapshot.rev
        );
    }

    /// Tailscale goes and the phone page with it, the base branch moves on and a queued goal conflicts with it: each is
    /// told once, though nobody did anything in Tower, and looking again with nothing changed says nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_phone_page_and_the_queue_say_when_they_change() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, project_id) = crate::schedule::tests::supervisor_with(&tmp, sink.clone()).await;
        let (ip, tailscale) = (tmp.path().join("ip"), tmp.path().join("bin/tailscale"));
        std::fs::create_dir_all(tailscale.parent().unwrap()).unwrap();
        std::fs::write(&ip, "127.0.0.1").unwrap();
        std::fs::write(&tailscale, format!("#!/bin/sh\ncat '{}'\n", ip.display())).unwrap();
        std::fs::set_permissions(&tailscale, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::remote::tests::on_a_free_port(|remote_port| {
            sup.save_settings(Settings { remote_enabled: true, remote_port, ..sup.settings() }).unwrap();
            sup.snapshot().unwrap().desk.phone
        });
        // The saves look at the environment in the background: over once this look, behind them in line, is.
        sup.environment().await.unwrap();

        let sent = |from: usize| sink.0.lock().unwrap()[from..].to_vec();
        let from = sent(0).len();
        let _ = sup.apply_remote();
        assert!(sent(from).is_empty(), "the page is served as before: {:?}", sent(from));
        std::fs::remove_file(&ip).unwrap();
        let _ = sup.apply_remote();
        let _ = sup.apply_remote();
        let told = sent(from);
        assert!(
            matches!(&told[..], [Envelope { update: UiUpdate::Desk { desk }, .. }] if desk.phone.is_some()),
            "{told:?}"
        );

        let repo = tmp.path().join("repo");
        let git = |args: &[&str]| {
            let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
            assert!(
                std::process::Command::new("git").args(who).args(args).current_dir(&repo).status().unwrap().success()
            );
        };
        git(&["switch", "-q", "-c", "tower/x"]);
        std::fs::write(repo.join("README.md"), "the goal's\n").unwrap();
        git(&["commit", "-qam", "goal"]);
        git(&["switch", "-q", "-"]);
        let contract = tower_core::contract::Contract::quick("x", None, Lang::En);
        let input = crate::NewGoalInput { project_id: project_id.clone(), title: "x".into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let inner = &sup.inner;
        use Transition::*;
        for step in [Ratify, RunStarted, Submitted, VerifyStarted, VerifyPassed, Accept] {
            inner.store(|s| s.transition(&goal, step, None, "")).unwrap();
        }
        inner.append(&goal, EventKind::BranchWritten { branch: "tower/x".into(), commit: "x".into() }).unwrap();
        sup.enqueue_merge(&goal).await.unwrap();
        let counted = |from: usize| -> Vec<u32> {
            let counts = sent(from).into_iter().filter_map(|e| match e.update {
                UiUpdate::Counts { counts } => Some(counts.conflicts),
                _ => None,
            });
            counts.collect()
        };
        let from = sent(0).len();
        crate::merge_queue::check_all(inner).await;
        assert!(counted(from).is_empty(), "it merges cleanly, as when it was queued");
        std::fs::write(repo.join("README.md"), "somebody else's\n").unwrap();
        git(&["commit", "-qam", "base"]);
        crate::merge_queue::check_all(inner).await;
        crate::merge_queue::check_all(inner).await;
        assert_eq!(counted(from), [1]);
    }
}
