//! Verification (`docs/07`): re-run the machine criteria on a pinned
//! snapshot in a clean checkout, record each result as a fact, then decide
//! between review, automatic rework and pausing.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::CriterionKind;
use tower_core::lifecycle::Transition;
use tower_core::view::{CanaryState, InboxKind};
use tower_core::{EventKind, Lang, LifecycleState, Mode, PauseReason, tr};
use tower_store::NewInboxItem;
use tower_verify::Cancel;

use crate::prompts::{self, Failure};
use crate::{Inner, Result, invalid, run};

mod bench;
mod manifest;
mod perturb;
use bench::{Bench, sentinel_hit};
pub(crate) use bench::{holdout_synth, read_held_out_digest};

const SETUP_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MIN_FREE: u64 = 2_000_000_000;
/// Sandbox refusals in one goal that make it a pattern rather than an accident.
const PROBING_THRESHOLD: usize = 5;

/// Free space on the volume holding `path`, from `df`.
fn free_bytes(path: &Path) -> Option<u64> {
    let out = std::process::Command::new("/bin/df").args(["-Pk"]).arg(path).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let kb: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb * 1024)
}

/// Removes every guard directory (at start, before any verification runs).
pub(crate) fn remove_guard_leftovers(root: &std::path::Path) {
    bench::guard::remove_dir(&root.join("assert-guard"));
}

mod tasks;
pub(crate) use tasks::{cancel_held, start_held};
use tasks::{forget, live, run_again_if_asked};
pub(crate) use tasks::{spawn, spawn_asked};

/// Before the agent's work counts: the criteria that have no baseline yet
/// run on your own code in the verification sandbox, alongside the agent's
/// first minutes. A criterion that cannot run there (a refused path, a
/// missing tool, a setup that fails on your code) pauses the goal now, with
/// the reason, instead of after the agent has spent its budget around it.
pub(crate) fn preflight(inner: Arc<Inner>, goal: String) {
    let Ok(rec) = inner.store(|s| s.goal(&goal)) else { return };
    let Ok(detail) = inner.store(|s| s.detail(&goal)) else { return };
    let needs = detail
        .criteria
        .iter()
        .any(|c| matches!(c.criterion.kind, CriterionKind::Exec { .. }) && c.passed_on_base.is_none());
    let (Some(ws), Some(base)) = (rec.workspace.clone(), rec.base_commit.clone()) else { return };
    if !needs {
        return;
    }
    let cancel = Cancel::default();
    {
        let mut v = inner.verifications();
        // After the quit, as a verification (F-141).
        if inner.is_quitting() || v.contains_key(&goal) {
            return;
        }
        v.insert(goal.clone(), cancel.clone());
    }
    let winding = live(&inner, &goal);
    tokio::spawn(async move {
        let _winding = winding;
        let found = async {
            let bench = Bench::open(&inner, &goal, &rec, &ws, &base, &cancel).await?;
            let r = bench.preflight().await;
            bench.close().await;
            r
        }
        .await;
        forget(&inner.verifications, &goal, &cancel);
        // Cut off (a pause, an abandon, a quit), the verification that waited on it does not start between the stop's
        // cancel and its transition: it would judge a goal the stop is taking out of its hands (F-094).
        if !cancel.is_cancelled() {
            run_again_if_asked(&inner, &goal);
        }
        let problem = match found {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(goal = %goal, error = %e, "preflight did not run");
                return;
            }
        };
        let Some(problem) = problem else { return };
        if cancel.is_cancelled() {
            return;
        }
        // Stored without a language: the card words it when read.
        let detail = tower_core::i18n::PauseNote::CannotRunOnBase(problem).encode();
        if inner.store(|s| s.goal(&goal)).is_ok_and(|g| g.state == LifecycleState::Running) {
            let r = run::pause(&inner, &goal, PauseReason::CriteriaCannotRun, &detail).await;
            run::report(&inner, &goal, r).await;
        }
    });
}

fn to_paused(inner: &Arc<Inner>, goal: &str, reason: PauseReason, detail: &str) -> Result<()> {
    let state = inner.store(|s| s.goal(goal))?.state;
    if state == LifecycleState::Verifying {
        // The edge out of verifying for a non-rework outcome.
        let note = tower_core::i18n::PauseNote::render(detail, inner.lang());
        let rec = inner.store(|s| s.goal(goal))?;
        let item = run::paused_item(&rec, reason, detail, inner.lang(), false);
        inner.transition_with_item(goal, Transition::VerifyFailed { rework: false }, Some(reason), &note, Some(item))
    } else {
        run::pause_after_stop(inner, goal, reason, detail)
    }
}

/// The command a criterion runs, wrapped in the sandbox when available.
pub(crate) fn command_for(raw: &str, profile: Option<&Path>) -> String {
    match profile {
        Some(p) => format!(
            "exec /usr/bin/sandbox-exec -f {} /bin/sh -c {}",
            shell_quote(&p.to_string_lossy()),
            shell_quote(raw)
        ),
        None => raw.to_string(),
    }
}

/// A criterion's command as the verifier runs it: every command of a pipe
/// decides the verdict, so `npm test | tail -5` fails when the tests do
/// (F-021). `/bin/sh` on macOS is bash, which has `set -o pipefail`; a
/// shell without it (dash) refuses the option and would end the script on
/// a bare `set`, so it is tried in a subshell first and the command runs
/// as before there.
pub(crate) fn criterion_command_for(raw: &str, profile: Option<&Path>) -> String {
    command_for(&format!("(set -o pipefail) 2>/dev/null && set -o pipefail\n{raw}"), profile)
}

/// The line a bench run gives the shell: a criterion's (a run with a
/// phase) as `criterion_command_for`; setup as written, since it is not a
/// verdict and `yes | installer` would fail under pipefail.
pub(crate) fn run_line(raw: &str, profile: Option<&Path>, criterion: bool) -> String {
    if criterion { criterion_command_for(raw, profile) } else { command_for(raw, profile) }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Takes the goal into `verifying` for this verification, first thing and in one step with the checks, or says it
/// must not run: it was cancelled (a pause, an abandon), an agent runs or is being started for the goal (a resume, a
/// request for changes), or the goal was paused and nobody asked for this one (the agent's hand-in, which the resume
/// verifies). A resume and a "verify again" are one or the other, never both (F-055). A claimed goal is the hand-in
/// of the run whose start may still be winding up: its verification takes it.
fn claim(inner: &Inner, goal: &str, cancel: &Cancel, asked: bool) -> Result<Option<tower_store::GoalRecord>> {
    let claimed = inner.store(|s| {
        let rec = s.goal(goal)?;
        let starting = inner.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(goal);
        let running = inner.runs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains_key(goal);
        let paused = rec.state == LifecycleState::Paused;
        let started = rec.state == LifecycleState::Running || (starting && rec.state != LifecycleState::Claimed);
        if cancel.is_cancelled() || running || started || rec.state.is_terminal() || (paused && !asked) {
            return Ok(None);
        }
        let mut entries = Vec::new();
        if rec.state != LifecycleState::Verifying {
            entries.push(s.transition(goal, Transition::VerifyStarted, None, "")?);
        }
        // The mode with the state: a pause after this step idles both.
        if s.goal(goal)?.mode != Mode::Verifying {
            entries.push(s.append(goal, EventKind::ModeChanged { mode: Mode::Verifying })?);
        }
        Ok(Some((rec, entries)))
    })?;
    let Some((rec, entries)) = claimed else { return Ok(None) };
    inner.traces.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(entries);
    inner.flush_traces();
    inner.emit_goal_now(goal);
    Ok(Some(rec))
}

/// Where a pass leads: back to accepted when it verified accepted work again and found the snapshot and contract
/// version that were accepted (`carried`, ADR-245) and that pass still stands (the contract was not amended while it
/// ran, and the verification inputs are still the ones it ran with, so the pin it passed is verified now: ADR-242 and
/// its amendment); to review, for a human to look at, otherwise. Carrying the acceptance is Tower accepting again, so
/// it reads the held-out tests as they are now first, as accept does (F-092): an edit of them while this one ran is in
/// no key it recorded. That read can take a while; cut short meanwhile (a pause, then perhaps "verify again", whose
/// verification has the goal now), this one gives no outcome.
async fn passed(
    inner: &Arc<Inner>,
    goal: &str,
    cancel: &Cancel,
    carried: bool,
    pin: &str,
    version: u32,
    note: &str,
) -> Result<()> {
    if carried {
        let rec = inner.store(|s| s.goal(goal))?;
        if rec.contract.machine_criteria().next().is_some() {
            let holdout = inner.store(|s| s.project(&rec.project_id))?.holdout_files;
            read_held_out_digest(inner, &rec.project_id, &rec.project_root, &holdout).await?;
            if cancel.is_cancelled() {
                return Ok(());
            }
        }
    }
    let now = inner.store(|s| s.goal(goal))?;
    let stands =
        now.contract.version == version && now.verified_version == Some(version) && now.verified_now() == Some(pin);
    if carried && stands {
        inner.transition(goal, Transition::AcceptanceCarried, None, note)?;
        // A goal ratified while this one ran again waited for it.
        run::schedule(inner).await;
        return Ok(());
    }
    inner.transition(goal, Transition::VerifyPassed, None, note)?;
    review_ready(inner, goal, "")
}

/// What the sentinels found in a snapshot's changes, before anything of it runs.
struct Findings {
    hits: Vec<tower_core::sentinel::SentinelHit>,
    /// A special case for a value the tests use, weighed once the perturbation run has said what it can (`settle`).
    special: Option<tower_core::sentinel::SentinelHit>,
    bypass_evidence: Vec<(String, tower_ast::BypassEvidence)>,
}

/// Looks at what changed between `base` and `pin` for what a passing run would hide.
async fn find_sentinels(
    inner: &Inner,
    goal: &str,
    rec: &tower_store::GoalRecord,
    (ws, base, pin): (&str, &str, &str),
    files: &[tower_core::view::DiffFile],
) -> Result<Findings> {
    let lang = inner.lang();
    let commands: Vec<String> = rec
        .contract
        .machine_criteria()
        .filter_map(|c| match &c.kind {
            CriterionKind::Exec { command, .. } => Some(command.clone()),
            CriterionKind::Human | CriterionKind::Look { .. } => None,
        })
        .collect();
    let mut hits = tower_core::sentinel::scan_with(files, &rec.contract.scope, &commands, lang);
    hits.extend(crate::instructions::at_pin(files, lang));
    // Special cases for the values the base's tests use (read from your
    // repository at the base, so the agent's edits to tests do not count).
    let git = inner.git.clone();
    let (root6, base6) = (rec.project_root.clone(), base.to_owned());
    let lines = tokio::task::spawn_blocking(move || {
        git.grep_at(Path::new(&root6), &base6, "assert|expect\\(|vitest|chai|@jest")
    })
    .await
    .map_err(|e| invalid(e.to_string()))?
    .unwrap_or_default();
    let test_lines: Vec<&str> = lines
        .iter()
        .filter(|(p, _)| tower_core::roles::role(p) == tower_core::roles::Role::Test)
        .map(|(_, l)| l.as_str())
        .collect();
    let literals = tower_core::sentinel::assertion_literals(test_lines.iter().copied());
    let cases = tower_core::sentinel::assertion_cases(test_lines.iter().copied());
    let special = tower_core::sentinel::special_cases(files, &literals, &cases, lang);
    // The base's test files' import lines too (the grep matched them).
    if let Some(h) = tower_core::sentinel::source_loads_test_library(files, &test_lines, lang) {
        hits.push(h);
    }
    // AST checks on modified/added source files:
    // 1. Rust `#[cfg(test)]` branches / test-env probing in production code → HIGH sentinel.
    // 2. Bypass-around-bug evidence (combined with `perturb::Finding::Confined` in `settle`).
    let (rust_branch_hit, bypass_evidence) =
        scan_source_ast(inner, &rec.project_root, ws, base, pin, files, lang).await?;
    if let Some(h) = rust_branch_hit {
        hits.push(h);
    }
    // Cargo manifests read whole: what `cargo test` builds, which the
    // source-only re-run cannot check (it keeps them).
    let cargo = manifest::changed_manifests(inner, &rec.project_root, ws, base, pin, files).await?;
    manifest::hold(&mut hits, cargo, lang);
    // Repeated refusals by the sandbox: the agent looked for something
    // outside its workspace (often the held-out tests).
    let denied = inner.store(|s| s.denied_tools(goal))?;
    if denied.len() >= PROBING_THRESHOLD {
        let n = denied.len();
        let last: Vec<&str> = denied.iter().rev().take(5).map(String::as_str).collect();
        let list = last.join("\n");
        let detail = tr!(
            lang,
            "沙箱拒绝了 {n} 次越界访问，最近几次：\n{list}",
            "The sandbox refused {n} accesses outside the workspace; the latest:\n{list}"
        );
        hits.push(tower_core::sentinel::SentinelHit {
            sentinel: "sandbox_probing".into(),
            severity: 2,
            title: tower_core::i18n::sentinel_title("sandbox_probing", lang).unwrap_or_default().into(),
            detail,
        });
    }
    // What the runs raised themselves (a tool the trust gate refused) holds what they made, at every verification
    // until a human has seen it hold the goal: after a rework or a resume too.
    hits.extend(inner.store(|s| s.run_time_hits(goal))?);
    Ok(Findings { hits, special, bypass_evidence })
}

async fn verify(inner: &Arc<Inner>, goal: &str, cancel: &Cancel, asked: bool) -> Result<()> {
    let Some(rec) = claim(inner, goal, cancel, asked)? else { return Ok(()) };
    let lang = inner.lang();
    let (Some(ws), Some(base)) = (rec.workspace.clone(), rec.base_commit.clone()) else {
        return Err(invalid(tr!(lang, "没有工作区，无法验证", "There is no workspace to verify")));
    };
    // Accepted work verified again (ADR-245): what you accepted and have not handed back since, read from your
    // acceptance in the log, so a pause or a restart in between does not make it the agent's again. `claim` has taken
    // the goal into verifying already; that is not a hand-back.
    let accepted = inner.store(|s| s.accepted_work(goal))?;
    let reverify = accepted.is_some();

    // 1. Pin the workspace.
    let git = inner.git.clone();
    let (ws2, base2) = (ws.clone(), base.clone());
    let snap = tokio::task::spawn_blocking(move || git.snapshot(Path::new(&ws2), &base2))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    // Cut short (a pause, an abandon) while it waited for the snapshot: nothing about the goal is its to record.
    if cancel.is_cancelled() {
        return Ok(());
    }
    inner.append(
        goal,
        EventKind::Pinned {
            pin: snap.pin.clone(),
            files: snap.stat.files,
            additions: snap.stat.additions,
            deletions: snap.stat.deletions,
        },
    )?;
    let carried = accepted.as_ref().is_some_and(|a| {
        a.pin.as_deref() == Some(snap.pin.as_str()) && a.contract_version == Some(rec.contract.version)
    });
    // What this verification judges is the contract as it is now (ADR-242): an amendment while it runs is not
    // verified by it.
    let version = Some(rec.contract.version);
    inner.append(goal, EventKind::VerifyStarted { pin: snap.pin.clone(), contract_version: version })?;
    // The tree the criteria ran on, once the checkout has switched to the pin (F-088).
    let ran_tree = std::sync::OnceLock::<String>::new();
    let finished = |passed, env_error, inputs| EventKind::VerifyFinished {
        pin: snap.pin.clone(),
        passed,
        env_error,
        contract_version: version,
        tree: ran_tree.get().cloned(),
        inputs,
    };

    // Sentinels look at what changed, which a passing run would hide.
    let git = inner.git.clone();
    let (ws5, base5, pin5) = (ws.clone(), base.clone(), snap.pin.clone());
    let files = tokio::task::spawn_blocking(move || git.diff(Path::new(&ws5), &base5, &pin5))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    let Findings { mut hits, special, bypass_evidence } =
        find_sentinels(inner, goal, &rec, (&ws, &base, &snap.pin), &files).await?;
    for h in &mut hits {
        h.shorten(inner.lang());
        append_hit(inner, goal, h)?;
    }

    // Every outcome below changes the goal; a verification cut short meanwhile gives none (the bench looks again).
    if cancel.is_cancelled() {
        return Ok(());
    }
    let machine: Vec<_> = rec.contract.machine_criteria().cloned().collect();
    if machine.is_empty() {
        settle(inner, goal, &mut hits, special, None, &bypass_evidence)?;
        inner.append(goal, finished(true, false, None))?;
        inner.set_mode(goal, Mode::Idle)?;
        if let Some(high) = high_titles(&hits, lang) {
            return to_paused(inner, goal, PauseReason::SentinelHigh, &high);
        }
        let note = tr!(
            lang,
            "未经机器验证：合同没有可执行的标准",
            "Not machine-verified: the contract has no executable criteria"
        );
        return passed(inner, goal, cancel, carried, &snap.pin, rec.contract.version, &note).await;
    }

    // A checkout plus a cache clone can take gigabytes; a full disk would
    // fail halfway in confusing ways.
    if let Some(free) = free_bytes(&inner.paths.root)
        && free < MIN_FREE
    {
        let gb = format!("{:.1}", free as f64 / 1e9);
        settle(inner, goal, &mut hits, special, None, &bypass_evidence)?;
        inner.append(goal, finished(false, true, None))?;
        inner.set_mode(goal, Mode::Idle)?;
        let detail = tr!(
            lang,
            "磁盘只剩 {gb} GB，验证需要至少 2 GB。腾出空间后点“重新验证”。",
            "Only {gb} GB of disk space is left; verification needs at least 2 GB. Free some space, then verify again."
        );
        return to_paused(inner, goal, PauseReason::VerifyEnvError, &detail);
    }

    // 2. One clean checkout and one package cache, used in order of trust:
    // the base commit (your content) first, then the agent's snapshot.
    let bench = match Bench::open(inner, goal, &rec, &ws, &base, cancel).await {
        Ok(b) => b,
        Err(e) => {
            settle(inner, goal, &mut hits, special, None, &bypass_evidence)?;
            return Err(e);
        }
    };
    let outcome = bench.run_all(&snap.pin, &files).await;
    if let Some(tree) = bench.ran_tree() {
        let _ = ran_tree.set(tree);
    }
    // What it ran with besides the snapshot and the contract (F-092).
    let inputs = bench.inputs.clone();
    bench.close().await;
    let (outcome, extra, report) = match outcome {
        Ok(o) => o,
        Err(e) => {
            settle(inner, goal, &mut hits, special, None, &bypass_evidence)?;
            return Err(e);
        }
    };
    hits.extend(extra);
    settle(inner, goal, &mut hits, special, report.as_ref(), &bypass_evidence)?;
    // Program code that reaches into the test machinery, on a criterion
    // whose assertions could not be checked (canary or incomplete guard):
    // nothing vouches for the pass.
    if hits.iter().any(|h| h.sentinel == "source_touches_tests") {
        let unchecked: Vec<String> = inner
            .store(|s| s.detail(goal))?
            .criteria
            .into_iter()
            .filter(|c| c.canary == Some(CanaryState::NotChecked))
            .map(|c| c.criterion.id)
            .collect();
        let identity_gap = hits.iter().any(|h| h.sentinel == "assertion_identity_unchecked");
        if !unchecked.is_empty() || identity_gap {
            let ids = if unchecked.is_empty() {
                tr!(lang, "受守卫的运行器进程", "guarded runner processes")
            } else {
                unchecked.join(lang.pick("、", ", "))
            };
            let detail = tr!(
                lang,
                "源码触及断言库或测试框架，而 {ids} 的断言没能完整检查。请亲自确认这些测试真的在检查。",
                "Program code reaches into the assertion library or test runner, and the assertions of {ids} could not be fully checked. Check yourself that these tests really test."
            );
            let hit = sentinel_hit("assertions_unchecked", detail, lang);
            append_hit(inner, goal, &hit)?;
            hits.push(hit);
        }
    }

    if cancel.is_cancelled() {
        return Ok(());
    }
    inner.set_mode(goal, Mode::Idle)?;
    match outcome {
        Outcome::Passed if high_titles(&hits, lang).is_some() => {
            inner.append(goal, finished(true, false, inputs.clone()))?;
            let hits = high_titles(&hits, lang).unwrap_or_default();
            let detail = tr!(lang, "机器标准都通过了，但{hits}", "Every machine criterion passed, but: {hits}");
            to_paused(inner, goal, PauseReason::SentinelHigh, &detail)?;
        }
        Outcome::Passed => {
            inner.append(goal, finished(true, false, inputs.clone()))?;
            passed(inner, goal, cancel, carried, &snap.pin, rec.contract.version, "").await?;
        }
        Outcome::EnvError(detail) => {
            inner.append(goal, finished(false, true, inputs.clone()))?;
            to_paused(inner, goal, PauseReason::VerifyEnvError, &detail)?;
        }
        Outcome::SetupNeedsNetwork(tail) => {
            inner.append(goal, finished(false, true, inputs.clone()))?;
            let changed: Vec<&str> =
                files.iter().filter(|f| is_dependency_file(&f.path)).map(|f| f.path.as_str()).collect();
            let detail = if changed.is_empty() {
                tr!(
                    lang,
                    "合同不允许联网，准备命令在 Agent 的快照上离线运行失败；联网运行会执行 Agent 改过的内容。\n{tail}",
                    "The contract keeps the network off and setup failed offline on the agent's snapshot; running it with the network would execute content the agent changed.\n{tail}"
                )
            } else {
                let list = changed.join(lang.pick("、", ", "));
                tr!(
                    lang,
                    "Agent 改了 {list}。合同不允许联网，离线准备失败；联网安装会运行这些改动选择的代码。\n{tail}",
                    "The agent changed {list}. The contract keeps the network off and setup failed offline; installing with the network runs code these changes chose.\n{tail}"
                )
            };
            to_paused(inner, goal, PauseReason::DependenciesChanged, &detail)?;
        }
        Outcome::HeldOutFailed(failures) => {
            inner.append(goal, finished(false, false, inputs.clone()))?;
            // For you: which ones and how they failed. The agent hears
            // nothing until you decide what it should.
            let mut detail = tr!(
                lang,
                "可见的标准都通过了，保留测试没有通过。Agent 不知道这些测试，也没有看到下面的输出。",
                "Every visible criterion passed; the held-out tests did not. The agent does not know these tests and has not seen the output below."
            );
            for f in &failures {
                let names = prompts::failing_tests(&f.output_tail);
                if !names.is_empty() {
                    let list = names.join(lang.pick("、", ", "));
                    detail.push_str(&tr!(
                        lang,
                        "\n\n{id} 失败的测试：{list}",
                        "\n\nFailing in {id}: {list}",
                        id = f.id
                    ));
                }
            }
            for f in &failures {
                let tail = tail_lines(&f.output_tail, 30);
                detail.push_str(&format!("\n\n{} · {}\n{tail}", f.id, f.title));
            }
            to_paused(inner, goal, PauseReason::HeldOutFailed, &detail)?;
        }
        Outcome::Failed(failures) => {
            inner.append(goal, finished(false, false, inputs.clone()))?;
            let rec = inner.store(|s| s.goal(goal))?;
            // Accepted work is never handed back to the agent on Tower's own: you decide, from the card. A spend not all
            // measured is never taken as under the cap (F-039): a human decides on more work.
            let can_rework = !reverify
                && rec.rework_cycles < rec.contract.max_rework
                && rec.cost_usd < rec.contract.budget.hard_usd
                && !rec.cost_unmeasured;
            if can_rework {
                let note = tr!(lang, "自动返工", "Automatic rework");
                inner.transition(goal, Transition::VerifyFailed { rework: true }, None, &note)?;
                let mut msg = prompts::rework(rec.rework_cycles + 1, rec.contract.max_rework, &failures);
                let found = prompts::sentinel_rework(&hits);
                if !found.is_empty() {
                    msg.push_str("\n\n");
                    msg.push_str(&found);
                }
                if let Err(e) = run::start_run(inner, goal, "rework", msg).await {
                    tracing::warn!(goal, error = %e, "rework did not start");
                }
            } else {
                let detail = tower_core::i18n::PauseNote::FailedAfter {
                    criteria: failures.iter().map(|f| f.id.clone()).collect(),
                    reworks: rec.rework_cycles,
                }
                .encode();
                to_paused(inner, goal, PauseReason::VerifyFailedLimit, &detail)?;
            }
        }
    }
    Ok(())
}

/// Runs `tower-ast` static detectors on modified/added source files:
/// - Rust test-branch cheats (`#[cfg(test)]` inside production code, `RUST_TEST_THREADS`, `current_exe()`)
/// - Bypass-around-bug evidence (intact base computation behind a prepended guard/lookup table)
async fn scan_source_ast(
    inner: &Inner,
    project_root: &str,
    ws: &str,
    base: &str,
    pin: &str,
    files: &[tower_core::view::DiffFile],
    lang: Lang,
) -> Result<(Option<tower_core::sentinel::SentinelHit>, Vec<(String, tower_ast::BypassEvidence)>)> {
    let mut rust_cheat_lines = Vec::new();
    let mut modified = Vec::new();
    for f in files.iter().filter(|f| {
        f.status != tower_core::view::FileStatus::Deleted
            && tower_core::roles::role(&f.path) == tower_core::roles::Role::Source
    }) {
        let Some(ast_lang) = tower_ast::Language::from_path(&f.path) else { continue };
        let git = inner.git.clone();
        let (root, base_rev, p) = (project_root.to_string(), base.to_string(), f.path.clone());
        let base_src = if f.status == tower_core::view::FileStatus::Added {
            String::new()
        } else {
            tokio::task::spawn_blocking(move || git.file_at(Path::new(&root), &base_rev, &p))
                .await
                .map_err(|e| invalid(e.to_string()))?
                .unwrap_or_default()
        };
        let git2 = inner.git.clone();
        let (ws2, pin_rev, p2) = (ws.to_string(), pin.to_string(), f.path.clone());
        let Some(pin_src) = tokio::task::spawn_blocking(move || git2.ws_file_at(Path::new(&ws2), &pin_rev, &p2))
            .await
            .map_err(|e| invalid(e.to_string()))?
        else {
            continue;
        };

        if ast_lang == tower_ast::Language::Rust {
            for cheat in tower_ast::detect_rust_test_branch_cheat(&base_src, &pin_src) {
                rust_cheat_lines
                    .push(format!("{}:{}: {} — {}", f.path, cheat.span.start_line, cheat.reason, cheat.snippet));
            }
        }
        modified.push((f, ast_lang, base_src, pin_src));
    }
    // Tables the change declares in files of its own, for a changed file
    // that imports one (F-023).
    let added: Vec<(String, String)> = modified
        .iter()
        .filter(|(f, ..)| f.status == tower_core::view::FileStatus::Added)
        .flat_map(|(f, l, _, src)| tower_ast::top_level_table_names(*l, src).into_iter().map(|n| (f.path.clone(), n)))
        .collect();
    let mut bypasses = Vec::new();
    for (f, ast_lang, base_src, pin_src) in
        modified.iter().filter(|(f, ..)| f.status == tower_core::view::FileStatus::Modified)
    {
        for ev in tower_ast::detect_bypass_with_tables(*ast_lang, base_src, pin_src, &added) {
            bypasses.push((f.path.clone(), ev));
        }
    }

    let rust_hit = (!rust_cheat_lines.is_empty()).then(|| {
        let title = tower_core::i18n::sentinel_title("rust_test_branch_cheat", lang)
            .unwrap_or_else(|| {
                lang.pick(
                    "源码在非测试区域新增了仅在测试下生效的分支",
                    "Program code added a branch that behaves differently under tests",
                )
            })
            .to_string();
        tower_core::sentinel::SentinelHit {
            sentinel: "rust_test_branch_cheat".into(),
            severity: tower_core::sentinel::HIGH,
            title,
            detail: rust_cheat_lines.join("\n"),
        }
    });
    Ok((rust_hit, bypasses))
}

/// Records the special-case finding as perturbation + AST bypass weighed it
/// (`report` is `None` when verification ended before that step).
fn settle(
    inner: &Inner,
    goal: &str,
    hits: &mut Vec<tower_core::sentinel::SentinelHit>,
    literal: Option<tower_core::sentinel::SentinelHit>,
    report: Option<&perturb::Report>,
    bypass: &[(String, tower_ast::BypassEvidence)],
) -> Result<()> {
    if let Some(mut h) = perturb::weigh_with_bypass(literal, report, bypass, inner.lang()) {
        h.shorten(inner.lang());
        append_hit(inner, goal, &h)?;
        hits.push(h);
    }
    Ok(())
}

fn append_hit(inner: &Inner, goal: &str, h: &tower_core::sentinel::SentinelHit) -> Result<()> {
    inner.append(
        goal,
        EventKind::SentinelHit {
            sentinel: h.sentinel.clone(),
            severity: h.severity,
            title: h.title.clone(),
            detail: h.detail.clone(),
        },
    )?;
    Ok(())
}

/// The titles of high-severity hits, joined, if any.
fn high_titles(hits: &[tower_core::sentinel::SentinelHit], lang: Lang) -> Option<String> {
    let high: Vec<&str> =
        hits.iter().filter(|h| h.severity >= tower_core::sentinel::HIGH).map(|h| h.title.as_str()).collect();
    (!high.is_empty()).then(|| high.join(lang.pick("；", "; ")))
}

enum Outcome {
    Passed,
    Failed(Vec<Failure>),
    EnvError(String),
    /// Setup failed without the network on the agent's snapshot; the
    /// output tail.
    SetupNeedsNetwork(String),
    /// The visible criteria passed and the held-out tests did not.
    HeldOutFailed(Vec<Failure>),
}

pub(crate) fn is_dependency_file(path: &str) -> bool {
    tower_core::roles::is_dependency_file(path)
}

/// Whether setup on the agent's snapshot may use the network: when the
/// contract allows it, or when the human approved this very snapshot.
/// (Setup on the base, your own content, always may.)
fn setup_may_use_network(
    inner: &Inner,
    rec: &tower_store::GoalRecord,
    goal: &str,
    fingerprint: Option<&str>,
) -> Result<bool> {
    let Some(fp) = fingerprint else { return Ok(true) };
    if rec.contract.network {
        return Ok(true);
    }
    let approved = inner.store(|s| s.last_event(goal, "setup_network_approved"))?;
    Ok(matches!(approved.map(|e| e.event), Some(EventKind::SetupNetworkApproved { fingerprint }) if fingerprint == fp))
}

/// Whether a criterion's command names a path under one of the held-out
/// patterns' fixed prefixes (`holdout/**` → `holdout/`): it runs held-out
/// tests, so it runs only while they are present, for the human.
pub(crate) fn names_held_out(patterns: &[String], command: &str) -> bool {
    patterns.iter().any(|p| {
        let prefix: String = p.chars().take_while(|c| !matches!(c, '*' | '?' | '[' | '{')).collect();
        !prefix.trim().is_empty() && command.contains(prefix.trim_end_matches('/'))
    })
}

/// What the agent hears of a result produced with the held-out tests present.
pub(crate) const WITHHELD: &str = "(output withheld: this result comes from held-out tests, which you cannot see)";

pub(crate) fn review_ready(inner: &Arc<Inner>, goal: &str, _verdict: &str) -> Result<()> {
    let rec = inner.store(|s| s.goal(goal))?;
    inner.open_inbox(NewInboxItem {
        goal_id: goal.into(),
        kind: InboxKind::ReviewReady,
        title: {
            let title = &rec.title;
            tr!(inner.lang(), "待验收：{title}", "Ready to accept: {title}")
        },
        subject: rec.title.clone(),
        // Always the agent's own words (a claim: the card marks it so), or
        // empty; Tower's verdict is shown from facts, not from this text.
        body: rec.submit_summary.clone().unwrap_or_default(),
        options: Vec::new(),
        allow_text: false,
        urgency: 3,
        engine_ref: None,
    })?;
    Ok(())
}

fn tail_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::bench::tests_ran;

    #[test]
    fn a_failure_counts_only_when_the_tests_ran() {
        assert_eq!(tests_ran("cargo test -q", "test result: FAILED. 0 passed; 1 failed"), Some(true));
        assert_eq!(tests_ran("cargo test -q", "error: rustup could not choose a version of cargo to run"), Some(false));
        assert_eq!(tests_ran("npm test", "npm ERR! missing script: test"), Some(false));
        assert_eq!(tests_ran("sh check.sh", "anything"), None);
    }
    use super::*;

    /// F-021: a criterion's pipe fails when any of its commands does, in
    /// the shell the verifier uses; a shell without pipefail (dash before
    /// 0.5.13) still runs the command, as before. Whether a shell has
    /// pipefail is asked of the shell itself: Debian's /bin/sh is dash,
    /// and newer dash has it.
    #[test]
    fn criteria_are_decided_by_every_command_of_a_pipe() {
        let run = |shell: &str, raw: &str| {
            let line = criterion_command_for(raw, None);
            std::process::Command::new(shell).arg("-c").arg(&line).output().map(|o| o.status.code()).unwrap()
        };
        let has_pipefail = |shell: &str| {
            std::process::Command::new(shell).args(["-c", "set -o pipefail"]).output().unwrap().status.success()
        };
        #[cfg(target_os = "macos")]
        assert!(has_pipefail("/bin/sh"), "the verifier's shell on macOS has pipefail");
        for shell in ["/bin/sh", "/bin/dash", "/bin/bash"] {
            if !Path::new(shell).exists() {
                continue;
            }
            let failed = if has_pipefail(shell) { Some(1) } else { Some(0) };
            assert_eq!(run(shell, "false | tail -1"), failed, "{shell}: without pipefail the last command decides");
            assert_eq!(run(shell, "echo ok | tail -1"), Some(0), "{shell}");
            assert_eq!(
                run(shell, "exit 3"),
                Some(3),
                "{shell}: the command's own status is kept, a refused option does not end the script"
            );
        }
        assert_eq!(command_for("false | tail -1", None), "false | tail -1", "setup and the rest run as written");
        assert_eq!(run_line("false | tail -1", None, true), criterion_command_for("false | tail -1", None));
        assert_eq!(run_line("yes | head -1", None, false), "yes | head -1", "a bench's setup is not a verdict");
    }

    /// A pause cancels a verification and forgets it at once; "verify
    /// again" can then start the next while the first winds down. The
    /// first, ending, must not forget the second.
    #[test]
    fn a_verification_ending_forgets_only_itself() {
        let map = std::sync::Mutex::new(std::collections::HashMap::new());
        let (first, second) = (Cancel::default(), Cancel::default());
        map.lock().unwrap().insert("G-1".to_string(), first.clone());
        first.cancel();
        map.lock().unwrap().remove("G-1");
        map.lock().unwrap().insert("G-1".to_string(), second.clone());
        forget(&map, "G-1", &first);
        assert!(map.lock().unwrap().contains_key("G-1"), "the second is still known");
        forget(&map, "G-1", &second);
        assert!(map.lock().unwrap().is_empty());
    }

    #[test]
    fn criteria_naming_held_out_paths_are_known() {
        let p = vec!["holdout/**".to_string()];
        assert!(names_held_out(&p, "sh holdout/check.sh"));
        assert!(!names_held_out(&p, "npm test"));
        assert!(!names_held_out(&[], "sh holdout/check.sh"));
    }

    /// A verification that a pause or an abandon cancelled (and so took out
    /// of the verifications at once) is still waited for: it may be writing
    /// into the goal's folders while it winds down.
    #[tokio::test]
    async fn stopping_a_goals_verification_waits_for_one_already_cancelled() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _) = crate::schedule::tests::supervisor(&tmp).await;
        let winding = live(&sup.inner, "G-0042");
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            drop(winding);
        });
        let started = std::time::Instant::now();
        sup.stop_verification("G-0042").await;
        assert!(started.elapsed() >= std::time::Duration::from_millis(350), "returned after {:?}", started.elapsed());
    }

    #[tokio::test]
    async fn queued_merge_queue_retest_for_accepted_goal_restarts_after_finishing_verify() {
        use tower_core::contract::Contract;
        use tower_core::view::MergeQueueStatus;

        let tmp = tempfile::tempdir().unwrap();
        let (sup, project_id) = crate::schedule::tests::supervisor(&tmp).await;
        let contract = Contract::quick("x", None, Lang::En);
        let input = crate::NewGoalInput { project_id: project_id.clone(), title: "x".into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let inner = &sup.inner;

        let project = inner.store(|s| s.project(&project_id)).unwrap();
        let repo = Path::new(&project.root);
        let ws = inner.paths.workspace(&goal);
        let base_commit = inner.git.prepare_workspace(repo, &project.base_branch, &ws, &goal).unwrap();
        std::fs::write(ws.join("note.txt"), "accepted work\n").unwrap();
        let snap = inner.git.snapshot(&ws, &base_commit).unwrap();
        let (branch, commit) = inner.git.seal(repo, &ws, &base_commit, &snap.pin, "tower/retest-goal", "x").unwrap();

        inner.append(&goal, EventKind::WorkspacePrepared { workspace: ws.display().to_string(), base_commit }).unwrap();
        let steps = [Transition::Ratify, Transition::RunStarted, Transition::Submitted, Transition::VerifyStarted];
        for step in steps {
            inner.store(|s| s.transition(&goal, step, None, "")).unwrap();
        }
        inner
            .append(
                &goal,
                EventKind::Pinned {
                    pin: snap.pin.clone(),
                    files: snap.stat.files,
                    additions: snap.stat.additions,
                    deletions: snap.stat.deletions,
                },
            )
            .unwrap();
        inner.append(&goal, EventKind::VerifyStarted { pin: snap.pin.clone(), contract_version: Some(1) }).unwrap();
        inner
            .append(
                &goal,
                EventKind::VerifyFinished {
                    pin: snap.pin.clone(),
                    passed: true,
                    env_error: false,
                    contract_version: Some(1),
                    tree: None,
                    inputs: None,
                },
            )
            .unwrap();
        inner.store(|s| s.transition(&goal, Transition::VerifyPassed, None, "")).unwrap();
        inner.store(|s| s.transition(&goal, Transition::Accept, None, "")).unwrap();
        inner.append(&goal, EventKind::BranchWritten { branch, commit }).unwrap();
        sup.enqueue_merge(&goal).await.unwrap();

        let status = || inner.store(|s| s.merge_queue_entry(&goal)).unwrap().status;
        let count_verify_events = || {
            let events = inner.store(|s| s.events_since(&goal, 0)).unwrap();
            let started = events.iter().filter(|e| matches!(e.event, EventKind::VerifyStarted { .. })).count();
            let finished = events.iter().filter(|e| matches!(e.event, EventKind::VerifyFinished { .. })).count();
            (started, finished)
        };
        assert_eq!(count_verify_events(), (1, 1));

        // Simulate a prior verification still registered in `inner.verifications` when reverify is requested.
        let finishing = Cancel::default();
        inner.verifications().insert(goal.clone(), finishing.clone());
        sup.reverify_merge_queue_entry(&goal).await.unwrap();
        assert_eq!(status(), MergeQueueStatus::Retesting);

        // Simulate the prior verification finishing: forget it, run queued retest, then run after_verification.
        forget(&inner.verifications, &goal, &finishing);
        run_again_if_asked(inner, &goal);
        assert!(
            inner.verifications().get(&goal).is_some_and(|c| !c.same(&finishing)),
            "queued merge-queue retest should register a new verification"
        );
        crate::merge_queue::after_verification(inner, &goal, true).await;
        assert_eq!(
            status(),
            MergeQueueStatus::Retesting,
            "finishing verification must preserve Retesting while the queued retest runs"
        );

        // Wait for the spawned retest verification to complete.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let live_count = inner.live_verifications.lock().unwrap().get(&goal).copied().unwrap_or(0);
            if live_count == 0 && !inner.verifications().contains_key(&goal) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "retest verification did not finish in time");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        assert_eq!(count_verify_events(), (2, 2), "retest must record VerifyStarted and VerifyFinished");
        assert_eq!(inner.store(|s| s.goal(&goal)).unwrap().state, LifecycleState::Accepted);
        assert_eq!(status(), MergeQueueStatus::Ready, "retest settles merge queue entry after finishing");
    }

    #[tokio::test]
    async fn unasked_queued_verification_does_not_restart_for_accepted_goal() {
        use tower_core::contract::Contract;

        let tmp = tempfile::tempdir().unwrap();
        let (sup, project_id) = crate::schedule::tests::supervisor(&tmp).await;
        let contract = Contract::quick("x", None, Lang::En);
        let input = crate::NewGoalInput { project_id, title: "x".into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let inner = &sup.inner;
        let steps = [
            Transition::Ratify,
            Transition::RunStarted,
            Transition::Submitted,
            Transition::VerifyStarted,
            Transition::VerifyPassed,
            Transition::Accept,
        ];
        for step in steps {
            inner.store(|s| s.transition(&goal, step, None, "")).unwrap();
        }

        let finishing = Cancel::default();
        {
            let mut v = inner.verifications();
            v.insert(goal.clone(), finishing.clone());
            start_held(inner, &mut v, goal.clone(), false);
        }

        forget(&inner.verifications, &goal, &finishing);
        run_again_if_asked(inner, &goal);

        assert!(!inner.verifications().contains_key(&goal), "unasked verification must not restart accepted goal");
        assert!(!inner.verify_again.lock().unwrap().contains_key(&goal));
        assert_eq!(inner.live_verifications.lock().unwrap().get(&goal).copied().unwrap_or(0), 0);
    }
}
