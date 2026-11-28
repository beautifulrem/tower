//! What the verification checkout holds after code under test ran in it
//! (FR-02): every reset stops what that code left running, then must bring
//! back each tracked file as git checked it out before any code ran there.
//! What it cannot vouch for is not evidence.

use tower_core::tr;
use tower_git::GitError;

use super::{Bench, Outcome};
use crate::{Result, invalid};

impl Bench<'_> {
    /// Puts every tracked file back to `rev` (the base or the snapshot) as
    /// git checked it out here before any code ran, or fails. First every
    /// process in this verification's sandbox is stopped: one that left its
    /// process group outlives the command that started it and could change a
    /// file after the check. Then the reset, checked: code under test may
    /// have changed the checkout's index or objects, which `reset --hard`
    /// reads. The only way verification resets its checkout.
    pub(super) async fn reset(&self, rev: &str) -> Result<()> {
        let recorded = if rev == self.base { Some(&self.base_files) } else { self.pin_files.get() };
        let recorded = recorded
            .filter(|r| r.rev() == rev)
            .cloned()
            .ok_or_else(|| invalid(format!("{rev} was never checked out in the verification checkout")))?;
        let git = self.inner.git.clone();
        let (root, dir) = (self.inner.paths.root.clone(), self.dir.clone());
        // Every process whose sandbox may write the checkout: each of this
        // verification's (setup's, the criteria's) may, and only those could
        // change a tracked file. One probe keeps the kernel's questions to two
        // or so per process on the machine.
        let writers = [self.dir.clone()];
        let stopped = tokio::task::spawn_blocking(move || {
            if !crate::procs::stop_verification_processes(&root, &writers) {
                return Ok(false);
            }
            git.reset_to(&dir, &recorded).map(|()| true)
        })
        .await
        .map_err(|e| invalid(e.to_string()))??;
        if !stopped {
            return Err(invalid(tr!(
                self.inner.lang(),
                "Tower 无法确认被测代码在验证检出里启动的进程都已停止（这台机器没有 OS 沙箱，或者它们几秒内没有结束）：这样的进程可能在 Tower 检查之后改动标准要读的文件。这次验证不算证据。",
                "Tower could not make sure that every process code under test started in the verification checkout has stopped (this machine has no OS sandbox, or they did not end within seconds): such a process could change the files the criteria read after Tower checked them. This verification is not evidence."
            )));
        }
        Ok(())
    }

    /// The snapshot's tracked files, as git checked it out here (FR-02).
    pub(super) fn pin_paths(&self) -> Result<Vec<String>> {
        self.pin_files.get().map(|f| f.paths()).ok_or_else(|| invalid("the snapshot was never checked out"))
    }

    /// The environment problem that ends verification when the checkout's
    /// tracked files cannot be vouched for: a reset did not bring one back
    /// (code under test changed the checkout's index or objects), or the
    /// snapshot, right after the switch to it, holds a path otherwise than it
    /// tracks it. The base's are refused when it is checked out
    /// (`Bench::open`).
    pub(super) fn untrusted_checkout(&self, e: &GitError) -> Option<Outcome> {
        let lang = self.inner.lang();
        let detail = match e {
            GitError::NotAsCheckedOut { rev, path, more } => {
                let side = if *rev == self.base {
                    lang.pick("基线", "the base")
                } else {
                    lang.pick("快照", "the snapshot")
                };
                let total = more + 1;
                let others = if *more > 0 {
                    tr!(lang, " 等 {total} 个文件", " and {more} other file(s)")
                } else {
                    String::new()
                };
                tr!(
                    lang,
                    "Tower 把验证检出重置回{side}后，{path}{others}不是{side}检出时的内容：在检出里运行过的被测代码（准备命令或标准）改了它的 git 索引或对象。这次验证不算证据。请查看{side}的准备命令会运行什么（例如 package.json 里的 postinstall）。",
                    "Tower reset the verification checkout to {side}, but {path}{others} did not come back as {side} checked it out: code under test that ran there (setup or a criterion) changed the checkout's git index or objects. This verification is not evidence. Look at what setup runs in {side} (a postinstall script in package.json, for example)."
                )
            }
            GitError::OneFile { first, second, .. } => tr!(
                lang,
                "快照同时跟踪 {first} 和 {second}，它们在验证检出所在的文件系统上是同一个文件（不区分大小写或 Unicode 规范化）：检出只放得下其中一个，无法确定标准运行的是哪一个。这次验证不算证据。请让快照只保留其中一个路径。",
                "The snapshot tracks both {first} and {second}, which are one file on the verification checkout's file system (it ignores case or Unicode normalization): the checkout holds only one of them, so which one the criteria ran cannot be told. This verification is not evidence. Keep only one of the two paths in the snapshot."
            ),
            GitError::NotAsTracked { path, .. } => tr!(
                lang,
                "快照跟踪的 {path} 在刚检出的验证检出里不是快照记录的样子（文件或符号链接）：文件系统不区分大小写或 Unicode 规范化时，另一个路径可能占了它的位置。无法确定标准运行的是什么。这次验证不算证据。请让快照里的路径不只靠大小写区分。",
                "{path}, which the snapshot tracks, is not there as the snapshot tracks it (a file or a link) right after the verification checkout switched to it: on a file system that ignores case or Unicode normalization another tracked path can take its place. What the criteria would run cannot be told. This verification is not evidence. Keep the snapshot's paths apart by more than case."
            ),
            _ => return None,
        };
        Some(Outcome::EnvError(detail))
    }
}

#[cfg(test)]
mod tests {
    /// Every reset of the verification checkout goes through `Bench::reset`,
    /// which stops what code under test left running and checks the files
    /// afterwards (FR-02): nothing in the supervisor calls git's reset on its
    /// own, and nothing in the verifier runs `git reset` itself.
    #[test]
    fn the_verifier_resets_its_checkout_only_through_the_check() {
        fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    sources(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 20, "found the supervisor's sources: {files:?}");
        // Spelled so that this file does not hold them.
        let (call, arg) = (format!("reset{}tracked(", '_'), format!("{q}reset{q}", q = '"'));
        let mut found = Vec::new();
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap();
            let verifier = f.starts_with(src.join("verify"));
            for (i, line) in text.lines().enumerate() {
                if line.contains(&call) || (verifier && line.contains(&arg)) {
                    found.push(format!("{}:{}: {}", f.display(), i + 1, line.trim()));
                }
            }
        }
        assert!(found.is_empty(), "a reset that bypasses Bench::reset: {found:#?}");
    }
}
