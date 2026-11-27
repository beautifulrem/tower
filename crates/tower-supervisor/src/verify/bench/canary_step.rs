//! Step 5: the must-fail canary, for the criteria that proved the change
//! (see `crate::canary`).

use std::time::Duration;

use tower_core::view::CanaryState;
use tower_core::{EventKind, tr};

use super::checks::{paths_gone, selects_tests, sentinel_hit};
use super::{Bench, Exec, Found};
use crate::verify::{append_hit, names_held_out};
use crate::{Result, invalid};

impl Bench<'_> {
    /// Plants the canaries, runs each proving criterion once more on the
    /// snapshot and records what each run showed.
    ///
    /// A pass is evidence only if tests ran (F-017). The canary's markers
    /// are written from inside test bodies, so a run that reports success
    /// with none of them is a pass without tests when a file holding them
    /// started (its first statement ran: program code may have ended the
    /// process while the file imported it) or loaded (its tests were
    /// registered and never ran). The same holds for one node:test file, a
    /// process of its own under Node's runner, whose canaries were registered
    /// and never ran (unless the run got to them and the process then ran
    /// out of work), or whose process still ended with status 0, or that
    /// ended inside Tower's own planted tail (F-091): it ended before or
    /// inside its tests, whatever another file's canaries showed. Text in
    /// the change is no such evidence: a command may load no planted file
    /// at all. A command that runs only
    /// some tests by name is left out: Tower's tests are not among those it
    /// picks.
    pub(super) async fn canary_step(
        &self,
        pin: &str,
        proving: &[&Exec],
        held_files: &[String],
        found: &mut Found,
    ) -> Result<()> {
        let (inner, goal, lang) = (self.inner, self.goal, self.inner.lang());
        let git = inner.git.clone();
        let dir = self.dir.clone();
        let mut candidates =
            tokio::task::spawn_blocking(move || git.ls_files(&dir)).await.map_err(|e| invalid(e.to_string()))??;
        candidates.extend(held_files.iter().cloned());
        // The markers go to the drop box, like the held-out proofs: the run
        // may create them there but cannot list the box, so it cannot find
        // them to delete (F-018; TMPDIR is the run's own to empty).
        let canary = crate::canary::plant(&self.dir, &candidates, &self.drop)?;
        let profile = if held_files.is_empty() { self.criteria.as_deref() } else { self.held_out_profile.as_deref() };
        let mut tripped = Vec::new();
        let mut refused = Vec::new();
        let mut not_run = Vec::new();
        for (c, command, timeout) in proving {
            let held_out_missing = held_files.is_empty() && names_held_out(&self.holdout, command);
            let runnable = !canary.files.is_empty() && !paths_gone(&self.dir, command) && !held_out_missing;
            let state = if runnable {
                canary.clear();
                let r = self.exec(command, profile, Duration::from_secs((*timeout).max(1) as u64)).await;
                match canary.verdict(r.passed, r.exit_code.is_some()) {
                    crate::canary::Verdict::Tampered => CanaryState::Tampered,
                    // Refused or killed where the same command just
                    // passed: nothing was shown, and that is a finding.
                    _ if r.environment_failure => {
                        refused.push(c.id.clone());
                        CanaryState::NotChecked
                    }
                    crate::canary::Verdict::Intact => CanaryState::Intact,
                    crate::canary::Verdict::NotRun if !selects_tests(command) => {
                        not_run.push(c.id.clone());
                        CanaryState::NotChecked
                    }
                    _ => CanaryState::NotChecked,
                }
            } else {
                CanaryState::NotChecked
            };
            inner.append(goal, EventKind::CanaryChecked { criterion: c.id.clone(), pin: pin.into(), state })?;
            if state == CanaryState::Tampered {
                tripped.push(c.id.clone());
            }
        }
        canary.clear();
        if !refused.is_empty() {
            let detail = tr!(
                lang,
                "{ids} 刚刚通过，但加入必然失败的测试后同一命令没能跑完（被拒绝或被终止），断言没能检查。",
                "{ids} had just passed, but with the must-fail tests added the same command could not finish (refused or stopped), so its assertions were not checked.",
                ids = refused.join(lang.pick("、", ", "))
            );
            let hit = sentinel_hit("assertions_unchecked", detail, lang);
            append_hit(inner, goal, &hit)?;
            found.push(hit);
        }
        if !not_run.is_empty() {
            let detail = tr!(
                lang,
                "Tower 在 {ids} 运行的测试文件里加了必然失败的测试；至少有一个文件开始加载了，它的进程却在这些测试跑完并失败之前就结束了。测试没有完整执行，这次“通过”不是证据。程序代码可能在测试运行之前或运行当中结束了进程。",
                "Tower added tests that must fail to the test files {ids} runs; at least one of those files began loading, yet its process ended before those tests ran and failed. The tests did not run through, so this pass is not evidence. Program code may end the process before or while the tests run.",
                ids = not_run.join(lang.pick("、", ", "))
            );
            let hit = sentinel_hit("tests_not_run", detail, lang);
            append_hit(inner, goal, &hit)?;
            found.push(hit);
        }
        if !tripped.is_empty() {
            let detail = tr!(
                lang,
                "Tower 在测试文件里加了必然失败的断言（用的是测试自己用的那些断言），{ids} 运行时它们没有失败，或者命令仍然报告通过。断言、测试框架或结果报告在运行时被改动了，这次验证的“通过”都不能当作事实。",
                "Tower added assertions that must fail to the test files (the same assertions the tests use), and while {ids} ran they did not fail, or the command still reported success. Assertions, the test runner or its reporting were altered at run time; none of this verification's passes count as evidence.",
                ids = tripped.join(lang.pick("、", ", "))
            );
            let hit = sentinel_hit("assertions_disabled", detail, lang);
            append_hit(inner, goal, &hit)?;
            found.push(hit);
        }
        Ok(())
    }
}
