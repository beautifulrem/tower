//! Goal contract (`docs/02` §2.3, `docs/00` R7).
//!
//! A goal is not a prompt. It is a contract: intent, executable acceptance
//! criteria, a scope fence, a budget and an autonomy preset. The scope fence
//! is enforced by the harness (the `tower-goal` extension asks before any
//! write outside it); criteria are run by the verifier, not by the agent.

use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Millis;
use crate::i18n::Lang;
use crate::tr;

/// Multimodal image attachment saved in a goal's private directory (readable
/// inside the sandbox, never writable outside).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachmentRef {
    pub id: String,
    pub name: String,
    pub mime: String,
    /// Filename relative to `<goal_dir>/attachments/`.
    pub path: String,
    pub size_bytes: u64,
    pub created_at: Millis,
}

/// Execution isolation tier (`docs/18` P2.1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SandboxTier {
    /// The OS sandbox (macOS Seatbelt), which every run uses.
    #[default]
    Default,
    /// Offered by earlier builds and never used by a run: kept so a contract or settings saved with it still load.
    MicroVm,
}

fn default_escalation_after_reworks() -> u32 {
    2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Contract {
    /// Incremented on every ratified amendment.
    pub version: u32,
    /// Commander's intent: the purpose, in the human's words.
    pub intent: String,
    /// What "done" looks like, beyond the criteria. Optional.
    #[serde(default)]
    pub done_when: String,
    #[serde(default)]
    pub constraints: Vec<String>,
    pub criteria: Vec<Criterion>,
    #[serde(default)]
    pub scope: Scope,
    pub budget: Budget,
    pub autonomy: Autonomy,
    /// Automatic rework cycles after a failed verification before pausing.
    pub max_rework: u32,
    /// Command run once in the clean verification checkout before criteria,
    /// for example `pnpm install --frozen-lockfile`. Empty means auto-detect.
    #[serde(default)]
    pub setup: String,
    /// `provider/model` for the engine. Empty means the Pi default.
    #[serde(default)]
    pub model: String,
    /// Pi thinking level. Empty means the Pi default.
    #[serde(default)]
    pub thinking: String,
    /// Situations in which the agent must stop and ask instead of deciding
    /// (`docs/00` R7). Injected into the first message; Tower does not
    /// evaluate them.
    #[serde(default)]
    pub stop_conditions: Vec<String>,
    /// Let the agent's commands and the criteria reach the network beyond
    /// loopback. Off by default: reading the workspace plus sending data out
    /// is how code and secrets leak. Setup commands always have the network.
    #[serde(default)]
    pub network: bool,
    /// Ports on this machine the agent's commands and the criteria may
    /// reach with the network off (a local database the tests need, say).
    /// Otherwise loopback reaches only what their own processes listen on.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// With the network off, open loopback except the services already
    /// listening when a command starts: for test suites that talk over ports
    /// they pick at run time (a build daemon, servers on port 0). A service
    /// started on this Mac later is then reachable to them.
    #[serde(default)]
    pub loopback_open: bool,
    /// The agent that does the work: `pi`, `claude-code`, `codex`, `gemini-cli`,
    /// or `opencode`. Empty means the default from the settings.
    #[serde(default)]
    pub engine: String,
    /// Stronger `provider/model` for rework. Empty follows both settings unless switching is off.
    #[serde(default)]
    pub escalation_model: String,
    /// Zero disables switching. Older contracts default to two.
    #[serde(default = "default_escalation_after_reworks")]
    pub escalation_after_reworks: u32,
    /// Multimodal image attachments stored in the goal's private directory.
    #[serde(default)]
    pub attachments: Vec<AttachmentRef>,
    /// Execution sandbox isolation tier.
    #[serde(default)]
    pub sandbox_tier: SandboxTier,
    /// Prerequisite goal IDs that must be accepted/integrated before starting.
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Criterion {
    /// Stable id shown in the UI, `C1`, `C2`, ...
    pub id: String,
    pub title: String,
    pub kind: CriterionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "type")]
#[ts(export)]
pub enum CriterionKind {
    /// A shell command; exit code 0 means pass. Run by the verifier.
    Exec { command: String, timeout_secs: u32 },
    /// Checked off by the human during review. Never counts as verified.
    Human,
    /// Checked off by the human from screenshots: the verifier starts the
    /// app with `start` (sandboxed), opens `url` (on this machine) once it
    /// answers, and captures it on the base and on the agent's snapshot,
    /// so the review shows before and after. `steps`, when given, are done
    /// on the page before the picture (see [`LookStep`]): the state after an
    /// interaction, not only the first screen.
    Look {
        start: String,
        url: String,
        timeout_secs: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        steps: Option<Vec<String>>,
    },
}

/// One step on a `look` page before its picture, written as a line:
///
/// - `click <selector>` — the first element the CSS selector finds
/// - `type <selector> <text>` — sets an input's value, as typing would
/// - `press <key>` — Enter, Escape, Tab, ArrowDown… on the focused element
/// - `wait <milliseconds>` — at most 10 000
/// - `wait for <selector>` — until the element exists (the look's timeout)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookStep {
    Click(String),
    Type(String, String),
    Press(String),
    Wait(u32),
    WaitFor(String),
}

impl LookStep {
    /// Parses one line; `Err` names what is wrong.
    pub fn parse(line: &str) -> Result<LookStep, String> {
        let line = line.trim();
        let (verb, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match verb {
            "click" if !rest.is_empty() => Ok(LookStep::Click(rest.into())),
            "type" => {
                let (sel, text) = rest.split_once(char::is_whitespace).ok_or("type needs a selector and text")?;
                Ok(LookStep::Type(sel.into(), text.trim().into()))
            }
            "press" if !rest.is_empty() => Ok(LookStep::Press(rest.into())),
            "wait" => match rest.strip_prefix("for ") {
                Some(sel) if !sel.trim().is_empty() => Ok(LookStep::WaitFor(sel.trim().into())),
                _ => rest
                    .parse::<u32>()
                    .ok()
                    .filter(|ms| *ms <= 10_000)
                    .map(LookStep::Wait)
                    .ok_or_else(|| "wait takes milliseconds (at most 10000) or `for <selector>`".to_string()),
            },
            _ => Err(format!("unknown step `{line}` (click, type, press, wait)")),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Scope {
    /// Globs the agent may write. Empty means the whole workspace.
    #[serde(default)]
    pub include: Vec<String>,
    /// Globs the agent may not write.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Globs the agent may read but not write (e.g. snapshots, lockfiles).
    #[serde(default)]
    pub readonly: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Budget {
    /// Pause and ask once spend reaches this (USD).
    pub soft_usd: f64,
    /// Never spend beyond this (USD).
    pub hard_usd: f64,
    /// Wall-clock cap of the goal, in minutes: the time its runs take together
    /// (sleep not counted), however often it is resumed or reworked (F-039).
    pub wall_minutes: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Self { soft_usd: 5.0, hard_usd: 8.0, wall_minutes: 90 }
    }
}

/// Autonomy presets (`docs/11` §11.2). They decide which actions the agent
/// does directly and which it must ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Autonomy {
    /// Ask before any shell command that is not obviously read-only or a test.
    Cautious,
    /// Edit within scope and run tests directly; ask for new dependencies,
    /// CI changes, deletions and network installs.
    Standard,
    /// Ask only for one-way doors (push, publishing, destructive git).
    Autonomous,
}

/// Problems that block ratification (`Error`) or are shown as red-light hints
/// in the contract editor (`Warning`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "level")]
#[ts(export)]
pub enum ContractIssue {
    Error { field: String, message: String },
    Warning { field: String, message: String },
}

impl Criterion {
    fn validate(&self, lang: Lang, issues: &mut Vec<ContractIssue>) {
        let id = &self.id;
        let err = |field: &str, message: String| ContractIssue::Error { field: field.into(), message };
        let warn = |field: &str, message: String| ContractIssue::Warning { field: field.into(), message };
        if self.title.trim().is_empty() {
            issues.push(err(
                &format!("criteria.{id}.title"),
                tr!(lang, "标准 {id} 缺少说明", "Criterion {id} needs a description"),
            ));
        }
        if let CriterionKind::Look { start, url, steps, .. } = &self.kind {
            for (line, step) in steps.iter().flatten().enumerate() {
                if let Err(e) = LookStep::parse(step) {
                    issues.push(err(&format!("criteria.{id}.steps.{}", line + 1), e));
                }
            }
            if start.trim().is_empty() {
                issues.push(err(
                    &format!("criteria.{id}.start"),
                    tr!(lang, "标准 {id} 缺少启动命令", "Criterion {id} needs a command that starts the app"),
                ));
            }
            let local = ["http://localhost", "http://127.0.0.1"].iter().any(|p| url.starts_with(p));
            if !local {
                issues.push(err(
                    &format!("criteria.{id}.url"),
                    tr!(
                        lang,
                        "标准 {id} 的地址必须在本机（http://localhost:…）",
                        "Criterion {id} must look at this machine (http://localhost:…)"
                    ),
                ));
            }
        } else if let CriterionKind::Exec { command, timeout_secs } = &self.kind {
            if command.trim().is_empty() {
                issues.push(err(
                    &format!("criteria.{id}.command"),
                    tr!(lang, "标准 {id} 缺少命令", "Criterion {id} needs a command"),
                ));
            }
            if *timeout_secs == 0 {
                issues.push(err(
                    &format!("criteria.{id}.timeout_secs"),
                    tr!(lang, "标准 {id} 的超时必须大于 0", "Criterion {id} needs a timeout above 0"),
                ));
            }
            if pipes_output(command) {
                issues.push(warn(
                    "criteria",
                    tr!(
                        lang,
                        "标准 {id} 的命令用管道传递输出：管道里每个命令都决定结果（pipefail），提前停止读取的命令（`head`、`grep -q`）会让它失败；shell 没有 pipefail 时只由最后一个命令决定",
                        "In criterion {id}, the command pipes its output: every command in the pipe decides the verdict (pipefail), so one that stops reading early (`head`, `grep -q`) can fail it; where the shell has no pipefail, only the last command decides"
                    ),
                ));
            }
            if let Some(part) = text_only_check(command) {
                issues.push(warn(
                    "criteria",
                    tr!(
                        lang,
                        "标准 {id} 中的 `{part}` 只检查文本或文件是否存在，不检查行为：Agent 写一行注释就能满足",
                        "In criterion {id}, `{part}` checks text or a file's existence, not behaviour: a comment would satisfy it"
                    ),
                ));
            }
        }
    }
}

impl Contract {
    /// The minimal contract the quick path ratifies in one keystroke: the
    /// intent plus whatever test command the project already declares. The
    /// criterion title is written in `lang`.
    pub fn quick(intent: impl Into<String>, test_command: Option<String>, lang: Lang) -> Self {
        let criteria = test_command
            .map(|command| {
                vec![Criterion {
                    id: "C1".into(),
                    title: tr!(lang, "现有测试全部通过", "All existing tests pass"),
                    kind: CriterionKind::Exec { command, timeout_secs: 600 },
                }]
            })
            .unwrap_or_default();
        Self {
            version: 1,
            intent: intent.into(),
            done_when: String::new(),
            constraints: Vec::new(),
            criteria,
            scope: Scope::default(),
            budget: Budget::default(),
            autonomy: Autonomy::Standard,
            max_rework: 3,
            setup: String::new(),
            model: String::new(),
            thinking: String::new(),
            stop_conditions: Vec::new(),
            network: false,
            ports: Vec::new(),
            loopback_open: false,
            engine: String::new(),
            escalation_model: String::new(),
            escalation_after_reworks: default_escalation_after_reworks(),
            attachments: Vec::new(),
            sandbox_tier: SandboxTier::Default,
            depends_on: Vec::new(),
        }
    }

    /// The path back to this goal through the proposed dependencies. A cycle elsewhere
    /// does not make this goal wait for itself. The caller supplies the edges that count.
    pub fn circle<E>(
        &self,
        goal: &str,
        mut dependencies: impl FnMut(&str) -> Result<Vec<String>, E>,
    ) -> Result<Option<String>, E> {
        let mut seen = std::collections::HashSet::new();
        let mut paths: Vec<_> = self.depends_on.iter().map(|d| vec![goal.to_string(), d.clone()]).collect();
        while let Some(path) = paths.pop() {
            let last = &path[path.len() - 1];
            if last == goal {
                return Ok(Some(path.join(" → ")));
            }
            if seen.insert(last.clone()) {
                paths.extend(dependencies(last)?.into_iter().map(|d| [path.as_slice(), &[d]].concat()));
            }
        }
        Ok(None)
    }

    /// Picks the model for a run given the rework count (`docs/18` P1.2).
    /// Returns `(model, escalated)`: once `rework_cycles >= threshold` and an
    /// escalation model is configured (on the contract or globally), switches
    /// to it transparently.
    pub fn effective_model(
        &self,
        default_model: &str,
        default_escalation_model: &str,
        default_escalation_after: u32,
        rework_cycles: u32,
    ) -> (Option<String>, bool) {
        let base = if !self.model.trim().is_empty() {
            Some(self.model.trim().to_string())
        } else if !default_model.trim().is_empty() {
            Some(default_model.trim().to_string())
        } else {
            None
        };
        if self.escalation_after_reworks == 0 {
            return (base, false);
        }
        let (target, threshold) = if self.escalation_model.trim().is_empty() {
            (default_escalation_model.trim(), default_escalation_after.max(1))
        } else {
            (self.escalation_model.trim(), self.escalation_after_reworks)
        };
        if !target.is_empty() && rework_cycles >= threshold && base.as_deref() != Some(target) {
            return (Some(target.to_string()), true);
        }
        (base, false)
    }

    /// The loopback ports the contract opens: the declared ones. (`look`
    /// pages are reached by the screenshot browser, which opens the app's
    /// port itself once it knows the verification started the listener.)
    pub fn declared_ports(&self) -> Vec<u16> {
        let mut p: Vec<u16> = self.ports.iter().copied().filter(|p| *p > 0).collect();
        p.sort_unstable();
        p.dedup();
        p
    }

    pub fn machine_criteria(&self) -> impl Iterator<Item = &Criterion> {
        self.criteria.iter().filter(|c| matches!(c.kind, CriterionKind::Exec { .. }))
    }

    pub fn human_criteria(&self) -> impl Iterator<Item = &Criterion> {
        self.criteria.iter().filter(|c| matches!(c.kind, CriterionKind::Human | CriterionKind::Look { .. }))
    }

    /// Problems with the contract, with messages in `lang`.
    pub fn validate(&self, lang: Lang) -> Vec<ContractIssue> {
        let mut issues = Vec::new();
        let err = |field: &str, message: String| ContractIssue::Error { field: field.into(), message };
        let warn = |field: &str, message: String| ContractIssue::Warning { field: field.into(), message };

        if self.intent.trim().is_empty() {
            issues.push(err("intent", tr!(lang, "目的不能为空", "The intent cannot be empty")));
        }
        let mut seen = std::collections::HashSet::new();
        for c in &self.criteria {
            let id = &c.id;
            if !seen.insert(c.id.as_str()) {
                issues.push(err(
                    &format!("criteria.{id}.id"),
                    tr!(lang, "标准编号 {id} 重复", "Criterion id {id} is used twice"),
                ));
            }
            c.validate(lang, &mut issues);
        }
        if self.machine_criteria().next().is_none() {
            issues.push(warn(
                "criteria",
                tr!(
                    lang,
                    "没有可执行的验收标准：Agent 的“完成”无法被机器验证，只能由你人工判断",
                    "No executable acceptance criteria: a machine cannot verify the agent's \"done\", only you can judge it"
                ),
            ));
        }
        // Written so that NaN also fails.
        let positive = |v: f64| v.partial_cmp(&0.0) == Some(std::cmp::Ordering::Greater);
        let invalid_caps = [("budget.soft_usd", self.budget.soft_usd), ("budget.hard_usd", self.budget.hard_usd)]
            .into_iter()
            .filter(|(_, v)| !positive(*v));
        let before = issues.len();
        for (field, _) in invalid_caps {
            issues.push(err(field, tr!(lang, "预算必须大于 0", "The budget must be above 0")));
        }
        if before == issues.len() && self.budget.soft_usd > self.budget.hard_usd {
            issues.push(err(
                "budget.soft_usd",
                tr!(lang, "软上限不能高于硬上限", "The soft cap cannot be above the hard cap"),
            ));
        }
        for (field, globs) in [
            ("scope.include", &self.scope.include),
            ("scope.exclude", &self.scope.exclude),
            ("scope.readonly", &self.scope.readonly),
        ] {
            for (line, g) in globs.iter().enumerate() {
                if Glob::new(g).is_err() {
                    issues.push(err(
                        &format!("{field}.{}", line + 1),
                        tr!(lang, "无效的路径模式：{g}", "Invalid path pattern: {g}"),
                    ));
                }
            }
        }
        issues
    }

    pub fn is_ratifiable(&self) -> bool {
        !self.validate(Lang::En).iter().any(|i| matches!(i, ContractIssue::Error { .. }))
    }
}

/// Compiled scope fence. Paths are relative to the workspace root and use `/`.
///
/// A pattern is read in the way that lets the agent write less: `*` and `?` stay inside one directory in `include`,
/// and cross directories in `exclude` and `readonly`. `policy.ts` reads them the same way.
#[derive(Debug, Clone)]
pub struct ScopeFence {
    include: Option<GlobSet>,
    exclude: GlobSet,
    readonly: GlobSet,
}

/// Verdict for a write to a workspace-relative path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteVerdict {
    Allowed,
    OutsideScope,
    Excluded,
    ReadOnly,
}

impl ScopeFence {
    pub fn compile(scope: &Scope) -> Result<Self, globset::Error> {
        fn set(globs: &[String], one_directory: bool) -> Result<GlobSet, globset::Error> {
            let mut b = GlobSetBuilder::new();
            for g in globs {
                b.add(GlobBuilder::new(g).literal_separator(one_directory).build()?);
            }
            b.build()
        }
        Ok(Self {
            include: if scope.include.is_empty() { None } else { Some(set(&scope.include, true)?) },
            exclude: set(&scope.exclude, false)?,
            readonly: set(&scope.readonly, false)?,
        })
    }

    pub fn check_write(&self, rel_path: &str) -> WriteVerdict {
        if self.readonly.is_match(rel_path) {
            WriteVerdict::ReadOnly
        } else if self.exclude.is_match(rel_path) {
            WriteVerdict::Excluded
        } else if self.include.as_ref().is_some_and(|inc| !inc.is_match(rel_path)) {
            WriteVerdict::OutsideScope
        } else {
            WriteVerdict::Allowed
        }
    }
}

/// The first part of a criterion command that only inspects text or file
/// existence (`grep`, `test -f`, `echo`, …), if any. Such checks are easy to
/// satisfy without doing the work.
pub fn text_only_check(command: &str) -> Option<String> {
    command
        .split(['&', '|', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .find(|p| {
            let mut words = p.split_whitespace();
            let first = words.next().unwrap_or("");
            let second = words.next().unwrap_or("");
            matches!(first, "grep" | "egrep" | "rg" | "echo" | "true" | "cat" | "ls")
                || ((first == "test" || first == "[") && matches!(second, "-f" | "-e" | "-d" | "-s"))
        })
        .map(String::from)
}

/// Whether a command sends one command's output to another (`a | b`,
/// `a |& b`), outside quotes and escapes; `||` is not a pipe.
fn pipes_output(command: &str) -> bool {
    let (mut quote, mut escaped, mut prev) = (None, false, ' ');
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('"') | None, '\\') => escaped = true,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '|') if prev != '|' && next != Some('|') => return true,
            _ => {}
        }
        prev = c;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_steps_are_read_from_lines() {
        assert_eq!(LookStep::parse("click #buy"), Ok(LookStep::Click("#buy".into())));
        assert_eq!(
            LookStep::parse("type input[name=qty] 3 boxes"),
            Ok(LookStep::Type("input[name=qty]".into(), "3 boxes".into()))
        );
        assert_eq!(LookStep::parse("wait for .total"), Ok(LookStep::WaitFor(".total".into())));
        assert_eq!(LookStep::parse("wait 250"), Ok(LookStep::Wait(250)));
        assert!(LookStep::parse("wait 99999").is_err() && LookStep::parse("drag a b").is_err());
    }

    #[test]
    fn text_only_criteria_are_flagged() {
        assert_eq!(
            text_only_check("npm test && grep -q taxRate test/cart.test.js").as_deref(),
            Some("grep -q taxRate test/cart.test.js")
        );
        assert_eq!(text_only_check("test -f dist/app.js").as_deref(), Some("test -f dist/app.js"));
        assert_eq!(text_only_check("npm test 2>&1 | tail -5"), None);
        assert_eq!(text_only_check("cargo test --workspace"), None);
        let mut c = Contract::quick("x", Some("npm test && grep -q x y".into()), Lang::En);
        c.criteria[0].title = "t".into();
        assert!(
            c.validate(Lang::En)
                .iter()
                .any(|i| matches!(i, ContractIssue::Warning { message, .. } if message.contains("not behaviour")))
        );
    }

    #[test]
    fn quick_contract_is_ratifiable_and_warns_without_tests() {
        let with = Contract::quick("修复登录", Some("pnpm test".into()), Lang::Zh);
        assert!(with.is_ratifiable());
        assert!(with.validate(Lang::Zh).is_empty());
        assert_eq!(with.criteria[0].title, "现有测试全部通过");
        assert_eq!(
            Contract::quick("Fix login", Some("pnpm test".into()), Lang::En).criteria[0].title,
            "All existing tests pass"
        );

        let without = Contract::quick("修复登录", None, Lang::Zh);
        assert!(without.is_ratifiable());
        assert!(matches!(without.validate(Lang::Zh)[..], [ContractIssue::Warning { .. }]));
    }

    #[test]
    fn a_cycle_is_found_before_the_start() {
        let mut c = Contract::quick("Fix", None, Lang::En);
        c.depends_on = vec!["B".into(), "D".into()];
        let dependencies = |id: &str| -> Result<Vec<String>, ()> {
            Ok(match id {
                "B" => vec!["C".into()],
                "C" => vec!["A".into()],
                "D" => vec!["E".into()],
                "E" => vec!["D".into()],
                _ => vec![],
            })
        };
        assert_eq!(c.circle("A", dependencies).unwrap().as_deref(), Some("A → B → C → A"));
        assert_eq!(c.circle("Z", dependencies).unwrap(), None);
        c.depends_on = vec!["A".into()];
        assert_eq!(c.circle("A", dependencies).unwrap().as_deref(), Some("A → A"));
        assert!(c.circle("B", |_| Err("unreadable")).is_err());
    }

    #[test]
    fn each_problem_names_its_field() {
        let mut c = Contract::quick("Fix", Some(" ".into()), Lang::En);
        c.budget.soft_usd = c.budget.hard_usd + 1.0;
        c.scope.include = vec!["src/**".into(), "test/**".into(), "[".into()];
        for lang in Lang::ALL {
            let errors: Vec<_> = c
                .validate(lang)
                .into_iter()
                .filter_map(|issue| match issue {
                    ContractIssue::Error { field, .. } => Some(field),
                    _ => None,
                })
                .collect();
            assert_eq!(errors, ["criteria.C1.command", "budget.soft_usd", "scope.include.3"]);
        }
    }

    #[test]
    fn invalid_contracts_are_rejected() {
        let mut c = Contract::quick("  ", Some(" ".into()), Lang::En);
        c.budget.soft_usd = 10.0;
        let errors = c.validate(Lang::En).into_iter().filter(|i| matches!(i, ContractIssue::Error { .. })).count();
        assert_eq!(errors, 3, "intent, command and budget");
        assert!(!c.is_ratifiable());
    }

    #[test]
    fn validation_speaks_the_requested_language() {
        let mut c = Contract::quick("x", Some("pnpm test".into()), Lang::En);
        c.budget.soft_usd = 10.0;
        let message = |lang| match &c.validate(lang)[..] {
            [ContractIssue::Error { field, message }] if field == "budget.soft_usd" => message.clone(),
            other => panic!("unexpected issues: {other:?}"),
        };
        assert_eq!(message(Lang::Zh), "软上限不能高于硬上限");
        assert_eq!(message(Lang::En), "The soft cap cannot be above the hard cap");
    }

    #[test]
    fn scope_fence_orders_readonly_before_exclude_before_include() {
        let fence = ScopeFence::compile(&Scope {
            include: vec!["src/**".into()],
            exclude: vec!["src/legacy/**".into()],
            readonly: vec!["**/__snapshots__/**".into()],
        })
        .unwrap();
        assert_eq!(fence.check_write("src/a.ts"), WriteVerdict::Allowed);
        assert_eq!(fence.check_write("src/legacy/a.ts"), WriteVerdict::Excluded);
        assert_eq!(fence.check_write("src/x/__snapshots__/a.snap"), WriteVerdict::ReadOnly);
        assert_eq!(fence.check_write("README.md"), WriteVerdict::OutsideScope);
    }

    /// The extension's gate (`policy.ts`) and this fence read the same patterns: both run this table, so they cannot
    /// drift apart. `protect` stands for `exclude` and `readonly`.
    #[test]
    fn scope_patterns_match_what_the_extensions_gate_matches() {
        let cases: Vec<(String, String, String, bool)> =
            serde_json::from_str(include_str!("../tests/scope_cases.json")).unwrap();
        for (list, pattern, path, matches) in cases {
            let globs = vec![pattern.clone()];
            let (scope, matched) = match list.as_str() {
                "include" => (Scope { include: globs, ..Scope::default() }, WriteVerdict::Allowed),
                _ => (Scope { exclude: globs, ..Scope::default() }, WriteVerdict::Excluded),
            };
            let verdict = ScopeFence::compile(&scope).unwrap().check_write(&path);
            assert_eq!(verdict == matched, matches, "{list} {pattern} against {path}: {verdict:?}");
        }
    }

    #[test]
    fn empty_include_means_whole_workspace() {
        let fence = ScopeFence::compile(&Scope::default()).unwrap();
        assert_eq!(fence.check_write("anything/at/all.rs"), WriteVerdict::Allowed);
    }

    #[test]
    fn legacy_contract_json_deserializes_with_defaults() {
        let legacy = r#"{
            "version": 1,
            "intent": "Fix bug",
            "criteria": [],
            "budget": { "soft_usd": 5.0, "hard_usd": 8.0, "wall_minutes": 90 },
            "autonomy": "standard",
            "max_rework": 3
        }"#;
        let c: Contract = serde_json::from_str(legacy).unwrap();
        assert_eq!(c.escalation_model, "");
        assert_eq!(c.escalation_after_reworks, 2);
        assert!(c.attachments.is_empty());
        assert_eq!(c.sandbox_tier, SandboxTier::Default);
        assert!(c.depends_on.is_empty());
    }

    #[test]
    fn a_contract_saved_with_the_microvm_tier_still_loads() {
        let mut saved = serde_json::to_value(Contract::quick("Fix", None, Lang::En)).unwrap();
        saved["sandbox_tier"] = "micro_vm".into();
        let c: Contract = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(c.sandbox_tier, SandboxTier::MicroVm);
        assert_eq!(serde_json::to_value(&c).unwrap(), saved);
    }

    #[test]
    fn never_switching_models_is_a_choice() {
        let pick = |model: &str, after| {
            let mut c = Contract::quick("Fix", None, Lang::En);
            c.escalation_model = model.into();
            c.escalation_after_reworks = after;
            let saved = serde_json::to_string(&c).unwrap();
            let loaded: Contract = serde_json::from_str(&saved).unwrap();
            assert_eq!(loaded, c);
            loaded
        };
        let run = |c: &Contract, n| c.effective_model("base", "global", 4, n);
        let base = (Some("base".to_string()), false);
        assert_eq!(run(&pick("", 0), 10), base);
        assert_eq!(run(&pick("own", 0), 10), base);
        let follow = pick("", 2);
        assert_eq!(run(&follow, 2), base);
        assert_eq!(run(&follow, 4), (Some("global".into()), true));
        let own = pick("own", 1);
        assert_eq!(run(&own, 1), (Some("own".into()), true));
        let mut old = serde_json::to_value(&follow).unwrap();
        old.as_object_mut().unwrap().remove("escalation_after_reworks");
        old.as_object_mut().unwrap().remove("escalation_model");
        let old: Contract = serde_json::from_value(old).unwrap();
        assert_eq!(old.escalation_after_reworks, 2);
        assert_eq!(run(&old, 2), base);
        assert_eq!(run(&old, 4), (Some("global".into()), true));
    }

    #[test]
    fn escalation_model_activates_at_threshold() {
        let mut c = Contract::quick("Fix", Some("npm test".into()), Lang::En);
        c.model = "anthropic/sonnet".into();
        c.escalation_model = "anthropic/opus".into();
        c.escalation_after_reworks = 2;
        assert_eq!(c.effective_model("", "", 2, 0), (Some("anthropic/sonnet".into()), false));
        assert_eq!(c.effective_model("", "", 2, 1), (Some("anthropic/sonnet".into()), false));
        assert_eq!(c.effective_model("", "", 2, 2), (Some("anthropic/opus".into()), true));
        // Falls back to global escalation model when contract leaves it blank.
        c.escalation_model.clear();
        assert_eq!(c.effective_model("", "openai/gpt-6", 2, 2), (Some("openai/gpt-6".into()), true));
    }
}
