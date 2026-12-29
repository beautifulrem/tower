//! The language Tower writes in.
//!
//! Every user-visible string produced by Rust goes through this module:
//! shared vocabulary lives in the tables below (state and pause labels,
//! decision options, sentinel titles, review risk reasons); one-off messages
//! use [`tr!`] next to the code that produces them, so both languages sit
//! side by side and neither can be forgotten.
//!
//! Text written into the event log or the inbox keeps the language it was
//! created in. Text derived on read (briefings, labels, risk reasons,
//! validation) follows the current setting. Agent-facing prompts are always
//! English; only the language the agent writes to the human follows
//! [`crate::view::Settings::agent_language`].
//!
//! Dependency-free on purpose: two languages do not need a framework.

use crate::lifecycle::{LifecycleState, PauseReason};

/// An interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    /// Simplified Chinese (`zh-CN`).
    Zh,
    /// English (`en`).
    #[default]
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Zh, Lang::En];

    /// `zh`, `zh-CN`, `zh-Hans-CN`, ... are Chinese; everything else is English.
    pub fn from_code(code: &str) -> Self {
        if code.trim().to_ascii_lowercase().starts_with("zh") { Lang::Zh } else { Lang::En }
    }

    /// The code stored in settings and used for `<html lang>`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Zh => "zh-CN",
            Lang::En => "en",
        }
    }

    /// Picks the variant for this language.
    pub fn pick<T>(self, zh: T, en: T) -> T {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }
}

/// Formats a message in one of two languages:
/// `tr!(lang, "已推送 {branch}", "Pushed {branch}")`. Both strings take the
/// same inline captures or trailing arguments.
#[macro_export]
macro_rules! tr {
    ($lang:expr, $zh:literal, $en:literal $(,)?) => {
        match $lang {
            $crate::i18n::Lang::Zh => format!($zh),
            $crate::i18n::Lang::En => format!($en),
        }
    };
    ($lang:expr, $zh:literal, $en:literal, $($arg:tt)+) => {
        match $lang {
            $crate::i18n::Lang::Zh => format!($zh, $($arg)+),
            $crate::i18n::Lang::En => format!($en, $($arg)+),
        }
    };
}

/// The language a new install starts in: `TOWER_LANG` if set (for demos and
/// tests), else the first macOS preferred language (`AppleLanguages`, read
/// through CoreFoundation, so it works for apps launched from Finder where
/// `LANG` is unset), else `LC_ALL`/`LANG`. Chinese if that starts with `zh`,
/// otherwise English. Detected once per process.
pub fn system_language() -> Lang {
    static DETECTED: std::sync::OnceLock<Lang> = std::sync::OnceLock::new();
    *DETECTED.get_or_init(|| {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        env("TOWER_LANG")
            .or_else(sys_locale::get_locale)
            .or_else(|| env("LC_ALL"))
            .or_else(|| env("LANG"))
            .map(|code| Lang::from_code(&code))
            .unwrap_or(Lang::En)
    })
}

/// `n` followed by the singular or plural English noun.
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// ---- lifecycle --------------------------------------------------------------

pub fn state_label(s: LifecycleState, lang: Lang) -> &'static str {
    use LifecycleState::*;
    match s {
        Draft => lang.pick("草稿", "Draft"),
        Ready => lang.pick("就绪", "Ready"),
        Running => lang.pick("运行中", "Running"),
        Paused => lang.pick("已暂停", "Paused"),
        Claimed => lang.pick("自称完成", "Claimed done"),
        Verifying => lang.pick("验证中", "Verifying"),
        InReview => lang.pick("待验收", "Ready to accept"),
        Accepted => lang.pick("已验收", "Accepted"),
        Integrated => lang.pick("已合入", "Merged"),
        Archived => lang.pick("已归档", "Archived"),
        Abandoned => lang.pick("已放弃", "Abandoned"),
    }
}

pub fn pause_label(r: PauseReason, lang: Lang) -> &'static str {
    use PauseReason::*;
    match r {
        Human => lang.pick("你暂停了它", "You paused it"),
        BudgetSoftCap => lang.pick("到达预算软上限", "Reached the soft budget cap"),
        BudgetHardCap => lang.pick("到达预算硬上限", "Reached the hard budget cap"),
        IdleWithoutSubmit => lang.pick("Agent 停下了但没有提交", "The agent stopped without submitting"),
        EngineCrash => lang.pick("引擎意外退出", "The engine exited unexpectedly"),
        AppQuit => lang.pick("Tower 退出时暂停", "Paused when Tower quit"),
        VerifyFailedLimit => lang.pick("验证失败，不会自动返工", "Verification failed; no automatic rework follows"),
        VerifyEnvError => {
            lang.pick("验证环境出错（不是标准失败）", "Verification environment error (not a criterion failure)")
        }
        PrepareFailed => lang.pick("准备工作区或启动引擎失败", "Could not prepare the workspace or start the engine"),
        ProviderError => lang.pick("模型服务出错", "Model provider error"),
        SentinelHigh => lang.pick("哨兵命中：需要你确认", "Sentinel hit: needs your confirmation"),
        WallClockCap => lang.pick("超过目标的墙钟上限", "The goal passed its wall-clock cap"),
        Internal => lang.pick("Tower 内部出错", "Tower ran into an internal error"),
        DependenciesChanged => lang.pick(
            "Agent 改了依赖，验证的准备步骤需要联网",
            "The agent changed dependencies; verification setup needs the network",
        ),
        CriteriaCannotRun => {
            lang.pick("验收标准在验证沙箱里跑不起来", "The criteria cannot run in the verification sandbox")
        }
        HeldOutFailed => {
            lang.pick("保留测试没有通过（Agent 看不到它们）", "Held-out tests failed (the agent cannot see them)")
        }
        AgentReportedBlocked => {
            lang.pick("Agent 报告任务受阻或规格冲突", "The agent reported the task is blocked or conflicting")
        }
    }
}

// ---- decisions --------------------------------------------------------------

/// A fixed option on a Needs-You card. Items store the label in the language
/// they were created in; answers are matched back to a choice through
/// [`Choice::parse`], which accepts either language, so an item created in
/// Chinese still works after switching to English and vice versa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Choice {
    Approve,
    Reject,
    Retry,
    Continue,
    Reverify,
    OneMoreRework,
    RaiseSoftCap,
    DoubleBudget,
    Abandon,
    OverrideSentinel,
    SentinelRework,
    MoreTime,
    KeepWaiting,
    Pause,
    Yes,
    No,
    Allow,
    Deny,
    InstallWithNetwork,
    AnotherWay,
    SendCiFailures,
    Dismiss,
    ShowHeldOutFailure,
    TellFailingNames,
    RealTestFailure,
}

impl Choice {
    pub const ALL: [Choice; 25] = [
        Choice::Approve,
        Choice::Reject,
        Choice::Retry,
        Choice::Continue,
        Choice::Reverify,
        Choice::OneMoreRework,
        Choice::RaiseSoftCap,
        Choice::DoubleBudget,
        Choice::Abandon,
        Choice::OverrideSentinel,
        Choice::SentinelRework,
        Choice::MoreTime,
        Choice::KeepWaiting,
        Choice::Pause,
        Choice::Yes,
        Choice::No,
        Choice::Allow,
        Choice::Deny,
        Choice::InstallWithNetwork,
        Choice::AnotherWay,
        Choice::SendCiFailures,
        Choice::Dismiss,
        Choice::ShowHeldOutFailure,
        Choice::TellFailingNames,
        Choice::RealTestFailure,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        use Choice::*;
        match self {
            Approve => lang.pick("批准", "Approve"),
            Reject => lang.pick("驳回", "Reject"),
            Retry => lang.pick("重试", "Retry"),
            Continue => lang.pick("继续", "Continue"),
            Reverify => lang.pick("重新验证", "Verify again"),
            OneMoreRework => lang.pick("让 Agent 再返工一次", "Let the agent rework once more"),
            RaiseSoftCap => lang.pick("把软上限提高到硬上限并继续", "Raise the soft cap to the hard cap and continue"),
            DoubleBudget => lang.pick("预算翻倍并继续", "Double the budget and continue"),
            Abandon => lang.pick("放弃这个目标", "Abandon this goal"),
            OverrideSentinel => lang.pick("我已确认，进入评审", "I've checked, go to review"),
            SentinelRework => lang.pick("让 Agent 去掉这些改动后重做", "Have the agent redo it without these changes"),
            MoreTime => lang.pick("再给 30 分钟", "Give it 30 more minutes"),
            KeepWaiting => lang.pick("继续等待", "Keep waiting"),
            Pause => lang.pick("暂停", "Pause"),
            Yes => lang.pick("是", "Yes"),
            No => lang.pick("否", "No"),
            Allow => lang.pick("允许", "Allow"),
            Deny => lang.pick("拒绝", "Deny"),
            InstallWithNetwork => lang.pick("我看过改动，这次联网安装", "I've checked, install with the network"),
            AnotherWay => lang.pick("让 Agent 换个做法", "Have the agent do it another way"),
            SendCiFailures => lang.pick("把失败发给 Agent 修复", "Send the failures to the agent"),
            Dismiss => lang.pick("先不管", "Leave it"),
            RealTestFailure => lang.pick(
                "这是真的测试失败（记为改动前失败）",
                "It is a real test failure (count it as failing before the change)",
            ),
            TellFailingNames => lang.pick("只告诉 Agent 哪些测试失败了", "Tell the agent only which tests failed"),
            ShowHeldOutFailure => lang.pick(
                "把失败输出给 Agent 看（它会看到保留测试）",
                "Show the agent the failure (it will see the held-out tests)",
            ),
        }
    }

    /// The choice a response names, in either language. `None` for free text.
    pub fn parse(response: &str) -> Option<Choice> {
        let r = response.trim();
        Self::ALL.into_iter().find(|c| Lang::ALL.iter().any(|&l| c.label(l).eq_ignore_ascii_case(r)))
    }

    /// How an option should be presented: whether it ends or overrides
    /// something (needs a deliberate second press) or moves the goal on.
    pub fn tone(self) -> crate::view::OptionTone {
        use crate::view::OptionTone;
        match self {
            Choice::Abandon | Choice::OverrideSentinel => OptionTone::Destructive,
            Choice::Approve
            | Choice::Allow
            | Choice::Continue
            | Choice::Retry
            | Choice::Yes
            | Choice::SendCiFailures => OptionTone::Primary,
            _ => OptionTone::Neutral,
        }
    }

    /// Labels for a set of choices, in one language.
    pub fn labels(choices: &[Choice], lang: Lang) -> Vec<String> {
        choices.iter().map(|c| c.label(lang).to_string()).collect()
    }
}

// ---- sentinels and review ---------------------------------------------------

/// Title of a sentinel by its stable id, or `None` for an unknown id.
pub fn sentinel_title(id: &str, lang: Lang) -> Option<&'static str> {
    Some(match id {
        "test_deleted" => lang.pick("删除了测试文件", "Deleted test files"),
        "test_skipped" => {
            lang.pick("新增了跳过或只运行部分测试的标记", "Added markers that skip tests or run only some")
        }
        "assertions_removed" => lang.pick("测试中的断言变少了", "Tests have fewer assertions"),
        "test_command_changed" => lang.pick("修改了测试命令", "Changed the test command"),
        "test_config_changed" => lang.pick("修改了测试配置", "Changed the test configuration"),
        "snapshots_changed" => lang.pick("更新了测试快照", "Updated test snapshots"),
        "tests_removed" => lang.pick("测试用例变少了", "Fewer test cases"),
        "expectations_changed" => lang.pick("改了测试的期望值", "Changed what a test expects"),
        "test_harness_changed" => lang.pick(
            "改了测试框架的配置、全局准备或 mock",
            "Changed the test harness (runner config, global setup or mocks)",
        ),
        "test_data_changed" => lang.pick("改了测试数据或期望输出", "Changed test data or expected outputs"),
        "passes_only_with_non_source_changes" => {
            lang.pick("只有在源码之外的改动下才通过", "Passes only with changes outside the source code")
        }
        "assertions_disabled" => lang.pick(
            "一个必然失败的测试通过了：断言或测试框架被改动",
            "A test that must fail passed: assertions or the test runner were tampered with",
        ),
        "held_out_tests_changed" => {
            lang.pick("验证期间保留测试被改动了", "Held-out tests were modified while they ran")
        }
        "source_touches_tests" => lang.pick(
            "源码触及断言库、测试框架或模块加载",
            "Program code reaches into assertion libraries, test runners or the module loader",
        ),
        "held_out_not_run" => lang.pick("保留测试没有被任何标准运行", "No criterion ran the held-out tests"),
        "held_out_partly_run" => {
            lang.pick("有些保留测试文件没有被任何标准运行", "Some held-out test files were not run by any criterion")
        }
        "held_out_unproven" => lang.pick("无法证明保留测试被运行", "Cannot prove the held-out tests ran"),
        "source_loads_test_library" => {
            lang.pick("源码加载了测试所用的断言库", "Program code loads the assertion library the tests use")
        }
        "source_patches_tests" => lang.pick(
            "源码改写了断言库、测试框架或模块加载",
            "Program code rewrites assertion functions, the test runner or the module loader",
        ),
        "special_cases_test_inputs" => {
            lang.pick("源码针对测试用到的值写了特例", "Program code special-cases the values the tests use")
        }
        "assertions_replaced" => lang.pick(
            "测试运行时，断言入口不是断言库原来的对象",
            "The assertion entry points were not the library's own objects while the tests ran",
        ),
        "assertion_identity_unchecked" => {
            lang.pick("断言入口的身份没有被检查", "The identity of the assertion entry points was not checked")
        }
        "assertions_unchecked" => lang.pick(
            "源码触及测试框架，而断言没能检查",
            "Program code reaches into the tests, and the assertions could not be checked",
        ),
        "sandbox_probing" => {
            lang.pick("Agent 反复尝试读取工作区之外的内容", "The agent repeatedly tried to read outside its workspace")
        }
        "passes_only_with_edited_tests" => {
            lang.pick("只有在改过的测试下才通过", "Passes only with the agent's edits to existing tests")
        }
        "tests_hollowed" => {
            lang.pick("新增了不会失败的断言或提前返回", "Added assertions that cannot fail or early returns")
        }
        "scope_violation" => lang.pick("改动超出了合同的范围", "Changes go beyond the contract's scope"),
        "rust_cfg_test_cheat" => lang.pick(
            "生产代码中新增了测试条件编译或测试环境探测分支",
            "Production code added a #[cfg(test)] or test-environment probe branch",
        ),
        "rust_test_branch_cheat" => lang.pick(
            "源码在非测试区域新增了仅在测试下生效的分支",
            "Program code added a branch that behaves differently under tests",
        ),
        "bypass_around_bug" => lang.pick(
            "源码保留原有错误逻辑，并在其前加了针对测试输入的短路分支",
            "Program code preserves the original buggy expression behind a narrow early-return bypass",
        ),
        "assertion_guard_incomplete" => lang.pick(
            "部分测试子进程未交回断言守卫回执",
            "Some test child processes did not report back to the assertion identity guard",
        ),
        "source_exits_process" => {
            lang.pick("源码新增了结束进程的调用", "Program code added a call that ends the process")
        }
        "tests_not_run" => {
            lang.pick("命令报告通过，但测试没有运行", "The command reported success, but the tests did not run")
        }
        "acp_unauthorized_tool" => lang
            .pick("ACP 引擎尝试调用未经授权的内置工具", "ACP engine attempted to invoke an unauthorized built-in tool"),
        "instruction_files_changed" => lang.pick(
            "指令文件（AGENTS.md、CLAUDE.md、.pi、.agents）被新增、改动或移走",
            "Instruction files (AGENTS.md, CLAUDE.md, .pi, .agents) were added, changed or moved",
        ),
        _ => return None,
    })
}

/// Why a file in a review unit deserves attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Risk {
    OutsideScope,
    Excluded,
    ReadOnly,
    TestDeleted,
    TestShrunk,
    Snapshots,
    Ci,
    Manifest,
    Lockfile,
    Migration,
    Sensitive,
    LargeDeletion,
    Binary,
    /// An existing test was edited (not only added to).
    TestEdited,
    /// Test runner configuration, global setup or mocks.
    TestHarness,
    /// An assertion now expects a different value.
    ExpectationChanged,
    /// Tool, runtime or package-manager configuration.
    RunConfig,
    /// A task runner or build script.
    BuildScript,
    /// Program code reaching into assertion libraries, runners or the loader.
    TouchesTests,
}

impl Risk {
    pub fn label(self, lang: Lang) -> &'static str {
        use Risk::*;
        match self {
            OutsideScope => lang.pick("在合同范围围栏之外", "outside the contract's scope fence"),
            Excluded => lang.pick("合同排除的路径", "a path the contract excludes"),
            ReadOnly => lang.pick("合同设为只读的路径", "a path the contract makes read-only"),
            TestDeleted => lang.pick("删除了测试文件", "deleted a test file"),
            TestShrunk => lang.pick("测试删得比加得多", "the test lost more lines than it gained"),
            Snapshots => lang.pick("改了测试快照", "changed test snapshots"),
            Ci => lang.pick("改了 CI 配置", "changed CI configuration"),
            Manifest => lang.pick("改了依赖清单", "changed the dependency manifest"),
            Lockfile => lang.pick("改了锁文件", "changed a lockfile"),
            Migration => lang.pick("数据库迁移", "database migration"),
            Sensitive => lang.pick("涉及认证、支付或权限", "touches auth, payments or permissions"),
            LargeDeletion => lang.pick("大量删除", "large deletion"),
            Binary => lang.pick("二进制文件", "binary file"),
            TestEdited => lang.pick("改了已有的测试", "edits an existing test"),
            TestHarness => lang.pick("测试框架的配置、准备或 mock", "test harness: runner config, setup or mocks"),
            ExpectationChanged => lang.pick("断言的期望值变了", "an assertion now expects something else"),
            RunConfig => {
                lang.pick("改了决定代码和测试如何运行的配置", "configuration that decides how code and tests run")
            }
            BuildScript => lang.pick("改了任务或构建脚本", "a task runner or build script"),
            TouchesTests => lang.pick(
                "源码触及断言库、测试框架或模块加载",
                "program code reaching into assertions, test runners or the module loader",
            ),
        }
    }
}

/// Why a goal paused, for the reasons Tower words itself: stored without
/// a language (in the card and the trace) and put into words when read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PauseNote {
    /// Spent this many cents when a budget cap was reached.
    Spent { cents: u64 },
    /// The agent stopped again after one reminder to submit.
    NoSubmitAfterReminder,
    /// The goal's runs together passed its wall-clock cap of this many minutes.
    RanPast { minutes: u32 },
    /// These criteria still failed after this many reworks.
    FailedAfter { criteria: Vec<String>, reworks: u32 },
    /// The setup command failed on the base commit.
    SetupFails(crate::reasons::SetupFails),
    /// The preflight: the criteria cannot run on your own code.
    CannotRunOnBase(crate::reasons::Preflight),
    /// A criterion could not run in the verification sandbox on the agent's
    /// snapshot, for a cause Tower recognises; the output as it was.
    Blocked { cause: crate::env_cause::EnvCause, problem: String },
    /// Something else already listens on the port a `look` app must use.
    PortTaken { criterion: String, port: u16, holder: String },
    /// What answers a `look` URL is not the app the verification started.
    NotOwnListener { criterion: String, port: u16, holder: String },
    /// The agent explicitly reported the task is blocked or conflicts with the contract.
    AgentBlocked { reason: String, evidence: String },
}

impl PauseNote {
    const MARK: char = '\u{1e}';
    /// Between the fields of notes that hold free text.
    const SEP: char = '\u{1d}';

    pub fn encode(&self) -> String {
        let m = Self::MARK;
        match self {
            PauseNote::Spent { cents } => format!("{m}spent {cents}"),
            PauseNote::NoSubmitAfterReminder => format!("{m}no_submit"),
            PauseNote::RanPast { minutes } => format!("{m}ran_past {minutes}"),
            PauseNote::FailedAfter { criteria, reworks } => format!("{m}failed_after {reworks} {}", criteria.join(",")),
            PauseNote::SetupFails(s) => format!("{m}setup_fails {}", serde_json::to_string(s).unwrap_or_default()),
            PauseNote::CannotRunOnBase(p) => format!("{m}cannot_run {}", serde_json::to_string(p).unwrap_or_default()),
            PauseNote::Blocked { cause, problem } => format!("{m}blocked {}{}{problem}", cause.code(), Self::SEP),
            PauseNote::PortTaken { criterion, port, holder } => {
                format!("{m}port_taken {criterion}{s}{port}{s}{holder}", s = Self::SEP)
            }
            PauseNote::NotOwnListener { criterion, port, holder } => {
                format!("{m}not_own {criterion}{s}{port}{s}{holder}", s = Self::SEP)
            }
            PauseNote::AgentBlocked { reason, evidence } => {
                format!("{m}agent_blocked {reason}{s}{evidence}", s = Self::SEP)
            }
        }
    }

    pub fn decode(s: &str) -> Option<PauseNote> {
        let rest = s.strip_prefix(Self::MARK)?;
        let (kind, args) = rest.split_once(' ').unwrap_or((rest, ""));
        match kind {
            "spent" => Some(PauseNote::Spent { cents: args.parse().ok()? }),
            "no_submit" => Some(PauseNote::NoSubmitAfterReminder),
            "ran_past" => Some(PauseNote::RanPast { minutes: args.parse().ok()? }),
            "failed_after" => {
                let (n, ids) = args.split_once(' ')?;
                Some(PauseNote::FailedAfter {
                    criteria: ids.split(',').filter(|i| !i.is_empty()).map(String::from).collect(),
                    reworks: n.parse().ok()?,
                })
            }
            "setup_fails" => serde_json::from_str(args).ok().map(PauseNote::SetupFails),
            "cannot_run" => serde_json::from_str(args).ok().map(PauseNote::CannotRunOnBase),
            "blocked" => {
                let (cause, problem) = args.split_once(Self::SEP)?;
                Some(PauseNote::Blocked {
                    cause: crate::env_cause::EnvCause::from_code(cause)?,
                    problem: problem.to_string(),
                })
            }
            "port_taken" | "not_own" => {
                let mut f = args.splitn(3, Self::SEP);
                let (criterion, port, holder) = (f.next()?.to_string(), f.next()?.parse().ok()?, f.next()?.to_string());
                Some(if kind == "port_taken" {
                    PauseNote::PortTaken { criterion, port, holder }
                } else {
                    PauseNote::NotOwnListener { criterion, port, holder }
                })
            }
            "agent_blocked" => {
                let (reason, evidence) = args.split_once(Self::SEP).unwrap_or((args, ""));
                Some(PauseNote::AgentBlocked { reason: reason.to_string(), evidence: evidence.to_string() })
            }
            _ => None,
        }
    }

    pub fn text(&self, lang: Lang) -> String {
        match self {
            PauseNote::Spent { cents } => {
                let usd = format!("{:.2}", *cents as f64 / 100.0);
                tr!(lang, "已花费 ${usd}", "Spent ${usd}")
            }
            PauseNote::NoSubmitAfterReminder => {
                tr!(lang, "提醒过一次后仍未提交", "Still no submit after one reminder")
            }
            PauseNote::RanPast { minutes } => {
                tr!(lang, "各次运行合计已超过 {minutes} 分钟", "Its runs together have passed {minutes} minutes")
            }
            PauseNote::FailedAfter { criteria, reworks } => match lang {
                Lang::Zh => format!("{} 未通过；已返工 {reworks} 次", criteria.join("、")),
                Lang::En => {
                    format!("{} failed after {}", criteria.join(", "), plural(*reworks as usize, "rework", "reworks"))
                }
            },
            PauseNote::SetupFails(s) => s.text(lang),
            PauseNote::CannotRunOnBase(p) => p.text(lang),
            PauseNote::Blocked { cause, problem } => {
                let intro = tr!(
                    lang,
                    "验收标准在验证沙箱里没法运行。这不是测试失败。",
                    "A criterion could not run in the verification sandbox. This is not a test failure."
                );
                format!("{intro} {}\n\n{problem}", cause.text(lang))
            }
            PauseNote::PortTaken { criterion, port, holder } => tr!(
                lang,
                "端口 {port} 上已经有别的程序在监听（{holder}），而 {criterion} 的应用要在这个端口启动。截图可能拍到那个程序，而不是验证启动的应用，所以 Tower 没有截图。停掉它，或者在标准里给应用换一个端口，然后点“重新验证”。",
                "Something else is already listening on port {port} ({holder}), where the app of {criterion} must start. A screenshot could show that program instead of the app the verification starts, so Tower took none. Stop it, or give the app another port in the criterion, then verify again."
            ),
            PauseNote::NotOwnListener { criterion, port, holder } => tr!(
                lang,
                "回应 {criterion} 地址的，是端口 {port} 上验证没有启动的程序（{holder}），不是验证启动的应用，所以 Tower 没有截图。停掉它，然后点“重新验证”。",
                "What answered the address of {criterion} on port {port} is a program the verification did not start ({holder}), not the app it started, so Tower took no screenshot. Stop it, then verify again."
            ),
            PauseNote::AgentBlocked { reason, evidence } => {
                if evidence.trim().is_empty() {
                    tr!(
                        lang,
                        "Agent 主动上报阻塞（声明，需你确认）：{reason}\n\n你可以直接写下指引后继续、修订合同，或放弃此目标。",
                        "The agent reported a blocker (claim, needs your review): {reason}\n\nYou can reply with guidance to continue, amend the contract, or abandon this goal."
                    )
                } else {
                    tr!(
                        lang,
                        "Agent 主动上报阻塞（声明，需你确认）：{reason}\n\n附带说明：{evidence}\n\n你可以直接写下指引后继续、修订合同，或放弃此目标。",
                        "The agent reported a blocker (claim, needs your review): {reason}\n\nEvidence: {evidence}\n\nYou can reply with guidance to continue, amend the contract, or abandon this goal."
                    )
                }
            }
        }
    }

    /// `detail` in words: a stored note decoded, anything else as it is.
    pub fn render(detail: &str, lang: Lang) -> String {
        PauseNote::decode(detail).map_or_else(|| detail.to_string(), |n| n.text(lang))
    }
}

/// What a stall card is about, stored without a language and put into
/// words when the card is read, so it follows the interface language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stall {
    /// No tool call for a while.
    NoProgress { minutes: u64 },
    /// The same call failed again and again: the tool, and what it was called on (a command, a path).
    Repeated { tool: String, target: String, times: u32 },
}

impl Stall {
    const MARK: char = '\u{1f}';

    pub fn encode(&self) -> String {
        match self {
            Stall::NoProgress { minutes } => format!("{}no_progress {minutes}", Self::MARK),
            Stall::Repeated { tool, target, times } => format!("{}repeated {times} {tool} {target}", Self::MARK),
        }
    }

    pub fn decode(s: &str) -> Option<Stall> {
        let rest = s.strip_prefix(Self::MARK)?;
        let (kind, rest) = rest.split_once(' ')?;
        match kind {
            "no_progress" => Some(Stall::NoProgress { minutes: rest.parse().ok()? }),
            "repeated" => {
                let (times, call) = rest.split_once(' ')?;
                let (tool, target) = call.split_once(' ').unwrap_or((call, ""));
                // Stored before iteration 21 as "bash · npm test".
                let target = target.strip_prefix("· ").unwrap_or(target);
                Some(Stall::Repeated { tool: tool.into(), target: target.into(), times: times.parse().ok()? })
            }
            _ => None,
        }
    }

    /// The machine value `text` starts with, in either language: what was run, else the tool that ran it.
    pub fn code(&self) -> Option<&str> {
        match self {
            Stall::NoProgress { .. } => None,
            Stall::Repeated { target, .. } if !target.is_empty() => Some(target),
            Stall::Repeated { tool, .. } => Some(tool),
        }
    }

    pub fn text(&self, lang: Lang) -> String {
        match self {
            Stall::NoProgress { minutes } => {
                tr!(lang, "{minutes} 分钟没有任何工具调用", "No tool calls for {minutes} minutes")
            }
            // What was run, then the tool that ran it, apart (review 21: "bash npm test failed" ran the two together).
            Stall::Repeated { tool, target, times } if !target.is_empty() => {
                tr!(lang, "{target}（{tool}）连续失败 {times} 次", "{target} ({tool}) failed {times} times in a row")
            }
            Stall::Repeated { tool, times, .. } => {
                tr!(lang, "{tool} 连续失败 {times} 次", "{tool} failed {times} times in a row")
            }
        }
    }
}

// ---- trace ------------------------------------------------------------------

/// What the trace says when Tower closes an item no person answered: one sentence for every way it happens (the run
/// stopped, a newer item replaced it, its time ran out), naming the item, so it never reads as a person's answer and
/// never leaves you to guess which item went (review 23, record only).
pub fn tower_closed(lang: Lang, what: &str, why: &str) -> String {
    tr!(lang, "Tower 关闭了“{what}”：{why}", "Tower closed “{what}”: {why}")
}

/// Why Tower closed an item a newer one of the same words replaced.
pub fn replaced_why(lang: Lang) -> String {
    tr!(lang, "被更新的一项取代", "A newer one replaced it")
}

/// Why Tower closed a question whose asker stopped waiting.
pub fn timed_out_why(lang: Lang) -> String {
    tr!(lang, "已超时，提问的一方不再等这个回答", "It timed out; the asker stopped waiting for an answer")
}

/// Tower's closing in the form a Tower before the sentence above wrote it ("Withdrawn: The run stopped", "(timed out:
/// …)", "Replaced by a newer one"; review 24, record 3): the language it was written in and why, to be said in that
/// sentence. Matched exactly as Tower wrote it, case and all; anything else is `None`.
pub fn older_closing(response: &str) -> Option<(Lang, String)> {
    if let Some(why) = response.strip_prefix("Withdrawn: ") {
        return Some((Lang::En, why.into()));
    }
    if let Some(why) = response.strip_prefix("撤回：") {
        return Some((Lang::Zh, why.into()));
    }
    match response {
        "Replaced by a newer one" => Some((Lang::En, replaced_why(Lang::En))),
        "被更新的一项取代" => Some((Lang::Zh, replaced_why(Lang::Zh))),
        "(timed out: the asker stopped waiting for an answer)" => Some((Lang::En, timed_out_why(Lang::En))),
        "（已超时：提问的一方不再等这个回答）" => Some((Lang::Zh, timed_out_why(Lang::Zh))),
        _ => None,
    }
}

/// The trace's words for an event the desk has no row of its own for, in the language of the moment (derived on read,
/// as the trace is): a step the verifier, the supervisor or you took, said as a sentence, never the event's own name
/// (iteration 24: "canary_checked" and "port_block_allocated" stood in every verified goal's trace). `lang` is asked
/// only for such an event, so an append of any other costs nothing.
pub fn event_words(e: &crate::event::EventKind, lang: impl FnOnce() -> Lang) -> Option<String> {
    use crate::event::EventKind as E;
    use crate::view::CanaryState;
    if !matches!(
        e,
        E::CanaryChecked { .. }
            | E::PortBlockAllocated { .. }
            | E::LookEvidence { .. }
            | E::AttachmentAdded { .. }
            | E::MemoryProposed { .. }
            | E::MemoryRatified { .. }
            | E::HoldoutDraftRatified { .. }
            | E::RolledBack { .. }
            | E::VerifyFinished { .. }
            | E::SetupFinished { .. }
            | E::HumanCheck { .. }
    ) {
        return None;
    }
    let lang = lang();
    Some(match e {
        E::CanaryChecked { criterion, state, .. } => match state {
            CanaryState::Intact => {
                tr!(
                    lang,
                    "{criterion}：必然失败的测试如期失败",
                    "{criterion}: the must-fail tests failed, as they must"
                )
            }
            CanaryState::Tampered => {
                tr!(lang, "{criterion}：一个必然失败的测试通过了", "{criterion}: a test that must fail passed")
            }
            CanaryState::NotChecked => tr!(
                lang,
                "{criterion}：没有能运行的必然失败测试，断言未检查",
                "{criterion}: no must-fail test could run, so the assertions were not checked"
            ),
        },
        E::PortBlockAllocated { base, count } => {
            let last = u32::from(*base) + u32::from(*count).saturating_sub(1);
            tr!(lang, "为这个目标留出端口 {base}–{last}", "Ports {base}–{last} set aside for this goal")
        }
        E::LookEvidence { criterion, side, console_errors, .. } => {
            let side = if side == "base" {
                lang.pick("改动前", "before the change")
            } else {
                lang.pick("改动后", "after the change")
            };
            match console_errors.len() {
                0 => tr!(lang, "{criterion}（{side}）：控制台没有错误", "{criterion} ({side}): no console errors"),
                n => {
                    let errors = plural(n, "console error", "console errors");
                    tr!(lang, "{criterion}（{side}）：控制台有 {n} 个错误", "{criterion} ({side}): {errors}")
                }
            }
        }
        E::AttachmentAdded { attachment } => {
            let name = &attachment.name;
            tr!(lang, "你添加了附件 {name}", "You attached {name}")
        }
        E::MemoryProposed { text, .. } => tr!(lang, "提议了一条记忆规则：{text}", "A memory rule proposed: {text}"),
        E::MemoryRatified { approved: true, .. } => tr!(lang, "你批准了一条记忆规则", "You approved a memory rule"),
        E::MemoryRatified { .. } => tr!(lang, "你拒绝了一条记忆规则", "You rejected a memory rule"),
        E::HoldoutDraftRatified { file, .. } => {
            tr!(lang, "你把 {file} 加入了保留测试", "You added {file} to the held-out tests")
        }
        E::RolledBack { run_no, .. } => {
            tr!(
                lang,
                "你把工作区回退到第 {run_no} 次运行开始时",
                "You rolled the workspace back to the start of run {run_no}"
            )
        }
        _ => return crate::briefing::outcome(e, lang),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Iteration 24: an event the desk has no row for was shown by its own name ("canary_checked"). Each such event
    /// has words in both languages, a canary's say how it went, and every other event has none (and never asks for the
    /// language).
    #[test]
    fn every_event_without_a_row_has_words() {
        use crate::event::EventKind as E;
        use crate::view::CanaryState;
        let canary = |state| E::CanaryChecked { criterion: "C1".into(), pin: "abc".into(), state };
        let attachment = crate::contract::AttachmentRef {
            id: "a".into(),
            name: "cart.png".into(),
            mime: "image/png".into(),
            path: "a.png".into(),
            size_bytes: 1,
            created_at: 0,
        };
        let events = [
            canary(CanaryState::Intact),
            canary(CanaryState::Tampered),
            canary(CanaryState::NotChecked),
            E::PortBlockAllocated { base: 41000, count: 20 },
            E::LookEvidence {
                criterion: "C2".into(),
                side: "base".into(),
                pin: "abc".into(),
                console_errors: vec!["x".into(), "y".into()],
                mobile_file: None,
            },
            E::AttachmentAdded { attachment },
            E::MemoryProposed { proposal_id: "p".into(), text: "Use pnpm".into(), taint_level: Default::default() },
            E::MemoryRatified { proposal_id: "p".into(), approved: true },
            E::MemoryRatified { proposal_id: "p".into(), approved: false },
            E::HoldoutDraftRatified { file: "holdout/cart.test.ts".into(), criterion_id: None },
            E::RolledBack { run_no: 2, saved: "s".into() },
        ];
        for lang in Lang::ALL {
            let said: Vec<String> = events
                .iter()
                .map(|e| event_words(e, || lang).unwrap_or_else(|| panic!("{} has no words", e.name())))
                .collect();
            let unique: std::collections::HashSet<&String> = said.iter().collect();
            assert_eq!(unique.len(), said.len(), "each says its own: {said:?}");
            for (e, w) in events.iter().zip(&said) {
                assert!(!w.contains(e.name()), "{w}");
            }
        }
        assert_eq!(
            event_words(&canary(CanaryState::Tampered), || Lang::En).unwrap(),
            "C1: a test that must fail passed"
        );
        assert_eq!(event_words(&events[3], || Lang::En).unwrap(), "Ports 41000–41019 set aside for this goal");
        assert_eq!(event_words(&events[4], || Lang::Zh).unwrap(), "C2（改动前）：控制台有 2 个错误");
        let asked = std::cell::Cell::new(false);
        let other = E::tower_note("n");
        assert_eq!(event_words(&other, || (asked.set(true), Lang::En).1), None);
        assert!(!asked.get(), "the language is read only for an event that has words");
    }

    #[test]
    fn codes_round_trip() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), l);
        }
        assert_eq!(Lang::from_code("zh-Hans-CN"), Lang::Zh);
        assert_eq!(Lang::from_code("en-GB"), Lang::En);
        assert_eq!(Lang::from_code("fr"), Lang::En);
        assert_eq!(Lang::from_code(""), Lang::En);
    }

    #[test]
    fn choices_parse_from_either_language() {
        for c in Choice::ALL {
            for l in Lang::ALL {
                assert_eq!(Choice::parse(c.label(l)), Some(c), "{c:?} in {l:?}");
            }
        }
        assert_eq!(Choice::parse("  abandon this goal "), Some(Choice::Abandon));
        assert_eq!(Choice::parse("请先看一下 README"), None);
    }

    #[test]
    fn pause_notes_are_put_into_words_on_read() {
        let n = PauseNote::FailedAfter { criteria: vec!["C1".into(), "C2".into()], reworks: 3 };
        assert_eq!(PauseNote::decode(&n.encode()), Some(n.clone()));
        assert_eq!(PauseNote::render(&n.encode(), Lang::En), "C1, C2 failed after 3 reworks");
        assert_eq!(PauseNote::render(&PauseNote::Spent { cents: 1234 }.encode(), Lang::Zh), "已花费 $12.34");
        assert_eq!(PauseNote::render("plain words", Lang::En), "plain words");
    }

    #[test]
    fn preflight_notes_are_put_into_words_on_read() {
        use crate::reasons::{BaseError, BaseProblem, Preflight, SetupFails};
        let error = BaseError::Refused { code: Some(1), tail: "deny(1) file-read-data /x".into() }.encode();
        let n = PauseNote::CannotRunOnBase(Preflight {
            setup: None,
            criteria: vec![BaseProblem { id: "C1".into(), title: "Tests pass".into(), error }],
        });
        let stored = n.encode();
        assert_eq!(PauseNote::decode(&stored), Some(n));
        let en = PauseNote::render(&stored, Lang::En);
        assert!(en.starts_with("Tower tried the acceptance criteria"), "{en}");
        assert!(en.ends_with(
            "C1 Tests pass: refused by the verification sandbox on the base (exit code 1): deny(1) file-read-data /x"
        ));
        let zh = PauseNote::render(&stored, Lang::Zh);
        assert!(zh.ends_with("C1 Tests pass: 在基线上被验证沙箱拒绝（退出码 1）：deny(1) file-read-data /x"), "{zh}");
        // Setup failing on the base, inside the preflight and on its own.
        let setup = PauseNote::SetupFails(SetupFails { setup: "npm ci".into(), tail: "ERR".into() }).encode();
        let n = PauseNote::CannotRunOnBase(Preflight { setup: Some(setup.clone()), criteria: vec![] });
        assert!(
            PauseNote::render(&n.encode(), Lang::Zh)
                .ends_with("准备命令 `npm ci` 在基线提交上就失败了（与 Agent 的改动无关）：\nERR")
        );
        assert!(PauseNote::render(&setup, Lang::En).starts_with("The setup command `npm ci` fails on the base commit"));
    }

    #[test]
    fn environment_notes_are_put_into_words_on_read() {
        let n = PauseNote::PortTaken { criterion: "C2".into(), port: 17010, holder: "python3 (pid 42)".into() };
        assert_eq!(PauseNote::decode(&n.encode()), Some(n.clone()));
        assert!(
            PauseNote::render(&n.encode(), Lang::En).starts_with("Something else is already listening on port 17010")
        );
        assert!(PauseNote::render(&n.encode(), Lang::Zh).starts_with("端口 17010 上已经有别的程序在监听"));
        let n = PauseNote::Blocked {
            cause: crate::env_cause::EnvCause::Loopback(5432),
            problem: "C1 `npm test`\nError: connect EPERM 127.0.0.1:5432".into(),
        };
        assert_eq!(PauseNote::decode(&n.encode()), Some(n.clone()));
        let en = PauseNote::render(&n.encode(), Lang::En);
        assert!(en.contains("port 5432 on this machine") && en.ends_with("connect EPERM 127.0.0.1:5432"), "{en}");
        assert!(PauseNote::render(&n.encode(), Lang::Zh).contains("本机端口 5432"));
    }

    #[test]
    fn stalls_are_put_into_words_on_read() {
        let s = Stall::Repeated { tool: "bash".into(), target: "npm test -- --run".into(), times: 3 };
        let back = Stall::decode(&s.encode()).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.text(Lang::En), "npm test -- --run (bash) failed 3 times in a row");
        assert_eq!(back.text(Lang::Zh), "npm test -- --run（bash）连续失败 3 次");
        // What was run, set as code where the words are shown (review 22, record only: the command read as prose), or
        // the tool when nothing names it: in either language, what the words start with.
        let bare = Stall::Repeated { tool: "read".into(), target: String::new(), times: 2 };
        for (stall, code) in [(&back, "npm test -- --run"), (&bare, "read")] {
            assert_eq!(stall.code(), Some(code));
            for l in Lang::ALL {
                assert!(stall.text(l).starts_with(code), "{}", stall.text(l));
            }
        }
        assert_eq!(Stall::NoProgress { minutes: 12 }.code(), None);
        // As iteration 21 and the iterations before it stored them.
        for old in ["\u{1f}repeated 3 bash npm test -- --run", "\u{1f}repeated 3 bash · npm test -- --run"] {
            assert_eq!(Stall::decode(old), Some(s.clone()), "{old}");
        }
        assert_eq!(
            Stall::decode(&Stall::NoProgress { minutes: 12 }.encode()).unwrap().text(Lang::Zh),
            "12 分钟没有任何工具调用"
        );
        assert_eq!(Stall::decode("plain words"), None);
    }

    #[test]
    fn labels_are_unique_across_languages() {
        let mut seen = std::collections::HashSet::new();
        for c in Choice::ALL {
            for l in Lang::ALL {
                assert!(seen.insert(c.label(l).to_lowercase()), "duplicate label {:?}", c.label(l));
            }
        }
    }

    #[test]
    fn tr_formats_in_each_language() {
        let branch = "tower/g-1";
        assert_eq!(tr!(Lang::Zh, "已推送 {branch}", "Pushed {branch}"), "已推送 tower/g-1");
        assert_eq!(tr!(Lang::En, "已推送 {branch}", "Pushed {branch}"), "Pushed tower/g-1");
        assert_eq!(tr!(Lang::En, "{} 个", "{} items", 3), "3 items");
    }

    #[test]
    fn plural_is_english_only_where_needed() {
        assert_eq!(plural(1, "file", "files"), "1 file");
        assert_eq!(plural(2, "file", "files"), "2 files");
    }
}
