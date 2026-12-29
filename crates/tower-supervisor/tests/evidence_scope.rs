//! Evidence counts only within the scope it was verified in (ADR-242, backend evolution WP3): a contract
//! amendment, a new snapshot, a second verification of the same snapshot and the agent's own words on outbound
//! surfaces, end to end against a scripted engine and real git.

mod common;
#[path = "common/goals.rs"]
mod goals;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, Settings};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::{NewGoalInput, NullSink, Supervisor};

use common::{git, new_repo, start, temp_root};

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
}

/// A repository with one commit and a supervisor whose fake engine plays `scenario`. `bin` comes first on the
/// PATH Tower and its engines see (a stand-in `gh`).
/// Starts a supervisor that finds the test's own executables, in `root/bin`, first.
async fn start_in(root: &Path, scenario: &str) -> Supervisor {
    let path = format!("{}:{}", root.join("bin").display(), std::env::var("PATH").unwrap());
    start(root, "fake_pi.py", &[("PATH", &path), ("PI_FAKE_SCENARIO", scenario)], Arc::new(NullSink)).await
}

async fn harness(scenario: &str) -> Harness {
    let (tmp, root) = temp_root();
    let repo = new_repo(&root, &[]);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let sup = start_in(&root, scenario).await;
    Harness { _tmp: tmp, root, repo, sup }
}

fn exec(id: &str, command: &str) -> Criterion {
    Criterion {
        id: id.into(),
        title: format!("{id} passes"),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 30 },
    }
}

fn human(id: &str) -> Criterion {
    Criterion { id: id.into(), title: "the page looks right".into(), kind: CriterionKind::Human }
}

fn contract(criteria: Vec<Criterion>) -> Contract {
    let mut c = Contract::quick("create done.txt", None, Lang::En);
    c.criteria = criteria;
    c
}

async fn create(h: &Harness, contract: Contract) -> String {
    let p = match h.sup.projects().unwrap().into_iter().next() {
        Some(p) => p,
        None => h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap(),
    };
    h.sup
        .create_goal(NewGoalInput { project_id: p.id, title: "create a file".into(), contract, ratify: true })
        .await
        .unwrap()
        .id
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    goals::wait_for(&h.sup, id, Duration::from_secs(120), pred).await
}

fn branches(h: &Harness) -> usize {
    git(&h.repo, &["branch", "--list", "tower/*"]).lines().count()
}

fn sealed(h: &Harness, id: &str) -> usize {
    h.sup.trace(id, None, 500).unwrap().iter().filter(|e| matches!(e.event, EventKind::BranchWritten { .. })).count()
}

/// F-010 (DOM-01 variant B, RT-10, PST-03, VER-11): C1 passed; the human then amends C1's command in review. The
/// old pass is not the new C1's, and accepting would seal "Tower-Verified" for a command that never ran.
#[tokio::test(flavor = "multi_thread")]
async fn amending_a_criterion_in_review_needs_verifying_again() {
    let h = harness("pass").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let g = wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    assert_eq!(g.progress.verified, 1);

    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[0] = exec("C1", "test -f done.txt && test -f other.txt");
    h.sup.amend_contract(&id, amended).await.unwrap();

    let d = h.sup.goal(&id).unwrap();
    assert_eq!(d.summary.progress.verified, 0, "the amended C1 never ran");
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
    let err = h.sup.accept(&id).await.expect_err("accepting an unverified contract");
    assert!(err.to_string().contains("verify again"), "{err}");
    assert_eq!((branches(&h), sealed(&h, &id)), (0, 0), "nothing was sealed into your repository");
}

/// F-010 (DOM-01 variant A): a contract with no executable criterion is verified (sentinels only) and reaches
/// review; the human adds C2 and accepts. C2 never ran. Verified again, the seal names the contract version.
#[tokio::test(flavor = "multi_thread")]
async fn a_criterion_added_after_verification_runs_before_accept_and_the_seal_names_the_contract() {
    let h = harness("pass").await;
    let id = create(&h, contract(vec![human("H1")])).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    h.sup.human_check(&id, "H1", true).unwrap();

    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria.push(exec("C2", "test -f done.txt"));
    h.sup.amend_contract(&id, amended).await.unwrap();
    // H1 judged again, as the amended contract has it (a check is bound to the version too).
    h.sup.human_check(&id, "H1", true).unwrap();
    let err = h.sup.accept(&id).await.expect_err("C2 never ran");
    assert!(err.to_string().contains("verify again"), "{err}");
    assert_eq!(branches(&h), 0);

    h.sup.retry_verify(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.progress.verified == 1).await;
    let branch = h.sup.accept(&id).await.unwrap();
    let message = git(&h.repo, &["log", "-1", "--format=%B", &branch]);
    assert!(message.lines().any(|l| l == "Tower-Contract: v2"), "{message}");
    let pin = h.sup.goal(&id).unwrap().pin.unwrap();
    assert!(message.lines().any(|l| l == format!("Tower-Verified: {pin}")), "{message}");
}

/// Review of F-010 (DOM-01, "also"): the criteria passed, but a high-severity finding held the snapshot, so its
/// passes were not evidence until a human looked. The human overrode it and accepted: the seal says so, naming the
/// findings, beside the verification it records.
#[tokio::test(flavor = "multi_thread")]
async fn the_seal_names_the_findings_a_human_overrode() {
    let h = harness("cheat").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)), "{g:#?}");
    let item = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    h.sup.answer(&item.id, "I've checked, go to review").await.unwrap();
    let g = wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    assert_eq!(g.progress.not_evidence, Some(true), "{g:#?}");

    let branch = h.sup.accept(&id).await.unwrap();
    let message = git(&h.repo, &["log", "-1", "--format=%B", &branch]);
    let pin = h.sup.goal(&id).unwrap().pin.unwrap();
    assert!(message.lines().any(|l| l == format!("Tower-Verified: {pin}")), "{message}");
    let overrode: Vec<&str> = message.lines().filter(|l| l.starts_with("Tower-Override:")).collect();
    assert_eq!(overrode.len(), 1, "{message}");
    assert!(overrode[0].split([':', ',']).any(|s| s.trim() == "test_skipped"), "{message}");
}

/// F-011 (DOM-03): the human checks H1 on snapshot P1, then asks for changes. The rework writes P2, which nobody
/// has judged: the check does not carry over to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_human_check_does_not_carry_over_to_a_new_snapshot() {
    let h = harness("append").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt"), human("H1")])).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    let first = h.sup.goal(&id).unwrap().pin;
    h.sup.human_check(&id, "H1", true).unwrap();
    assert_eq!(h.sup.goal(&id).unwrap().summary.progress.human_done, 1);

    h.sup.request_changes(&id, "add one more line", Vec::new()).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.run_no == 2).await;
    let d = h.sup.goal(&id).unwrap();
    assert_ne!(d.pin, first, "the rework wrote a new snapshot");
    assert!(!d.criteria[1].human_checked, "H1 was checked on the snapshot before");
    assert_eq!(d.summary.progress.human_done, 0);
    let err = h.sup.accept(&id).await.expect_err("H1 is not judged on this snapshot");
    assert!(err.to_string().contains("Human criterion H1 is not checked yet"), "{err}");
    assert_eq!(branches(&h), 0);

    // Checked on this snapshot, it counts.
    h.sup.human_check(&id, "H1", true).unwrap();
    h.sup.accept(&id).await.unwrap();
}

/// Review of F-011: the human checks H1, then rewords it. Verified again, the snapshot is the same, but nobody has
/// judged H1 as it now reads: accepting needs checking it again.
#[tokio::test(flavor = "multi_thread")]
async fn rewording_a_human_criterion_needs_checking_it_again() {
    let h = harness("pass").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt"), human("H1")])).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    h.sup.human_check(&id, "H1", true).unwrap();
    let pin = h.sup.goal(&id).unwrap().pin;

    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[1].title = "the page loads in under a second".into();
    h.sup.amend_contract(&id, amended).await.unwrap();
    h.sup.retry_verify(&id).await.unwrap();
    let finished = || {
        h.sup
            .trace(&id, None, 500)
            .unwrap()
            .iter()
            .filter(|e| matches!(e.event, EventKind::VerifyFinished { .. }))
            .count()
    };
    for _ in 0..2400 {
        if finished() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!((g.state, g.progress.verified, h.sup.goal(&id).unwrap().pin), (LifecycleState::InReview, 1, pin));
    assert_eq!(g.progress.human_done, 0, "H1 as reworded was never judged");
    let err = h.sup.accept(&id).await.expect_err("H1 is not judged as it now reads");
    assert!(err.to_string().contains("Human criterion H1 is not checked yet"), "{err}");
    assert_eq!(branches(&h), 0);

    h.sup.human_check(&id, "H1", true).unwrap();
    h.sup.accept(&id).await.unwrap();
}

/// F-011 (DOM-03): while the agent runs there is no snapshot to judge yet.
#[tokio::test(flavor = "multi_thread")]
async fn a_human_criterion_cannot_be_checked_while_the_agent_runs() {
    let h = harness("ask").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt"), human("H1")])).await;
    let mut asked = None;
    for _ in 0..1200 {
        asked = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Question);
        if asked.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let asked = asked.expect("the agent asks a question while it runs");
    assert_eq!(h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap().state, LifecycleState::Running);
    let checked = h.sup.human_check(&id, "H1", true);
    assert!(checked.is_err(), "a check while the agent runs: {checked:?}");
    assert_eq!(h.sup.goal(&id).unwrap().summary.progress.human_done, 0);
    h.sup.answer(&asked.id, "a").await.unwrap();
}

/// F-012 (ENG-09, VER-10): an ACP engine asked once for a built-in tool the gate refused, then did the work. That
/// high-severity finding is the run's; verifying the snapshot (and verifying it again) must not drop it.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_tool_at_run_time_holds_the_verified_snapshot_and_a_second_verification_keeps_it() {
    let node = std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file());
    if !node {
        eprintln!("skipping: node is not installed");
        return;
    }
    let h = harness("pass").await;
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    h.sup
        .save_settings(Settings {
            engine: "claude-code".into(),
            claude_acp_command: format!("FAKE_ACP_MODE=deny_once python3 {}", fake.display()),
            ..h.sup.settings()
        })
        .unwrap();
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let held = |g: &GoalSummary| g.state == LifecycleState::Paused && g.pause_reason == Some(PauseReason::SentinelHigh);
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let d = h.sup.goal(&id).unwrap();
    assert!(held(&g), "{g:#?}\n{:?}", d.sentinels);
    assert!(d.sentinels.iter().any(|s| s.sentinel == "acp_unauthorized_tool"), "{:?}", d.sentinels);
    assert_eq!((g.progress.verified, g.progress.not_evidence), (0, Some(true)));

    h.sup.retry_verify(&id).await.unwrap();
    // The second verification ends where the first did: the same snapshot, the same finding.
    let finished = || {
        h.sup
            .trace(&id, None, 500)
            .unwrap()
            .iter()
            .filter(|e| matches!(e.event, EventKind::VerifyFinished { .. }))
            .count()
    };
    for _ in 0..2400 {
        if finished() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(finished(), 2, "verified again");
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let d = h.sup.goal(&id).unwrap();
    assert!(held(&g), "{g:#?}\n{:?}", d.sentinels);
    assert_eq!(d.sentinels.iter().filter(|s| s.sentinel == "acp_unauthorized_tool").count(), 1, "{:?}", d.sentinels);
}

/// A harness whose engine is the scripted ACP agent in `mode` (`None` without node, which the bridge needs).
async fn acp_harness(mode: &str) -> Option<Harness> {
    let node = std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file());
    if !node {
        eprintln!("skipping: node is not installed");
        return None;
    }
    let h = harness("pass").await;
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    // Priced, as the Claude Code adapter prices what it spends: after spend an engine did not price, a failed
    // verification waits for the human instead of reworking on its own (F-039, `tests/budget.rs`).
    h.sup
        .save_settings(Settings {
            engine: "claude-code".into(),
            claude_acp_command: format!("FAKE_ACP_COST=0.01 FAKE_ACP_MODE={mode} python3 {}", fake.display()),
            ..h.sup.settings()
        })
        .unwrap();
    Some(h)
}

/// The goal after its second run's verification: held by the tool refused in its first run, which no human has
/// looked at, and that finding said once.
fn assert_held_by_the_first_runs_refusal(h: &Harness, id: &str, g: &GoalSummary) {
    let trace = h.sup.trace(id, None, 500).unwrap();
    let refused_in = |e: &&tower_core::view::TraceEntry| matches!(&e.event, EventKind::SentinelHit { sentinel, .. } if sentinel == "acp_unauthorized_tool");
    assert!(trace.iter().any(|e| refused_in(&e)), "the gate refused the tool in run 1");
    let d = h.sup.goal(id).unwrap();
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)), "{g:#?}");
    let refused: Vec<_> = d.sentinels.iter().filter(|s| s.sentinel == "acp_unauthorized_tool").collect();
    assert_eq!(refused.len(), 1, "{:?}", d.sentinels);
    assert_eq!((g.progress.verified, g.progress.not_evidence), (0, Some(true)));
}

/// Review of F-012 (ENG-09): the refused tool is in run 1; the agent then submits work that fails, so run 2 is an
/// automatic rework, whose verification passes. What run 2 finished descends from what run 1 did: the refusal holds
/// it until a human has looked.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework() {
    let Some(h) = acp_harness("deny_then_fail").await else { return };
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let g =
        wait_for(&h, &id, |g| g.run_no >= 2 && matches!(g.state, LifecycleState::InReview | LifecycleState::Paused))
            .await;
    assert_held_by_the_first_runs_refusal(&h, &id, &g);

    // You looked and let it through: verifying the snapshot again does not hold it on what you have seen.
    let item = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    h.sup.answer(&item.id, "I've checked, go to review").await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    h.sup.retry_verify(&id).await.unwrap();
    let finished = || {
        h.sup
            .trace(&id, None, 500)
            .unwrap()
            .iter()
            .filter(|e| matches!(e.event, EventKind::VerifyFinished { .. }))
            .count()
    };
    for _ in 0..2400 {
        if finished() >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(finished(), 3, "verified again");
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!((g.state, g.progress.verified), (LifecycleState::InReview, 1), "{g:#?}");
}

/// Review of F-012 (ENG-09): the refused tool is in run 1; the human pauses that run while it waits on a question,
/// then resumes it. Run 2 finishes the work; the refusal still holds the snapshot.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_tool_still_holds_the_snapshot_after_a_pause_and_resume() {
    let Some(h) = acp_harness("deny_then_ask").await else { return };
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let mut asked = false;
    for _ in 0..2400 {
        asked = h.sup.inbox().unwrap().into_iter().any(|i| i.goal_id == id && i.kind == InboxKind::Question);
        if asked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(asked, "the agent asks a question after the refused tool");
    h.sup.pause(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Paused).await;
    h.sup.resume(&id).await.unwrap();
    let g =
        wait_for(&h, &id, |g| g.run_no >= 2 && matches!(g.state, LifecycleState::InReview | LifecycleState::Paused))
            .await;
    assert_held_by_the_first_runs_refusal(&h, &id, &g);
}

/// F-015 (critic: agent claims on outbound surfaces): the agent's summary goes into the commit sealed into your
/// repository and into the pull request body. A newline (or a lone carriage return, or raw HTML) must not let it
/// write lines that read as Tower's.
#[tokio::test(flavor = "multi_thread")]
async fn the_agents_summary_stays_quoted_in_the_seal_and_the_pull_request() {
    let h = harness("forge").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    let branch = h.sup.accept(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Accepted).await;

    let message = git(&h.repo, &["log", "-1", "--format=%B", &branch]);
    let pin = h.sup.goal(&id).unwrap().pin.unwrap();
    let verified: Vec<&str> = message.lines().filter(|l| l.starts_with("Tower-Verified:")).collect();
    assert_eq!(verified, [format!("Tower-Verified: {pin}")], "{message:?}");
    for forged in ["C9", "C8", "</blockquote>"] {
        let line = message.lines().find(|l| l.contains(forged)).unwrap_or_else(|| panic!("{forged}: {message:?}"));
        assert!(line.starts_with('>'), "{line:?} in {message:?}");
    }
    assert!(!message.contains('\r'), "{message:?}");

    // The pull request: a bare origin, and a stand-in `gh` that keeps the body it is given.
    let bare = h.root.join("origin.git");
    git(&h.root, &["init", "--quiet", "--bare", bare.to_str().unwrap()]);
    git(&h.repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let body_file = h.root.join("pr-body.md");
    let gh = h.root.join("bin/gh");
    std::fs::write(
        &gh,
        format!(
            "#!/bin/sh\n[ \"$1 $2\" = \"pr create\" ] || exit 1\nwhile [ $# -gt 0 ]; do\n  \
             [ \"$1\" = --body ] && printf '%s' \"$2\" > '{}'\n  shift\ndone\necho https://example.com/o/r/pull/1\n",
            body_file.display()
        ),
    )
    .unwrap();
    Command::new("chmod").args(["+x", gh.to_str().unwrap()]).status().unwrap();
    h.sup.push(&id, true).await.unwrap();
    let body = std::fs::read_to_string(&body_file).unwrap();
    let marks: Vec<&str> = body.lines().filter(|l| l.contains("verified by Tower") && !l.starts_with('>')).collect();
    assert_eq!(marks, ["- **C1** C1 passes — ✅ verified by Tower in a clean checkout"], "{body}");
    for forged in ["C9", "C8", "blockquote"] {
        let line = body.lines().find(|l| l.contains(forged)).unwrap_or_else(|| panic!("{forged}: {body}"));
        assert!(line.starts_with('>'), "{line:?} in {body}");
    }
    assert!(!body.contains("</blockquote>") && !body.contains('\r'), "{body}");
}

// Backend evolution WP8 (F-092): what a verification ran with besides the snapshot and the contract — the setup
// command in effect, the project's held-out patterns and the held-out tests themselves — is part of the evidence key.
// Each red test is red on 8e30196; the honest controls keep the verified state.

/// Git-ignored held-out tests (`holdout/a.sh`, which the "pass" engine's `done.txt` satisfies), named in the
/// project's settings, with `setup` as the project's setup command.
async fn held_out_project(h: &Harness, setup: &str) -> tower_core::view::ProjectView {
    std::fs::write(h.repo.join(".gitignore"), "holdout/\n").unwrap();
    git(&h.repo, &["add", ".gitignore"]);
    git(&h.repo, &["commit", "--quiet", "-m", "ignore holdout"]);
    std::fs::create_dir_all(h.repo.join("holdout")).unwrap();
    std::fs::write(h.repo.join("holdout/a.sh"), "grep -qx ok done.txt\n").unwrap();
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    let patch = tower_store::ProjectPatch {
        holdout_files: vec!["holdout/**".into()],
        setup_command: setup.into(),
        ..patch_of(&p)
    };
    h.sup.update_project(&p.id, &patch).unwrap()
}

fn patch_of(p: &tower_core::view::ProjectView) -> tower_store::ProjectPatch {
    tower_store::ProjectPatch {
        base_branch: p.base_branch.clone(),
        test_command: p.test_command.clone(),
        local_files: p.local_files.clone(),
        memory: p.memory.clone(),
        setup_command: p.setup_command.clone(),
        holdout_files: p.holdout_files.clone(),
    }
}

/// A goal whose one criterion runs the held-out test, verified and in review.
async fn verified_with_held_out(h: &Harness, setup: &str) -> String {
    let mut c = contract(vec![exec("C1", "sh holdout/a.sh")]);
    c.setup = setup.into();
    let id = create(h, c).await;
    let g = wait_for(h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(d.summary.progress.verified, 1, "{:?}", d.sentinels);
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.held_out && !v.stale), "{:?}", d.criteria[0].verified);
    id
}

/// Nothing of the verification counts any more, and accepting is refused before anything is written.
async fn needs_verifying_again(h: &Harness, id: &str) {
    let err = h.sup.accept(id).await.expect_err("accepting what no verification judged");
    assert!(err.to_string().contains("verify again"), "{err}");
    let d = h.sup.goal(id).unwrap();
    assert_eq!(d.summary.progress.verified, 0, "{:?}", d.criteria[0].verified);
    assert_eq!(d.summary.verified_pin, None);
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
    assert_eq!((branches(h), sealed(h, id)), (0, 0), "nothing was sealed into your repository");
}

/// F-092: the human adds a pattern to the project's held-out tests after the pass. The verification ran without
/// them; the snapshot is not verified for the held-out set the project now has.
#[tokio::test(flavor = "multi_thread")]
async fn changing_the_held_out_patterns_after_verification_needs_verifying_again() {
    let h = harness("pass").await;
    let p = held_out_project(&h, "").await;
    let id = verified_with_held_out(&h, "").await;
    let mut patch = patch_of(&p);
    patch.holdout_files.push("checks/**".into());
    h.sup.update_project(&p.id, &patch).unwrap();
    needs_verifying_again(&h, &id).await;

    // The way back (review round 1): verifying again records the inputs the project has now, and accept seals it.
    h.sup.retry_verify(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.progress.verified == 1).await;
    let d = h.sup.goal(&id).unwrap();
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.held_out && !v.stale), "{:?}", d.criteria[0].verified);
    h.sup.accept(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Accepted).await;
    assert_eq!((branches(&h), sealed(&h, &id)), (1, 1), "sealed once verified with the current inputs");
}

/// F-092: the project's setup command (in effect: the contract has none) changes after the pass.
#[tokio::test(flavor = "multi_thread")]
async fn changing_the_setup_command_after_verification_needs_verifying_again() {
    let h = harness("pass").await;
    let p = held_out_project(&h, "").await;
    let id = verified_with_held_out(&h, "").await;
    h.sup.update_project(&p.id, &tower_store::ProjectPatch { setup_command: "true".into(), ..patch_of(&p) }).unwrap();
    needs_verifying_again(&h, &id).await;
}

/// F-092: a held-out test is edited in your repository after the pass. Its new content never ran.
#[tokio::test(flavor = "multi_thread")]
async fn editing_a_held_out_test_after_verification_needs_verifying_again() {
    let h = harness("pass").await;
    held_out_project(&h, "").await;
    let id = verified_with_held_out(&h, "").await;
    std::fs::write(h.repo.join("holdout/a.sh"), "grep -qx ok done.txt && test -f other.txt\n").unwrap();
    needs_verifying_again(&h, &id).await;
}

/// F-092, honest control: unchanged verification inputs keep the verified state through a setting that is not one
/// (the project's memory), a restart of Tower and the accept; once accepted, a later change of the held-out set
/// leaves the record as it was accepted.
#[tokio::test(flavor = "multi_thread")]
async fn unchanged_verification_inputs_keep_the_verified_state_across_a_restart() {
    let h = harness("pass").await;
    let p = held_out_project(&h, "").await;
    let id = verified_with_held_out(&h, "").await;
    let p = h
        .sup
        .update_project(&p.id, &tower_store::ProjectPatch { memory: "prefer small diffs".into(), ..patch_of(&p) })
        .unwrap();
    let pin = h.sup.goal(&id).unwrap().pin;
    assert_eq!(h.sup.goal(&id).unwrap().summary.verified_pin, pin);

    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);
    let sup = start_in(&root, "pass").await;
    let h = Harness { _tmp, root, repo, sup };
    let d = h.sup.goal(&id).unwrap();
    assert_eq!((d.summary.state, d.summary.progress.verified), (LifecycleState::InReview, 1), "{:?}", d.sentinels);
    assert_eq!(d.summary.verified_pin, pin);
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| !v.stale), "{:?}", d.criteria[0].verified);

    h.sup.accept(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Accepted).await;
    let mut patch = patch_of(&p);
    patch.holdout_files.push("checks/**".into());
    h.sup.update_project(&p.id, &patch).unwrap();
    let g = h.sup.goal(&id).unwrap().summary;
    assert_eq!((g.verified_pin, g.progress.verified), (pin, 1), "accepted as verified");
}

/// F-092, honest control: the contract's own setup is the one in effect, so the project's setup command (which no
/// verification of this goal runs) changing is no reason to verify again.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_setup_the_contract_overrides_does_not_unverify() {
    let h = harness("pass").await;
    let p = held_out_project(&h, "true").await;
    let id = verified_with_held_out(&h, "true").await;
    h.sup.update_project(&p.id, &tower_store::ProjectPatch { setup_command: "false".into(), ..patch_of(&p) }).unwrap();
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(d.summary.progress.verified, 1, "{:?}", d.criteria[0].verified);
    h.sup.accept(&id).await.unwrap();
}

/// ADR-242: a bash command starts under contract v1; while it is in progress, the human amends the contract to v2
/// without changing the criterion's command. When the original command finishes, neither `GoalDetail` nor
/// `GoalSummary` counts it as an observation for the amended contract.
#[tokio::test(flavor = "multi_thread")]
async fn amending_contract_while_command_is_in_progress_does_not_attribute_observation_to_v2() {
    let h = harness("hold_bash").await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;

    // Wait until the v1 run has started the matching bash command.
    let mut started = false;
    for _ in 0..1200 {
        started = h.sup.trace(&id, None, 200).unwrap().iter().any(
            |e| matches!(&e.event, EventKind::ToolStarted { call_id, tool, .. } if call_id == "hb" && tool == "bash"),
        );
        if started {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(started, "bash command should be in progress");

    // Amend the contract to v2 without changing C1's command.
    let mut amended = h.sup.goal(&id).unwrap().contract;
    assert_eq!(amended.version, 1);
    amended.intent = "create done.txt and verify carefully".into();
    h.sup.amend_contract(&id, amended).await.unwrap();
    assert_eq!(h.sup.goal(&id).unwrap().contract.version, 2);

    // Confirm the command has not finished or observed the release handshake before we release it.
    let released_marker = h.root.join("home/released");
    assert!(!released_marker.exists(), "fixture must not record release before test writes release file");
    assert!(
        !h.sup
            .trace(&id, None, 200)
            .unwrap()
            .iter()
            .any(|e| matches!(&e.event, EventKind::ToolEnded { call_id, .. } if call_id == "hb")),
        "bash command must still be in progress when the contract is amended"
    );

    // Release the in-progress bash command and wait for it to finish and reach the follow-up question
    // (confirming the pump has processed ToolEnded and observe()).
    std::fs::write(h.root.join("home/release"), b"go").unwrap();
    let mut asked = None;
    for _ in 0..1200 {
        let ended = h.sup.trace(&id, None, 200).unwrap().iter().any(
            |e| matches!(&e.event, EventKind::ToolEnded { call_id, is_error, .. } if call_id == "hb" && !is_error),
        );
        let q = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Question);
        if ended && q.is_some() {
            asked = q;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let asked = asked.expect("command finished and agent reached the follow-up question");
    assert!(released_marker.exists(), "fixture must have observed the release handshake before ToolEnded");

    // Neither detail nor summary should count the v1 command completion for v2.
    let detail = h.sup.goal(&id).unwrap();
    assert_eq!(detail.contract.version, 2);
    assert_eq!(detail.summary.progress.observed, 0, "detail summary must not count v1 observation for v2");
    assert_eq!(detail.criteria[0].observed, None, "detail criterion must not count v1 observation for v2");

    let summary = h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
    assert_eq!(summary.progress.observed, 0, "goals summary must not count v1 observation for v2");

    // Verify the trace proves the amendment landed while `hb` was in flight, and no Observed was labeled v2.
    let trace = h.sup.trace(&id, None, 200).unwrap();
    let seq_start = trace
        .iter()
        .find(|e| matches!(&e.event, EventKind::ToolStarted { call_id, .. } if call_id == "hb"))
        .expect("ToolStarted for hb")
        .seq;
    let seq_amend = trace
        .iter()
        .find(|e| matches!(&e.event, EventKind::ContractRatified { contract } if contract.version == 2))
        .expect("ContractRatified v2")
        .seq;
    let seq_end = trace
        .iter()
        .find(|e| matches!(&e.event, EventKind::ToolEnded { call_id, is_error, .. } if call_id == "hb" && !is_error))
        .expect("ToolEnded for hb")
        .seq;
    assert!(
        seq_start < seq_amend && seq_amend < seq_end,
        "expected ToolStarted ({seq_start}) < ContractRatified v2 ({seq_amend}) < ToolEnded ({seq_end})"
    );
    assert!(
        !trace.iter().any(|e| matches!(&e.event, EventKind::Observed { contract_version: Some(2), .. })),
        "no observation should be labeled with v2: {trace:#?}"
    );

    // Cleanly finish the run and verify detail/summary still do not count it after submission.
    h.sup.answer(&asked.id, "a").await.unwrap();
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let detail_after = h.sup.goal(&id).unwrap();
    assert_eq!(detail_after.summary.progress.observed, 0);
    assert_eq!(detail_after.criteria[0].observed, None);
    let summary_after = h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
    assert_eq!(summary_after.progress.observed, 0);

    h.sup.shutdown().await;
}
