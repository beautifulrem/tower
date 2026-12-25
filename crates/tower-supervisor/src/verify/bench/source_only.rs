//! Step 2 flaky-test rerun and Step 4 source-only re-run (including AST-based
//! restoration of inline Rust `#[cfg(test)]` regions inside `.rs` source files).

use std::path::Path;
use std::time::Duration;

use tower_core::view::FileStatus;
use tower_core::{EventKind, tr};

use super::checks::{names_one_of, sentinel_hit};
use super::{Bench, Exec, Found, Ran};
use crate::verify::{append_hit, names_held_out};
use crate::{Result, invalid};

/// Whether visible criteria get a single automatic rerun on their first failure
/// to distinguish flaky tests from real regressions.
///
/// Honors `Settings.flaky_rerun`; a clear on or off in `TOWER_FLAKY_RERUN`
/// overrides it.
pub(super) fn flaky_rerun_enabled(inner: &crate::Inner) -> bool {
    flaky_rerun_override(std::env::var("TOWER_FLAKY_RERUN").ok().as_deref())
        .unwrap_or_else(|| inner.settings().flaky_rerun)
}

/// What `TOWER_FLAKY_RERUN` says: on (`1`, `true`, `on`, `yes`), off
/// (`0`, `false`, `off`, `no`), or nothing (unset, empty or anything else),
/// which leaves it to Settings.
fn flaky_rerun_override(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

impl Bench<'_> {
    /// Runs a visible criterion on the snapshot, performing one automatic rerun
    /// when the first run fails (not an environment failure) and `flaky_rerun`
    /// is enabled. If attempt 1 fails and attempt 2 passes, records the criterion
    /// as flaky while preserving BOTH outputs so the rework budget is not burned.
    /// That pass counts only when the criterion is `green_on_base`; otherwise
    /// it is a failure (with both outputs) and the result is still flaky (F-013).
    pub(super) async fn run_visible_criterion(
        &self,
        pin: &str,
        c: &tower_core::contract::Criterion,
        command: &str,
        timeout: Duration,
        green_on_base: bool,
    ) -> Result<std::result::Result<(Ran, bool), Ran>> {
        let r = self.exec(command, self.criteria.as_deref(), timeout).await;
        let settled = r.environment_failure || r.passed || r.none_selected;
        if settled || !flaky_rerun_enabled(self.inner) || self.cancel.is_cancelled() {
            return Ok(if r.environment_failure { Err(r) } else { Ok((r, false)) });
        }

        // First attempt failed deterministically (not env error): rerun once to check flakiness.
        let r2 = self.exec(command, self.criteria.as_deref(), timeout).await;
        if r2.environment_failure {
            return Ok(Err(r2));
        }
        if !r2.passed {
            // Failed twice: genuine failure, keep the first failure output (or second if clearer).
            return Ok(Ok((r, false)));
        }

        // Failed first, passed on immediate 1x rerun: record as flaky with BOTH outputs preserved.
        let lang = self.inner.lang();
        let first_code = r.exit_code.map_or_else(|| "?".to_string(), |n| n.to_string());
        // The note says the rework budget was not spent, true only when the pass counts.
        if green_on_base {
            let note = tr!(
                lang,
                "[flaky] 标准 {id}（`{command}`）首次失败（退出码 {first_code}），立即重跑 1 次后通过。保留两次输出以供核对，未消耗自动返工额度。\n--- 第 1 次（失败）---\n{first}\n--- 第 2 次（通过）---\n{second}",
                "[flaky] Criterion {id} (`{command}`) failed on attempt 1 (exit {first_code}) and passed on immediate 1x rerun. Both outputs preserved; automatic rework budget was not spent.\n--- Attempt 1 (failed) ---\n{first}\n--- Attempt 2 (passed) ---\n{second}",
                id = c.id,
                first = r.output_tail,
                second = r2.output_tail
            );
            self.inner.append(self.goal, EventKind::tower_note(note))?;
        }
        self.inner.append(
            self.goal,
            EventKind::CriterionFlaky {
                criterion: c.id.clone(),
                pin: pin.into(),
                first_output_tail: r.output_tail.clone(),
            },
        )?;

        let combined_tail = format!(
            "[flaky: attempt 1 failed (exit {first_code}), attempt 2 passed]\n--- attempt 1 (failed) ---\n{}\n--- attempt 2 (passed) ---\n{}",
            r.output_tail, r2.output_tail
        );
        Ok(Ok((
            Ran {
                passed: green_on_base,
                none_selected: false,
                environment_failure: false,
                denied: false,
                exit_code: if green_on_base { r2.exit_code } else { r.exit_code },
                duration_ms: r.duration_ms + r2.duration_ms,
                output_tail: combined_tail,
            },
            true,
        )))
    }

    /// Step 4: Only the agent's source changes kept — non-source files are
    /// restored from base, and modified Rust `.rs` source files have their
    /// inline `#[cfg(test)]` / `#[test]` regions restored to base via `tower-ast`.
    pub(super) async fn source_only_step(
        &self,
        pin: &str,
        criteria: &[Exec],
        files: &[tower_core::view::DiffFile],
        held_files: &mut Vec<String>,
        found: &mut Found,
    ) -> Result<()> {
        let (inner, goal, lang) = (self.inner, self.goal, self.inner.lang());
        let mut paths: Vec<&str> = Vec::new();
        for f in files {
            for p in std::iter::once(f.path.as_str()).chain(f.old_path.as_deref()) {
                if !tower_core::roles::role(p).kept_in_source_only_run(p) && !paths.contains(&p) {
                    paths.push(p);
                }
            }
        }

        // Check modified `.rs` source files for tampered inline `#[cfg(test)]` / `#[test]` regions.
        let mut rust_inline_restores: Vec<(String, String)> = Vec::new();
        for f in files.iter().filter(|f| {
            f.status == FileStatus::Modified
                && f.path.ends_with(".rs")
                && tower_core::roles::role(&f.path) == tower_core::roles::Role::Source
        }) {
            let git = inner.git.clone();
            let (root, base, p) = (self.rec.project_root.clone(), self.base.clone(), f.path.clone());
            let base_src = tokio::task::spawn_blocking(move || git.file_at(Path::new(&root), &base, &p))
                .await
                .map_err(|e| invalid(e.to_string()))?;
            let Some(base_src) = base_src else { continue };
            let git2 = inner.git.clone();
            let (ws, pin_rev, p2) = (self.ws.clone(), pin.to_string(), f.path.clone());
            let pin_src = tokio::task::spawn_blocking(move || git2.ws_file_at(Path::new(&ws), &pin_rev, &p2))
                .await
                .map_err(|e| invalid(e.to_string()))?;
            let Some(pin_src) = pin_src else { continue };
            let restored = tower_ast::restore_rust_test_regions(&base_src, &pin_src);
            if restored != pin_src {
                rust_inline_restores.push((f.path.clone(), restored));
            }
        }

        if paths.is_empty() && rust_inline_restores.is_empty() {
            return Ok(());
        }

        self.reset(pin).await?;
        if !held_files.is_empty() {
            *held_files = self.copy_held_out().await?;
        }
        let mut removed: Vec<&str> = Vec::new();
        for path in &paths {
            let git = inner.git.clone();
            let (root, base, p) = (self.rec.project_root.clone(), self.base.clone(), path.to_string());
            let text = tokio::task::spawn_blocking(move || git.file_at(Path::new(&root), &base, &p))
                .await
                .map_err(|e| invalid(e.to_string()))?;
            match text {
                Some(text) => tower_git::write_inside(&self.dir, path, text.as_bytes())?,
                None => {
                    let _ = std::fs::remove_file(self.dir.join(path));
                    removed.push(path);
                }
            }
        }
        for (path, restored) in &rust_inline_restores {
            tower_git::write_inside(&self.dir, path, restored.as_bytes())?;
        }

        let profile = if held_files.is_empty() { self.criteria.as_deref() } else { self.held_out_profile.as_deref() };
        let mut depends = Vec::new();
        for (c, command, timeout) in criteria {
            let missing = names_one_of(&removed, &self.dir, command);
            if missing || (held_files.is_empty() && names_held_out(&self.holdout, command)) {
                continue;
            }
            let r = self.exec(command, profile, Duration::from_secs((*timeout).max(1) as u64)).await;
            if r.none_selected {
                continue;
            }
            let passed = r.passed && !r.environment_failure;
            inner.append(goal, EventKind::OriginalTestsResult { criterion: c.id.clone(), pin: pin.into(), passed })?;
            if !passed {
                depends.push(c.id.clone());
            }
        }
        if !depends.is_empty() {
            let mut all_restored: Vec<String> = paths.iter().map(|p| (*p).to_string()).collect();
            for (p, _) in &rust_inline_restores {
                all_restored.push(format!("{p} (inline #[cfg(test)])"));
            }
            let shown: Vec<&str> = all_restored.iter().take(12).map(String::as_str).collect();
            let more = all_restored.len() - shown.len();
            let mut list = shown.join(lang.pick("、", ", "));
            if more > 0 {
                list.push_str(&tr!(lang, " 等另外 {more} 个", " and {more} more"));
            }
            let detail = tr!(
                lang,
                "{ids} 只有在 Agent 对源码之外（或内联测试区域）的改动下才通过；这些文件恢复成基线版本后失败：{list}",
                "{ids} pass only with the agent's changes outside the source code (or inside inline test blocks), and fail with these files as they were on the base: {list}",
                ids = depends.join(lang.pick("、", ", "))
            );
            let hit = sentinel_hit("passes_only_with_non_source_changes", detail, lang);
            append_hit(inner, goal, &hit)?;
            found.push(hit);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::flaky_rerun_override;

    /// Only a clear on or off overrides Settings; an empty or mistyped
    /// value leaves the decision to Settings.
    #[test]
    fn the_flaky_rerun_override_is_read_strictly() {
        for on in ["1", "true", "on", "yes", " TRUE "] {
            assert_eq!(flaky_rerun_override(Some(on)), Some(true), "{on:?}");
        }
        for off in ["0", "false", "off", "no", "Off"] {
            assert_eq!(flaky_rerun_override(Some(off)), Some(false), "{off:?}");
        }
        for unclear in ["", "  ", "maybe", "2", "enabled"] {
            assert_eq!(flaky_rerun_override(Some(unclear)), None, "{unclear:?}");
        }
        assert_eq!(flaky_rerun_override(None), None);
    }
}
