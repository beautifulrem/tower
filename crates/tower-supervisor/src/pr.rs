//! After acceptance: pushing the branch, opening a pull request, following
//! its checks, sending CI failures back to the agent, and noticing merges.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tower_core::i18n::{Choice, Lang};
use tower_core::lifecycle::Transition;
use tower_core::view::{InboxKind, PrStatus, PrView};
use tower_core::{EventKind, LifecycleState, tr};
use tower_store::NewInboxItem;

use crate::api::ToastLevel;
use crate::{Inner, Result, invalid, prompts, run};

/// Pushes the accepted branch to `origin` and, when asked and the GitHub
/// CLI is available, opens a pull request. Both are one-way doors: they run
/// only on this explicit human action.
pub(crate) async fn push(inner: &Arc<Inner>, goal: &str, open_pr: bool) -> Result<Option<String>> {
    let rec = inner.store(|s| s.goal(goal))?;
    let lang = inner.lang();
    if !matches!(rec.state, LifecycleState::Accepted | LifecycleState::Integrated) {
        return Err(invalid(tr!(lang, "只有已验收的目标可以推送", "Only an accepted goal can be pushed")));
    }
    let branch =
        rec.branch.clone().ok_or_else(|| invalid(tr!(lang, "还没有写入分支", "No branch has been written yet")))?;
    let pr = inner.store(|s| s.summary(goal))?.pr;
    let root = PathBuf::from(&rec.project_root);
    let git = inner.git.clone();
    let (root2, branch2) = (root.clone(), branch.clone());
    let remote = tokio::task::spawn_blocking(move || -> Result<String> {
        let url = git
            .origin_url(&root2)
            .ok_or_else(|| invalid(tr!(lang, "你的仓库没有 origin 远端", "Your repository has no origin remote")))?;
        git.push_branch(&root2, &branch2)?;
        Ok(without_userinfo(&url))
    })
    .await
    .map_err(|e| invalid(e.to_string()))??;

    let (opens, pushed) = pushes_to(pr.as_ref(), open_pr, &branch, lang);
    let opened = if opens { open_pull_request(inner, &rec, &branch, &root).await } else { Ok(None) };
    // The branch is there whatever became of the pull request. A push to an open one names no address: with it, its
    // checks would start from nothing.
    let pr_url = opened.as_ref().ok().cloned().flatten();
    inner.append(goal, EventKind::BranchPushed { remote, branch, pr_url: pr_url.clone() })?;
    opened?;
    let said = match &pr_url {
        Some(u) => tr!(lang, "已推送并创建 PR：{u}", "Pushed and opened a PR: {u}"),
        None => pushed,
    };
    inner.toast(goal, ToastLevel::Success, said);
    Ok(pr_url)
}

/// Whether a push is to open a pull request (`open_pr`: you asked for one), and what to say of the push itself. An
/// open one takes the push as it is: GitHub refuses a second from the same branch.
fn pushes_to(pr: Option<&PrView>, open_pr: bool, branch: &str, lang: Lang) -> (bool, String) {
    match pr.filter(|pr| pr.status.state == "open") {
        Some(pr) => {
            let n = pr.url.rsplit('/').next().unwrap_or_default();
            (false, tr!(lang, "已推送到 PR #{n}", "Pushed to PR #{n}"))
        }
        None => (open_pr, tr!(lang, "已推送 {branch}", "Pushed {branch}")),
    }
}

/// Opens a pull request for the pushed `branch`; its address.
async fn open_pull_request(
    inner: &Arc<Inner>,
    rec: &tower_store::GoalRecord,
    branch: &str,
    root: &Path,
) -> Result<Option<String>> {
    let lang = inner.lang();
    let gh = inner.env.which("gh").ok_or_else(|| {
        invalid(tr!(
            lang,
            "已推送；没有找到 GitHub CLI（gh），无法创建 PR",
            "Pushed. The GitHub CLI (gh) was not found, so no PR was opened"
        ))
    })?;
    let detail = inner.store(|s| s.detail(&rec.id))?;
    let mut body = format!("{}\n\n", rec.contract.intent.trim());
    // A pass held by a high finding or a must-fail canary that passed is not evidence, even once you let the
    // goal through: the pull request does not call it verified (XWP).
    let evidence = detail.summary.progress.not_evidence != Some(true);
    for c in &detail.criteria {
        let mark = match &c.verified {
            Some(v) if v.passed && !v.stale && evidence => {
                lang.pick("✅ 已由 Tower 在干净环境中验证", "✅ verified by Tower in a clean checkout")
            }
            _ if matches!(
                c.criterion.kind,
                tower_core::CriterionKind::Human | tower_core::CriterionKind::Look { .. }
            ) && c.human_checked =>
            {
                lang.pick("☑️ 人工确认", "☑️ checked by a human")
            }
            _ => "—",
        };
        body.push_str(&format!("- **{}** {} — {mark}\n", c.criterion.id, c.criterion.title));
    }
    if let Some(s) = rec.submit_summary.as_deref() {
        let s = quote_claim(s, true);
        body.push_str(&tr!(
            lang,
            "\n> Agent 的说明（声明，未经验证）：{s}\n",
            "\n> The agent's summary (a claim, not verified): {s}\n"
        ));
    }
    // Nor does the footer, which names the snapshot as verified.
    body.push_str(&match rec.verified_pin.as_deref() {
        Some(pin) if evidence => format!("\n<sub>Tower goal {}, verified snapshot {pin}</sub>\n", rec.id),
        _ => format!("\n<sub>Tower goal {}</sub>\n", rec.id),
    });
    let mut cmd = tokio::process::Command::new(gh);
    cmd.args(["pr", "create", "--head", branch, "--base", &rec.base_branch, "--title", &rec.title, "--body", &body])
        .current_dir(root)
        .env_clear()
        .envs(inner.env.pairs());
    let out = gh_output(cmd, GH_TIMEOUT).await?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stderr = stderr.trim();
        return Err(invalid(tr!(
            lang,
            "已推送 {branch}；创建 PR 失败：{stderr}",
            "Pushed {branch}, but opening the PR failed: {stderr}"
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().rev().find(|l| l.starts_with("http")).map(String::from))
}

/// The agent's words, put after a label that marks them as a claim: every line after the first starts with `> `
/// (a blank one with `>`), so nothing in them begins a line of Tower's own — a commit trailer such
/// as `Tower-Verified:` in the sealed commit, a list item, heading or "✅ verified by Tower" line in a pull request
/// body (F-015). A carriage return ends a line wherever it is, as a newline does (CommonMark reads a lone one as a
/// line ending, a terminal as a return over the quote mark). In `markdown`, `<` is written `&lt;`: no raw HTML,
/// such as `</blockquote>`, can close the quote.
pub(crate) fn quote_claim(text: &str, markdown: bool) -> String {
    let text = text.trim().replace("\r\n", "\n").replace('\r', "\n");
    let text = if markdown { text.replace('<', "&lt;") } else { text };
    let mut lines = text.split('\n');
    let mut out = lines.next().unwrap_or_default().to_string();
    for line in lines {
        out.push_str(if line.trim().is_empty() { "\n>" } else { "\n> " });
        out.push_str(line.trim_end());
    }
    out
}

/// `url` without `user:password@` (an https remote may carry a token
/// there); what the event log keeps, and diagnostics export, is the rest.
fn without_userinfo(url: &str) -> String {
    let Some(at) = url.find("://") else { return url.to_string() };
    let authority = &url[at + 3..];
    let end = authority.find('/').unwrap_or(authority.len());
    match authority[..end].rfind('@') {
        Some(user_end) => format!("{}{}", &url[..at + 3], &authority[user_end + 1..]),
        None => url.to_string(),
    }
}

/// Moves accepted goals to integrated once their commit is in the local
/// base branch, and archives integrated goals after a day. A goal that fails
/// does not keep the others waiting; the first failure is returned (F-061).
pub(crate) async fn check_integrations(inner: &Arc<Inner>) -> Result<()> {
    let mut outcome = Ok(());
    for g in inner.store(|s| s.goals_in_state(LifecycleState::Accepted))? {
        outcome = outcome.and(notice_merge(inner, &g).await);
    }
    if let Some(gh) = inner.env.which("gh") {
        for g in inner.store(|s| s.goals_in_state(LifecycleState::Accepted))? {
            if let Err(e) = check_pr(inner, &gh, &g.id).await {
                tracing::debug!(goal = %g.id, error = %e, "pull request check failed");
            }
        }
    }
    for g in inner.store(|s| s.goals_in_state(LifecycleState::Integrated))? {
        outcome = outcome.and(archive_after_a_day(inner, &g.id).await);
    }
    outcome
}

async fn notice_merge(inner: &Arc<Inner>, g: &tower_store::GoalRecord) -> Result<()> {
    let Some(entry) = inner.store(|s| s.last_event(&g.id, "branch_written"))? else { return Ok(()) };
    let EventKind::BranchWritten { commit, .. } = entry.event else { return Ok(()) };
    let git = inner.git.clone();
    let (root, base) = (PathBuf::from(&g.project_root), g.base_branch.clone());
    if tokio::task::spawn_blocking(move || git.is_integrated(&root, &base, &commit)).await.unwrap_or(false) {
        let note = tr!(inner.lang(), "在本地基线分支中观测到合入", "Seen merged into the local base branch");
        integrated(inner, &g.id, &note)?;
    }
    Ok(())
}

async fn archive_after_a_day(inner: &Arc<Inner>, goal: &str) -> Result<()> {
    let day = 24 * 60 * 60 * 1000;
    let now = tower_store::system_now();
    let at = inner.store(|s| s.last_event(goal, "state_changed"))?.map(|e| e.at).unwrap_or(now);
    if now - at > day {
        let note = tr!(inner.lang(), "合入 24 小时后自动归档", "Archived automatically 24 hours after merging");
        crate::control::archive(inner, goal, &note).await?;
    }
    Ok(())
}

/// The goal's work was merged: what its pull request's checks said no longer needs you.
fn integrated(inner: &Arc<Inner>, goal: &str, note: &str) -> Result<()> {
    inner.transition(goal, Transition::Integrated, None, note)?;
    inner.withdraw(goal, &[InboxKind::CiFailed], &tr!(inner.lang(), "已合入", "Merged"));
    Ok(())
}

/// Reads the state and checks of the goal's pull request with the GitHub
/// CLI. Records a change; a merge on GitHub integrates the goal; newly
/// failing checks are announced.
async fn check_pr(inner: &Arc<Inner>, gh: &Path, goal: &str) -> Result<()> {
    let Some(pr) = inner.store(|s| s.summary(goal))?.pr else { return Ok(()) };
    let mut cmd = tokio::process::Command::new(gh);
    cmd.args(["pr", "view", &pr.url, "--json", "state,statusCheckRollup"]).env_clear().envs(inner.env.pairs());
    let out = gh_output(cmd, GH_TIMEOUT).await?;
    if !out.status.success() {
        return Ok(());
    }
    let Some(status) = parse_pr_status(&String::from_utf8_lossy(&out.stdout)) else { return Ok(()) };
    if status == pr.status {
        return Ok(());
    }
    let lang = inner.lang();
    let newly_failing = fails_anew(&pr.status, &status);
    inner.append(goal, EventKind::PrChecked { url: pr.url.clone(), status: status.clone() })?;
    if status.state == "merged" {
        let note = tr!(lang, "PR 已在 GitHub 上合并", "The PR was merged on GitHub");
        return integrated(inner, goal, &note);
    }
    // An open card names what fails now; one you closed comes back only for a new failure.
    let withdrawn = (newly_failing || status.failed < pr.status.failed)
        && inner.withdraw(goal, &[InboxKind::CiFailed], &tr!(lang, "有新的检查结果", "Newer check results"));
    if newly_failing || withdrawn && status.failed > 0 {
        let names = status.failing.join(lang.pick("、", ", "));
        inner.open_inbox(NewInboxItem {
            goal_id: goal.into(),
            kind: InboxKind::CiFailed,
            title: tr!(lang, "CI 未通过：{names}", "CI failed: {names}"),
            // A line each: a name may hold ", " itself (the store's `code`).
            subject: status.failing.join("\n"),
            // What follows the button, not the button again (review 24, record only 6: "You can send the failing checks
            // and their logs to the agent", above "Send the failures to the agent", took the card to a second line and the
            // goal page's acceptance criteria to 598 px of their 600).
            body: tr!(
                lang,
                "Agent 可以在原工作区里修复，验证通过后由你再次验收，并推送到同一个 PR。",
                "The agent can fix them in place; once verified, you accept again and push to the same PR."
            ),
            options: Choice::labels(&[Choice::SendCiFailures, Choice::Dismiss], lang),
            allow_text: true,
            urgency: 2,
            engine_ref: None,
        })?;
    }
    Ok(())
}

/// Whether a check fails in `now` that did not in `before`. Only the first few names are kept: past those, a name not
/// seen before may have been failing all along, and only the count says.
fn fails_anew(before: &PrStatus, now: &PrStatus) -> bool {
    let all_named = before.failing.len() == before.failed as usize;
    now.failed > before.failed || all_named && now.failing.iter().any(|name| !before.failing.contains(name))
}

/// Sends the PR's failing checks (names, links and the tail of their logs)
/// back to the agent: the accepted goal runs again, and its next
/// acceptance updates the same branch.
pub(crate) async fn send_ci_failures(inner: &Arc<Inner>, goal: &str) -> Result<()> {
    let lang = inner.lang();
    let pr = inner.store(|s| s.summary(goal))?.pr.ok_or_else(|| invalid(tr!(lang, "没有 PR", "There is no PR")))?;
    let gh = inner.env.which("gh").ok_or_else(|| invalid(tr!(lang, "没有找到 gh", "gh was not found")))?;
    let mut cmd = tokio::process::Command::new(&gh);
    cmd.args(["pr", "view", &pr.url, "--json", "statusCheckRollup"]).env_clear().envs(inner.env.pairs());
    let out = gh_output(cmd, GH_TIMEOUT).await?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let mut report = String::new();
    for c in json.get("statusCheckRollup").and_then(|r| r.as_array()).into_iter().flatten() {
        let s = |k: &str| c.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
        let failed = matches!(s("conclusion").as_str(), "FAILURE" | "TIMED_OUT" | "CANCELLED" | "STARTUP_FAILURE")
            || matches!(s("state").as_str(), "FAILURE" | "ERROR");
        if !failed {
            continue;
        }
        let name = if s("name").is_empty() { s("context") } else { s("name") };
        let link = if s("detailsUrl").is_empty() { s("targetUrl") } else { s("detailsUrl") };
        report.push_str(&format!("\n### {name}\n{link}\n"));
        // GitHub Actions: the failed steps' log, when gh can fetch it.
        if let Some(run_id) = link.split("/runs/").nth(1).and_then(|r| r.split('/').next()) {
            let mut cmd = tokio::process::Command::new(&gh);
            cmd.args(["run", "view", run_id, "--log-failed"]).env_clear().envs(inner.env.pairs());
            let log = gh_output(cmd, GH_TIMEOUT).await;
            if let Ok(log) = log {
                let text = String::from_utf8_lossy(&log.stdout);
                let lines: Vec<&str> = text.lines().collect();
                let tail = lines[lines.len().saturating_sub(120)..].join("\n");
                report.push_str(&format!("```\n{}\n```\n", tower_verify::redact(&tail)));
            }
        }
    }
    if report.len() > 16_000 {
        let cut = report.char_indices().nth(16_000).map_or(report.len(), |(i, _)| i);
        report.truncate(cut);
    }
    let note = tr!(lang, "把 CI 失败发给了 Agent", "Sent the CI failures to the agent");
    inner.transition(goal, Transition::RequestChanges, None, &note)?;
    run::start_run(inner, goal, "ci-fix", prompts::ci_failures(&pr.url, &report)).await
}

/// How long one `gh` call (a request to GitHub) may take.
const GH_TIMEOUT: Duration = Duration::from_secs(60);

/// Runs `gh`, which talks to GitHub over the network: past `limit` it is
/// stopped, with everything it started (its own process group).
async fn gh_output(mut cmd: tokio::process::Command, limit: Duration) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    cmd.process_group(0).kill_on_drop(true).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn()?;
    let pid = child.id();
    match tokio::time::timeout(limit, child.wait_with_output()).await {
        Ok(out) => out,
        Err(_) => {
            if let Some(pid) = pid {
                let _ = std::process::Command::new("/bin/kill").args(["-KILL", "--", &format!("-{pid}")]).status();
            }
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("gh did not answer within {} s", limit.as_secs()),
            ))
        }
    }
}

/// Summarises `gh pr view --json state,statusCheckRollup`.
pub(crate) fn parse_pr_status(json: &str) -> Option<PrStatus> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let state = v.get("state")?.as_str()?.to_ascii_lowercase();
    let mut s = PrStatus { state, passed: 0, failed: 0, pending: 0, failing: Vec::new() };
    for c in v.get("statusCheckRollup").and_then(|r| r.as_array()).into_iter().flatten() {
        let get = |k: &str| c.get(k).and_then(|x| x.as_str()).unwrap_or("").to_ascii_uppercase();
        let name = c.get("name").or_else(|| c.get("context")).and_then(|x| x.as_str()).unwrap_or("check");
        // Check runs have a status and, when completed, a conclusion; commit
        // statuses have a state.
        let verdict = match (get("conclusion").as_str(), get("status").as_str(), get("state").as_str()) {
            ("SUCCESS" | "NEUTRAL" | "SKIPPED", _, _) | (_, _, "SUCCESS") => 1,
            ("FAILURE" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE", _, _)
            | (_, _, "FAILURE" | "ERROR") => -1,
            _ => 0,
        };
        match verdict {
            1 => s.passed += 1,
            -1 => {
                s.failed += 1;
                if s.failing.len() < 4 {
                    s.failing.push(name.to_string());
                }
            }
            _ => s.pending += 1,
        }
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_request_checks_are_summarised() {
        let json = r#"{"state":"OPEN","statusCheckRollup":[
            {"__typename":"CheckRun","name":"test","status":"COMPLETED","conclusion":"FAILURE"},
            {"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"SUCCESS"},
            {"__typename":"CheckRun","name":"build","status":"IN_PROGRESS","conclusion":""},
            {"__typename":"StatusContext","context":"ci/legacy","state":"SUCCESS"}]}"#;
        let s = parse_pr_status(json).unwrap();
        assert_eq!((s.state.as_str(), s.passed, s.failed, s.pending), ("open", 2, 1, 1));
        assert_eq!(s.failing, ["test"]);
        assert_eq!(parse_pr_status(r#"{"state":"MERGED","statusCheckRollup":[]}"#).unwrap().state, "merged");
    }

    /// GitHub refuses a second pull request for the same branch: a push to an open one was called a failure.
    #[test]
    fn an_open_pull_request_is_only_pushed_to() {
        let pr = |state: &str| PrView {
            url: "https://github.com/acme/shop/pull/12".into(),
            status: PrStatus { state: state.into(), passed: 0, failed: 1, pending: 0, failing: vec!["test".into()] },
        };
        let to = |pr: Option<PrView>, open_pr| pushes_to(pr.as_ref(), open_pr, "tower/g-1", Lang::Zh);
        let branch = || "已推送 tower/g-1".to_string();
        assert_eq!(to(None, true), (true, branch()));
        assert_eq!(to(Some(pr("open")), true), (false, "已推送到 PR #12".to_string()));
        assert_eq!(to(Some(pr("closed")), true), (true, branch()));
        assert_eq!(to(Some(pr("merged")), true), (true, branch()));
        assert_eq!(to(None, false), (false, branch()));
    }

    /// A `gh` that never answers is stopped at its limit, with whatever it
    /// started, instead of holding the push or the PR check forever.
    #[tokio::test]
    async fn a_gh_call_that_hangs_is_stopped() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let gh = tmp.path().join("gh");
        std::fs::write(&gh, "#!/bin/sh\nsleep 20 &\necho $! > \"$1\"\nwait\n").unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let pid_file = tmp.path().join("pid");
        let mut cmd = tokio::process::Command::new(&gh);
        cmd.arg(&pid_file);

        let started = std::time::Instant::now();
        let err = gh_output(cmd, Duration::from_secs(2)).await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut, "{err}");
        assert!(started.elapsed() < Duration::from_secs(10), "stopped at its limit");
        let pid = std::fs::read_to_string(&pid_file).unwrap().trim().to_string();
        let alive = || std::process::Command::new("/bin/kill").args(["-0", &pid]).status().is_ok_and(|s| s.success());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while alive() && std::time::Instant::now() < deadline {
            tokio::task::yield_now().await;
        }
        assert!(!alive(), "what gh started is stopped too");
    }
}
