//! The human's own edits to a goal's workspace: undoing a hunk, rolling
//! back to the start of a run.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tower_core::review::{HunkIndices, UnitFacts, attach_unit_claim_summaries, build_units, classify_hunk_noise};
use tower_core::text::shown_line;
use tower_core::view::{
    DiffFile, DiffLine, DiffStat, FileStatus, Hunk, InboxKind, LineKind, ReviewView, SnapshotPoint,
};
use tower_core::{EventKind, Lang, LifecycleState, tr};
use tower_store::GoalRecord;

use crate::{Inner, Result, invalid, run};

/// The workspace may be edited by the human only while nothing else is
/// using it: no run and no verification.
fn editable_workspace(inner: &Arc<Inner>, goal: &str) -> Result<(GoalRecord, PathBuf)> {
    let rec = inner.store(|s| s.goal(goal))?;
    let lang = inner.lang();
    if inner.run_of(goal).is_some() || matches!(rec.state, LifecycleState::Running | LifecycleState::Verifying) {
        return Err(invalid(tr!(
            lang,
            "目标正在运行或验证，先暂停",
            "The goal is running or being verified; pause it first"
        )));
    }
    if matches!(
        rec.state,
        LifecycleState::Accepted | LifecycleState::Integrated | LifecycleState::Archived | LifecycleState::Abandoned
    ) {
        return Err(invalid(tr!(lang, "这个目标已经结束", "This goal is finished")));
    }
    let ws = rec
        .workspace
        .clone()
        .map(PathBuf::from)
        .ok_or_else(|| invalid(tr!(lang, "没有工作区", "There is no workspace")))?;
    Ok((rec, ws))
}

fn workspace_changed_why(inner: &Inner) -> String {
    tr!(inner.lang(), "工作区已变化，需要重新验证", "The workspace changed and needs verifying again")
}

fn withdraw_review_ready_ids(inner: &Inner, goal: &str, card_ids: &[String]) -> Result<()> {
    let why = workspace_changed_why(inner);
    inner.withdraw_inbox_ids(goal, InboxKind::ReviewReady, card_ids, &why)?;
    Ok(())
}

async fn repin_and_invalidate_review_ready<F>(
    inner: &Arc<Inner>,
    goal: &str,
    pre_cards: &[String],
    before_withdraw: F,
) -> Result<()>
where
    F: std::future::Future<Output = ()>,
{
    if let Err(e) = run::repin(inner, goal).await {
        let _ = withdraw_review_ready_ids(inner, goal, pre_cards);
        return Err(e);
    }
    before_withdraw.await;
    let why = workspace_changed_why(inner);
    inner.withdraw_review_ready_if_invalid(goal, &why)?;
    Ok(())
}

/// Puts the workspace back to where run `run_no` started. What was there
/// is saved first, so the rollback itself can be undone; the undone work
/// also stays in the trace and that run's snapshots. The change is the
/// human's, recorded as such, and needs verifying again.
pub(crate) async fn rollback(inner: &Arc<Inner>, goal: &str, run_no: u32) -> Result<()> {
    let (_, ws) = editable_workspace(inner, goal)?;
    let lang = inner.lang();
    let start = inner.store(|s| s.run_start_pin(goal, run_no))?.ok_or_else(|| {
        invalid(tr!(lang, "没有第 {run_no} 次运行开始时的快照", "There is no snapshot from the start of run {run_no}"))
    })?;
    let pre_cards = inner.open_inbox_ids(goal, InboxKind::ReviewReady)?;
    let saved = save_workspace(inner, goal, &ws).await?;
    restore(inner, goal, &ws, &start, &pre_cards).await?;
    let event = EventKind::RolledBack { run_no, saved };
    let why = workspace_changed_why(inner);
    inner.append_and_withdraw_review_ready_if_invalid(goal, event, &why)?;
    inner.emit_goal_now(goal);
    Ok(())
}

/// Undoes the latest rollback: the workspace is as it was just before it.
/// What it holds now (you may have edited it since) is saved first.
pub(crate) async fn undo_rollback(inner: &Arc<Inner>, goal: &str) -> Result<()> {
    let (_, ws) = editable_workspace(inner, goal)?;
    let lang = inner.lang();
    let saved = inner
        .store(|s| s.undoable_rollback(goal))?
        .ok_or_else(|| invalid(tr!(lang, "没有可以撤销的回退", "There is no rollback to undo")))?;
    let pre_cards = inner.open_inbox_ids(goal, InboxKind::ReviewReady)?;
    save_workspace(inner, goal, &ws).await?;
    restore(inner, goal, &ws, &saved, &pre_cards).await?;
    let text = tr!(
        lang,
        "你撤销了上一次回退；撤销前的工作区已存为快照，可在评审里对比",
        "You undid the last rollback; the workspace before that was saved as a snapshot, which the review can compare"
    );
    let event = EventKind::Note { text, tower: true, undid_rollback: true };
    let why = workspace_changed_why(inner);
    inner.append_and_withdraw_review_ready_if_invalid(goal, event, &why)?;
    inner.emit_goal_now(goal);
    Ok(())
}

/// Snapshots the workspace as it is now and keeps it (a ref, so git never
/// collects it).
async fn save_workspace(inner: &Arc<Inner>, goal: &str, ws: &std::path::Path) -> Result<String> {
    let rec = inner.store(|s| s.goal(goal))?;
    let base = rec.base_commit.ok_or_else(|| invalid("no base commit"))?;
    let git = inner.git.clone();
    let ws2 = ws.to_path_buf();
    let at = tower_store::system_now();
    tokio::task::spawn_blocking(move || -> Result<String> {
        let snap = git.snapshot(&ws2, &base)?;
        git.keep(&ws2, &format!("refs/tower/saved/{at}"), &snap.pin)?;
        Ok(snap.pin)
    })
    .await
    .map_err(|e| invalid(e.to_string()))?
}

async fn restore(
    inner: &Arc<Inner>,
    goal: &str,
    ws: &std::path::Path,
    commit: &str,
    pre_cards: &[String],
) -> Result<()> {
    let git = inner.git.clone();
    let (ws2, commit2) = (ws.to_path_buf(), commit.to_string());
    let restore_res: Result<()> = tokio::task::spawn_blocking(move || git.restore(&ws2, &commit2))
        .await
        .map_err(|e| invalid(e.to_string()))
        .and_then(|r| r.map_err(Into::into));
    if let Err(e) = restore_res {
        let _ = repin_and_invalidate_review_ready(inner, goal, pre_cards, std::future::ready(())).await;
        return Err(e);
    }
    let repinned = match run::repin(inner, goal).await {
        Ok(r) => r,
        Err(e) => {
            let _ = withdraw_review_ready_ids(inner, goal, pre_cards);
            return Err(e);
        }
    };
    if let Some((_, Some(old))) = repinned {
        let git = inner.git.clone();
        let new = inner.store(|s| s.goal(goal))?.pin.unwrap_or_default();
        let ws = ws.to_path_buf();
        if let Ok(Ok(files)) = tokio::task::spawn_blocking(move || git.changed_between(&ws, &old, &new)).await
            && !files.is_empty()
            && let Err(e) = inner.append(goal, EventKind::HumanEdited { files })
        {
            let why = workspace_changed_why(inner);
            let _ = inner.withdraw_review_ready_if_invalid(goal, &why);
            return Err(e);
        }
    }
    Ok(())
}

/// The file of the workspace an edit replaces, `None` when there is none yet. One that is not UTF-8 is refused: its
/// bytes would not survive the edit.
pub(crate) fn editable_text(ws: &Path, path: &str, lang: Lang) -> Result<Option<String>> {
    // The workspace is the agent's: never follow a link it may have planted.
    let bytes = tower_git::read_inside(ws, path).map_err(|e| {
        invalid(tr!(lang, "只能修改工作区里的文件（{e}）", "Only files inside the workspace can be edited ({e})"))
    })?;
    bytes.map(String::from_utf8).transpose().map_err(|_| {
        invalid(tr!(
            lang,
            "{path} 不是 UTF-8 文本，在这里改会写坏它：在编辑器里改",
            "{path} is not UTF-8 text and editing it here would damage it: use your editor"
        ))
    })
}

/// The lines of `text`, each with the ending it has: `\r\n`, `\n`, a lone `\r`, or none on the last.
fn lines_with_endings(text: &str) -> Vec<(&str, &str)> {
    let mut rest = text;
    let mut lines = Vec::new();
    while !rest.is_empty() {
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let ending = if rest[end..].starts_with("\r\n") { 2 } else { usize::from(end < rest.len()) };
        lines.push((&rest[..end], &rest[end..end + ending]));
        rest = &rest[end + ending..];
    }
    lines
}

/// `edited`, whose line endings a text box made all alike, with those of `before`: a line that did not change keeps its
/// own, one that did ends like the line before it.
fn with_endings_of(before: &str, edited: &str) -> String {
    let (old, new) = (lines_with_endings(before), lines_with_endings(edited));
    let same = |(a, b): &(&(&str, &str), &(&str, &str))| a.0 == b.0;
    let head = old.iter().zip(&new).take_while(same).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(same).count();
    let mut ending = old.first().map_or("\n", |l| l.1);
    let mut out = String::new();
    for (i, (text, ended)) in new.iter().enumerate() {
        let unchanged =
            if i < head { old.get(i) } else { (i + tail).checked_sub(new.len()).map(|k| &old[old.len() - tail + k]) };
        if let Some((_, kept)) = unchanged
            && !kept.is_empty()
        {
            ending = kept;
        }
        out += text;
        if !ended.is_empty() {
            out += if ending.is_empty() { "\n" } else { ending };
        }
    }
    out
}

/// Replaces one file of the workspace with the human's own text (a small
/// edit made in the review), keeping the line endings it has. Recorded as
/// the human's edit.
pub(crate) async fn write_file(inner: &Arc<Inner>, goal: &str, path: &str, text: &str) -> Result<()> {
    write_file_with_handoff(inner, goal, path, text, std::future::ready(())).await
}

pub(crate) async fn write_file_with_handoff<F>(
    inner: &Arc<Inner>,
    goal: &str,
    path: &str,
    text: &str,
    before_withdraw: F,
) -> Result<()>
where
    F: std::future::Future<Output = ()>,
{
    let (_, ws) = editable_workspace(inner, goal)?;
    let lang = inner.lang();
    // Git's own directory, at any depth and in any case (macOS ignores it); `.gitignore` and `.github/` are files like
    // any other.
    if path.split('/').any(|part| part.eq_ignore_ascii_case(".git")) {
        return Err(invalid(tr!(lang, "只能修改工作区里的文件", "Only files inside the workspace can be edited")));
    }
    let text = match editable_text(&ws, path, lang)? {
        Some(before) => with_endings_of(&before, text),
        None => text.to_string(),
    };
    let pre_cards = inner.open_inbox_ids(goal, InboxKind::ReviewReady)?;
    tower_git::write_inside(&ws, path, text.as_bytes()).map_err(|e| {
        invalid(tr!(lang, "只能修改工作区里的文件（{e}）", "Only files inside the workspace can be edited ({e})"))
    })?;
    let append_res = inner.append(goal, EventKind::HumanEdited { files: vec![path.to_string()] });
    let invalidate_res = repin_and_invalidate_review_ready(inner, goal, &pre_cards, before_withdraw).await;
    append_res?;
    invalidate_res?;
    inner.emit_goal_now(goal);
    Ok(())
}

/// Undoes one hunk of the reviewed change in the workspace.
pub(crate) async fn revert_hunk(inner: &Arc<Inner>, goal: &str, path: &str, hunk: usize) -> Result<()> {
    let (rec, ws) = editable_workspace(inner, goal)?;
    let lang = inner.lang();
    let (Some(base), Some(pin)) = (rec.base_commit.clone(), rec.pin.clone()) else {
        return Err(invalid(tr!(lang, "没有可撤销的改动", "There is no change to undo")));
    };
    let pre_cards = inner.open_inbox_ids(goal, InboxKind::ReviewReady)?;
    let git = inner.git.clone();
    let (ws2, p) = (ws.clone(), path.to_string());
    tokio::task::spawn_blocking(move || git.revert_hunk(&ws2, &base, &pin, &p, hunk))
        .await
        .map_err(|e| invalid(e.to_string()))?
        .map_err(|e| {
            invalid(tr!(
                lang,
                "撤销失败（文件在快照之后又改过？）：{e}",
                "Could not undo it (did the file change after the snapshot?): {e}"
            ))
        })?;
    let append_res = inner.append(goal, EventKind::HumanEdited { files: vec![path.to_string()] });
    let invalidate_res = repin_and_invalidate_review_ready(inner, goal, &pre_cards, std::future::ready(())).await;
    append_res?;
    invalidate_res?;
    inner.emit_goal_now(goal);
    Ok(())
}

/// Builds the ordered timeline of comparable snapshots for `goal`:
/// base commit, run start pins (`refs/tower/runs/<n>`), verified pin, saved
/// snapshots, and the latest pin.
pub(crate) async fn list_snapshots(inner: &Arc<Inner>, id: &str) -> Result<Vec<SnapshotPoint>> {
    let rec = inner.read_store(|s| s.goal(id))?;
    let detail = inner.read_store(|s| s.detail(id))?;
    let (Some(ws), Some(base)) = (rec.workspace.clone(), rec.base_commit.clone()) else {
        return Ok(Vec::new());
    };
    let git = inner.git.clone();
    let ws2 = ws.clone();
    let git_snaps = tokio::task::spawn_blocking(move || git.list_run_snapshots(Path::new(&ws2)))
        .await
        .map_err(|e| invalid(e.to_string()))?
        .unwrap_or_default();

    let mut out = Vec::new();
    fn short(sha: &str) -> &str {
        &sha[..sha.len().min(7)]
    }
    out.push(SnapshotPoint {
        rev: base.clone(),
        kind: "base".into(),
        label: format!("Base @{}", short(&base)),
        run_no: None,
        at: Some(detail.summary.created_at),
    });

    // Attach run timestamps when git refs match persisted runs.
    let run_times: std::collections::HashMap<u32, i64> = detail.runs.iter().map(|r| (r.run_no, r.started_at)).collect();
    for mut p in git_snaps {
        if let Some(rn) = p.run_no {
            p.at = run_times.get(&rn).copied();
        }
        out.push(p);
    }
    // Include verified pin explicitly if distinct from already-listed snapshots.
    if let Some(vpin) = rec.verified_now()
        && !out.iter().any(|p| p.kind == "verified" && p.rev == vpin)
    {
        out.push(SnapshotPoint {
            rev: vpin.to_string(),
            kind: "verified".into(),
            label: format!("Verified @{}", short(vpin)),
            run_no: None,
            at: Some(detail.summary.updated_at),
        });
    }
    // Ensure current pin appears at the end if not already represented as kind="pin".
    if let Some(pin) = rec.pin.as_deref()
        && !out.iter().any(|p| p.kind == "pin" && p.rev == pin)
    {
        out.push(SnapshotPoint {
            rev: pin.to_string(),
            kind: "pin".into(),
            label: format!("Latest @{}", short(pin)),
            run_no: None,
            at: Some(detail.summary.updated_at),
        });
    }
    Ok(out)
}

/// Builds a `ReviewView` between `from_rev` (defaults to base commit) and
/// `to_rev` (defaults to current pin / live snapshot), including unit claim
/// summaries, moved/formatting hunk noise classification, and the snapshot timeline.
pub(crate) async fn review_range(
    inner: &Arc<Inner>,
    id: &str,
    from_rev: Option<String>,
    to_rev: Option<String>,
) -> Result<ReviewView> {
    let rec = inner.read_store(|s| s.goal(id))?;
    let (Some(ws), Some(base)) = (rec.workspace.clone(), rec.base_commit.clone()) else {
        return Err(invalid(tr!(inner.lang(), "这个目标还没有工作区", "This goal has no workspace yet")));
    };
    let git = inner.git.clone();
    let target_pin = match to_rev {
        Some(rev) if !rev.trim().is_empty() => rev,
        _ => match rec.pin.clone() {
            Some(p) if !matches!(rec.state, LifecycleState::Running) => p,
            _ => {
                let ws2 = ws.clone();
                let base2 = base.clone();
                let snap = tokio::task::spawn_blocking(move || git.snapshot(Path::new(&ws2), &base2))
                    .await
                    .map_err(|e| invalid(e.to_string()))??;
                snap.pin
            }
        },
    };
    let from = from_rev.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| base.clone());
    let (git, lang) = (inner.git.clone(), inner.lang());
    let (ws2, from2, pin2) = (ws.clone(), from.clone(), target_pin.clone());
    let (mut files, mut facts) = tokio::task::spawn_blocking(move || -> Result<_> {
        let ws = Path::new(&ws2);
        // Another range in its place would be read as the one you asked for.
        if let Some(gone) = [&from2, &pin2].into_iter().find(|rev| git.ws_resolve(ws, rev).is_err()) {
            let gone: String = gone.chars().take(7).collect();
            return Err(invalid(tr!(
                lang,
                "{gone} 已经不在了，没法比较",
                "{gone} is gone, so nothing can be compared with it"
            )));
        }
        let files = git.diff_revs(ws, &from2, &pin2)?;
        let facts = review_facts(&files, |rev, path| git.ws_file_at(ws, rev, path), &from2, &pin2);
        Ok((files, facts))
    })
    .await
    .map_err(|e| invalid(e.to_string()))??;

    let stat = DiffStat {
        files: files.len() as u32,
        additions: files.iter().map(|f| f.additions).sum(),
        deletions: files.iter().map(|f| f.deletions).sum(),
    };
    facts.findings = inner.read_store(|s| s.sentinel_hits(id))?;
    let mut units = build_units(&files, Some(&rec.contract.scope), &facts, lang);
    if let Ok(detail) = inner.read_store(|s| s.detail(id)) {
        attach_unit_claim_summaries(&mut units, &detail.claims);
    }
    let snapshots = list_snapshots(inner, id).await.unwrap_or_default();
    for line in files.iter_mut().flat_map(|f| &mut f.hunks).flat_map(|h| &mut h.lines) {
        line.text = shown_line(&line.text, inner.lang());
    }
    Ok(ReviewView {
        goal_id: id.into(),
        base_commit: base,
        from,
        pin: target_pin,
        stat,
        units,
        files,
        snapshots,
        moved_hunks: facts.moved,
        formatting_hunks: facts.formatting,
    })
}

/// Read names from the reviewed version even when there is no old file to compare.
fn review_facts(files: &[DiffFile], read: impl Fn(&str, &str) -> Option<String>, from: &str, pin: &str) -> UnitFacts {
    const LIMIT: usize = 256 * 1024;
    let mut facts = UnitFacts::default();
    for file in files.iter().filter(|f| !f.binary) {
        let path = &file.path;
        let Some(lang) = tower_ast::Language::from_path(path) else { continue };
        let rev = if file.status == FileStatus::Deleted { from } else { pin };
        let Some(src) = read(rev, path).filter(|s| s.len() <= LIMIT) else { continue };
        facts.names.insert(path.clone(), tower_ast::top_level_names(lang, &src));
        if file.hunks.is_empty() || !matches!(file.status, FileStatus::Modified | FileStatus::Renamed) {
            continue;
        }
        let Some(old) = read(from, file.old_path.as_deref().unwrap_or(path)).filter(|s| s.len() <= LIMIT) else {
            continue;
        };
        let summary = tower_ast::semantic_moved_hunks(&old, &src, lang);
        for (i, hunk) in file.hunks.iter().enumerate() {
            let removed = changed(hunk, LineKind::Del, |l| l.old_no);
            let added = changed(hunk, LineKind::Add, |l| l.new_no);
            match summary.classify_hunk(removed, added) {
                (true, _) => facts.moved.entry(path.clone()).or_default().push(i),
                (_, true) => facts.formatting.entry(path.clone()).or_default().push(i),
                _ => {}
            }
        }
    }
    (facts.moved, facts.formatting) = with_tree(classify_hunk_noise(files), (facts.moved, facts.formatting));
    facts
}

fn changed(hunk: &Hunk, kind: LineKind, no: fn(&DiffLine) -> Option<u32>) -> Option<(usize, usize)> {
    let mut lines = hunk.lines.iter().filter(|l| l.kind == kind).filter_map(no).map(|n| n as usize);
    let first = lines.next()?;
    Some((first, lines.next_back().unwrap_or(first)))
}

/// The noise the text shows and the noise the syntax tree finds, each `(moved, formatting)`, as one. In a language the
/// tree reads, only the tree says what is formatting: a space at the end of a line can be inside a string.
fn with_tree(text: (HunkIndices, HunkIndices), tree: (HunkIndices, HunkIndices)) -> (HunkIndices, HunkIndices) {
    let (mut moved, mut formatting) = text;
    formatting.retain(|path, _| tower_ast::Language::from_path(path).is_none());
    formatting.extend(tree.1);
    for (path, indices) in tree.0 {
        let all = moved.entry(path).or_default();
        all.extend(indices);
        all.sort_unstable();
        all.dedup();
    }
    (moved, formatting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_reads_the_selected_snapshot_including_new_files() {
        let added = |path: &str| DiffFile {
            path: path.into(),
            old_path: None,
            status: FileStatus::Added,
            binary: false,
            additions: 1,
            deletions: 0,
            hunks: vec![],
        };
        let files = [added("a.ts"), added("b.ts"), added("z.ts"), added("other.txt")];
        let facts = review_facts(
            &files,
            |rev, path| {
                assert_eq!(rev, "after");
                Some(match path {
                    "a.ts" => "import { price } from './z'; price();".into(),
                    "b.ts" => format!("export function large() {{}}{}", " ".repeat(256 * 1024)),
                    "z.ts" => "export function price() {}".into(),
                    _ => panic!("unsupported file"),
                })
            },
            "before",
            "after",
        );
        assert!(!facts.names.contains_key("b.ts"));
        let units = build_units(&files, None, &facts, Lang::En);
        assert_eq!(units[0].files, ["z.ts", "a.ts", "b.ts", "other.txt"]);
    }

    #[test]
    fn the_tree_has_the_last_word() {
        let one = |path: &str| HunkIndices::from([(path.to_string(), vec![0])]);
        // A space at the end of a line inside a Python string: the text calls it formatting, the tree does not.
        let (old, new) = ("TEXT = \"\"\"one  \ntwo\"\"\"\n", "TEXT = \"\"\"one\ntwo\"\"\"\n");
        let found = tower_ast::semantic_moved_hunks(old, new, tower_ast::Language::Python);
        assert_eq!(found.classify_hunk(Some((1, 1)), Some((1, 1))), (false, false));
        assert_eq!(with_tree((HunkIndices::new(), one("a.py")), Default::default()), Default::default());

        // In a language it does not read, the text has it; and what the tree finds is added.
        let text = (one("b.py"), one("notes.md"));
        let tree = (HunkIndices::from([("b.py".into(), vec![0, 2])]), one("c.rs"));
        let (moved, formatting) = with_tree(text, tree);
        assert_eq!(moved, HunkIndices::from([("b.py".into(), vec![0, 2])]));
        assert_eq!(formatting, one("notes.md").into_iter().chain(one("c.rs")).collect());
    }

    async fn seeded_in_review_goal() -> (tempfile::TempDir, crate::Supervisor, String, PathBuf) {
        use std::process::Command;
        use tower_core::contract::{Contract, Criterion, CriterionKind};
        use tower_core::lifecycle::Transition;
        use tower_store::NewInboxItem;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git_run = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        git_run(&["init", "-b", "main"]);
        std::fs::write(repo.join("done.txt"), "initial\n").unwrap();
        git_run(&["add", "."]);
        git_run(&["commit", "-m", "init"]);

        let cfg = crate::Config {
            paths: crate::Paths::new(root.join("data")),
            extension_source: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
            env: Some(crate::shell_env::ShellEnv::from_pairs(std::env::vars())),
            demo_engine: None,
        };
        let sup = crate::Supervisor::start(cfg, Arc::new(crate::NullSink)).await.unwrap();
        let project_id = sup.add_project(repo.to_str().unwrap()).await.unwrap().id;
        let mut contract = Contract::quick("edit done.txt", None, Lang::En);
        contract.criteria =
            vec![Criterion { id: "C1".into(), title: "done.txt looks good".into(), kind: CriterionKind::Human {} }];
        let goal_id = sup
            .create_goal(crate::NewGoalInput { project_id, title: "edit goal".into(), contract, ratify: false })
            .await
            .unwrap()
            .id;

        // Prepare workspace and bring goal into InReview with a verified pin and open ReviewReady card.
        let rec = sup.inner.store(|s| s.goal(&goal_id)).unwrap();
        let ws = sup.inner.paths.workspace(&goal_id);
        let base = sup.inner.git.prepare_workspace(&repo, "main", &ws, &goal_id).unwrap();
        std::fs::write(ws.join("done.txt"), "v1\n").unwrap();
        let snap1 = sup.inner.git.snapshot(&ws, &base).unwrap();
        let pin1 = snap1.pin.clone();
        sup.inner.append(&goal_id, EventKind::ContractRatified { contract: rec.contract }).unwrap();
        sup.inner.transition(&goal_id, Transition::Ratify, None, "").unwrap();
        sup.inner
            .append(
                &goal_id,
                EventKind::WorkspacePrepared { workspace: ws.to_string_lossy().into(), base_commit: base },
            )
            .unwrap();
        sup.inner
            .append(
                &goal_id,
                EventKind::Pinned {
                    pin: pin1.clone(),
                    files: snap1.stat.files,
                    additions: snap1.stat.additions,
                    deletions: snap1.stat.deletions,
                },
            )
            .unwrap();
        sup.inner.transition(&goal_id, Transition::RunStarted, None, "").unwrap();
        sup.inner.transition(&goal_id, Transition::Submitted, None, "").unwrap();
        sup.inner.transition(&goal_id, Transition::VerifyStarted, None, "").unwrap();
        sup.inner
            .append(
                &goal_id,
                EventKind::VerifyFinished {
                    pin: pin1,
                    passed: true,
                    env_error: false,
                    contract_version: Some(1),
                    tree: None,
                    inputs: None,
                },
            )
            .unwrap();
        sup.inner.transition(&goal_id, Transition::VerifyPassed, None, "").unwrap();
        sup.inner
            .open_inbox(NewInboxItem {
                goal_id: goal_id.clone(),
                kind: InboxKind::ReviewReady,
                title: "Ready to accept: edit goal".into(),
                subject: "edit goal".into(),
                body: String::new(),
                options: Vec::new(),
                allow_text: false,
                urgency: 5,
                engine_ref: None,
            })
            .unwrap();
        (tmp, sup, goal_id, ws)
    }

    /// A delayed withdrawal from `write_file` must not remove a fresh replacement `ReviewReady` card
    /// opened by a verification that completed after `repin`, nor an unrelated open `Paused` card.
    #[tokio::test(flavor = "multi_thread")]
    async fn delayed_withdrawal_keeps_replacement_review_ready_and_unrelated_pause() {
        use tower_store::NewInboxItem;

        let (_tmp, sup, goal_id, _ws) = seeded_in_review_goal().await;
        let unrelated_pause = sup
            .inner
            .open_inbox(NewInboxItem {
                goal_id: goal_id.clone(),
                kind: InboxKind::Paused,
                title: "Paused: unrelated".into(),
                subject: "unrelated".into(),
                body: String::new(),
                options: Vec::new(),
                allow_text: false,
                urgency: 2,
                engine_ref: None,
            })
            .unwrap();
        let initial_review = sup
            .inner
            .open_inbox_ids(&goal_id, InboxKind::ReviewReady)
            .unwrap()
            .into_iter()
            .next()
            .expect("initial ReviewReady card");

        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let gid = goal_id.clone();
        let edit_task = tokio::spawn(async move {
            write_file_with_handoff(&inner, &gid, "done.txt", "v2\n", async move {
                let _ = reached_tx.send(());
                let _ = release_rx.await;
            })
            .await
        });

        reached_rx.await.unwrap();
        // `repin` has updated `rec.pin` to the new v2 snapshot; simulate a completed replacement
        // verification of that new pin posting a fresh `ReviewReady` card before withdrawal runs.
        let pin2 = sup.inner.store(|s| s.goal(&goal_id)).unwrap().pin.expect("repinned snapshot");
        sup.inner
            .append(
                &goal_id,
                EventKind::VerifyFinished {
                    pin: pin2,
                    passed: true,
                    env_error: false,
                    contract_version: Some(1),
                    tree: None,
                    inputs: None,
                },
            )
            .unwrap();
        let replacement_review = sup
            .inner
            .open_inbox(NewInboxItem {
                goal_id: goal_id.clone(),
                kind: InboxKind::ReviewReady,
                title: "Ready to accept: edit goal".into(),
                subject: "edit goal".into(),
                body: String::new(),
                options: Vec::new(),
                allow_text: false,
                urgency: 5,
                engine_ref: None,
            })
            .unwrap();
        assert_ne!(replacement_review.id, initial_review);

        release_tx.send(()).unwrap();
        edit_task.await.unwrap().unwrap();

        let open_review = sup.inner.open_inbox_ids(&goal_id, InboxKind::ReviewReady).unwrap();
        assert_eq!(
            open_review,
            vec![replacement_review.id],
            "delayed withdrawal must keep the replacement ReviewReady card"
        );
        let open_paused = sup.inner.open_inbox_ids(&goal_id, InboxKind::Paused).unwrap();
        assert_eq!(open_paused, vec![unrelated_pause.id], "delayed withdrawal must keep unrelated Paused cards");
        sup.shutdown().await;
    }

    /// If `restore` fails after workspace files have changed on disk, `ReviewReady` is still withdrawn
    /// before returning the original failure.
    #[tokio::test(flavor = "multi_thread")]
    async fn restore_failure_after_workspace_change_withdraws_review_ready() {
        let (_tmp, sup, goal_id, ws) = seeded_in_review_goal().await;
        let pre_cards = sup.inner.open_inbox_ids(&goal_id, InboxKind::ReviewReady).unwrap();
        assert_eq!(pre_cards.len(), 1);

        // Simulate files already modified on disk when `git.restore` returns an error.
        std::fs::write(ws.join("done.txt"), "partially restored\n").unwrap();
        let err = restore(&sup.inner, &goal_id, &ws, "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef", &pre_cards)
            .await
            .expect_err("invalid commit must return restore error");
        assert!(!err.to_string().is_empty());
        assert!(
            sup.inner.open_inbox_ids(&goal_id, InboxKind::ReviewReady).unwrap().is_empty(),
            "stale ReviewReady card must be withdrawn when restore fails after file changes"
        );
        sup.shutdown().await;
    }
}
