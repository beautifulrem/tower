//! Goal event log entries (`docs/06` §6.2.1).
//!
//! Every change to a goal is appended as one of these, in a single writer, in
//! the same transaction that updates the projections. The log is the source
//! of truth for the trace view, the ledger and the re-entry briefing.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::contract::{AttachmentRef, Contract};
use crate::honesty::ClaimKind;
use crate::lifecycle::{LifecycleState, PauseReason};
use crate::mode::Mode;
use crate::ops::TaintLevel;
use crate::view::{HeldOutProof, PrStatus};

/// Who produced an event. Maps onto the honesty grammar's registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Source {
    /// The harness measured it.
    Fact,
    /// The agent's environment showed it.
    Observation,
    /// The agent said it.
    Claim,
    /// A human did it.
    Human,
    /// Tower bookkeeping.
    System,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Observation => "observation",
            Self::Claim => "claim",
            Self::Human => "human",
            Self::System => "system",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "fact" => Self::Fact,
            "observation" => Self::Observation,
            "claim" => Self::Claim,
            "human" => Self::Human,
            "system" => Self::System,
            _ => return None,
        })
    }
}

// Events are serialized as soon as they are created, so the size of the
// largest variant (a whole contract) costs nothing worth boxing for.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum EventKind {
    GoalCreated {
        title: String,
    },
    ContractRatified {
        contract: Contract,
    },
    StateChanged {
        from: LifecycleState,
        to: LifecycleState,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<PauseReason>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    WorkspacePrepared {
        workspace: String,
        base_commit: String,
    },
    SessionAttached {
        session_file: String,
        /// The engine whose session this is: only that engine resumes it
        /// (ADR-243). Absent in events written before it was recorded; no
        /// engine resumes such a session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        engine: Option<String>,
    },
    /// The satellite and scratch directories were deleted to free disk space.
    WorkspaceRemoved,
    RunStarted {
        run_no: u32,
        purpose: String,
        /// The workspace snapshot when the run began, kept so the human can
        /// roll back to it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        start_pin: Option<String>,
    },
    RunEnded {
        run_no: u32,
        outcome: String,
        /// The workspace snapshot Tower took once it knew the run had stopped
        /// (its engine gone, nothing it started left running): what the run
        /// left. Only a change after it can be the human's (ADR-243).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        end_pin: Option<String>,
        /// The contract version of the goal brief this run's engine took: the
        /// run's first message carried it and the engine accepted it
        /// (ADR-243). Absent when the run sent no brief, or Tower could not
        /// tell (the engine refused or never answered, or Tower quit first):
        /// the next session that resumes it is briefed again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        brief: Option<u32>,
        /// The run's first message was never taken by its engine (it refused
        /// it, died on it, or the run ended before): what it carried of
        /// yours goes with the next run's.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(optional, as = "Option<bool>")]
        unopened: bool,
        /// How long the run ran, in milliseconds of Tower's monotonic clock
        /// (sleep not counted): the goal's wall-clock budget is the sum over
        /// its runs (F-039). For a run Tower's exit cut short, the time from
        /// its start to the last thing it recorded. Absent in events written
        /// before it was recorded, which count for nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        ran_ms: Option<u64>,
    },
    ModeChanged {
        mode: Mode,
    },
    /// The text sent to the engine (prompt, steer, follow-up). Shown in the
    /// trace marked as "Tower 注入" so every injected token is visible.
    Injected {
        channel: String,
        text: String,
        /// The text carries the goal brief built from this contract version
        /// (ADR-243). Whether the engine took it is on the run's end
        /// (`RunEnded::brief`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        brief: Option<u32>,
    },
    ToolStarted {
        call_id: String,
        tool: String,
        summary: String,
    },
    ToolEnded {
        call_id: String,
        tool: String,
        is_error: bool,
        summary: String,
        duration_ms: i64,
        /// What the call was about (its start summary), so the trace can
        /// show it without pairing start and end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        target: Option<String>,
        /// The sandbox refused something the call tried (a read or write
        /// outside the goal's directories).
        #[serde(default)]
        denied: bool,
    },
    /// One assistant message, truncated for the trace.
    AssistantMessage {
        text: String,
    },
    Claim {
        claim_id: String,
        claim: ClaimKind,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        criterion: Option<String>,
    },
    Submitted {
        summary: String,
    },
    Pinned {
        pin: String,
        files: u32,
        additions: u32,
        deletions: u32,
    },
    VerifyStarted {
        pin: String,
        /// The contract version this verification judges, read once when it starts (ADR-242). An older event has
        /// none: its results count for no contract.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        contract_version: Option<u32>,
    },
    SetupFinished {
        command: String,
        ok: bool,
        exit_code: Option<i32>,
        duration_ms: i64,
    },
    CriterionResult {
        criterion: String,
        pin: String,
        passed: bool,
        exit_code: Option<i32>,
        duration_ms: i64,
        output_tail: String,
        /// At least one held-out test file is proven to have run in it: a
        /// result "with held-out tests". Never true without that proof.
        #[serde(default)]
        held_out: bool,
        /// Run with the held-out tests present (the output is for the human
        /// only, never the agent): which of them proved they ran.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held_out_proof: Option<HeldOutProof>,
        /// The contract version of the verification that produced it: only a result of the goal's current version
        /// counts (ADR-242). An older event has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        contract_version: Option<u32>,
        /// The command that ran, for the record and for display only. Whether a result counts is decided by the
        /// contract version: setup, the network, the scope and the held-out set feed verification too.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        command: Option<String>,
        /// It failed once and passed on its immediate rerun. Kept on the result for the rest of the verification;
        /// a pass on a rerun counts only for a criterion that passed on the base (F-013).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        flaky: Option<bool>,
        /// The key of what the verification ran with besides the snapshot and the contract: the setup command in
        /// effect, the project's held-out patterns and the held-out tests' content (F-092, ADR-242). The result
        /// counts only while the project's are the same. An older event has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        inputs: Option<String>,
    },
    VerifyFinished {
        pin: String,
        passed: bool,
        env_error: bool,
        /// The contract version it verified. The snapshot is verified only if that is still the goal's version
        /// when it finishes (an amendment while it ran is not verified).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        contract_version: Option<u32>,
        /// The tree the criteria ran on, as the verifier's checkout fetched it from the workspace (every object hashed
        /// as it arrived). Acceptance seals exactly this tree (F-088). None when no checkout ran (no machine criteria,
        /// or it stopped before the snapshot) and in events an older Tower wrote.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tree: Option<String>,
        /// The key of its verification inputs, as on `CriterionResult`: the snapshot stays verified only while the
        /// project's are the same.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        inputs: Option<String>,
    },
    /// The criterion's command run in a clean checkout of the base commit,
    /// before any change. A criterion that already passes there does not
    /// prove the goal is done ("red before, green after").
    BaselineResult {
        criterion: String,
        command: String,
        base: String,
        passed: bool,
        /// Why the criterion could not run on the base at all (then `passed`
        /// means nothing).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        error: Option<String>,
    },
    /// A screenshot for a `look` criterion, taken by the verifier on the
    /// base (`side` = "base") or on the agent's snapshot ("pin"). `error`
    /// says why there is none.
    LookCaptured {
        criterion: String,
        side: String,
        pin: String,
        file: Option<String>,
        error: Option<String>,
    },
    /// The criterion run on the verified snapshot with only the agent's
    /// source changes kept (tests, configuration, scripts and package
    /// settings as they were on the base). Older events: with the agent's
    /// edits to existing tests undone.
    OriginalTestsResult {
        criterion: String,
        pin: String,
        passed: bool,
    },
    /// The must-fail canary on a criterion that proved the change.
    CanaryChecked {
        criterion: String,
        pin: String,
        state: crate::view::CanaryState,
    },
    /// Loopback opened for a criterion's verification runs (all of this Mac
    /// except what already listens when a command starts): `why` is `base`
    /// (its command was refused loopback on your own, unchanged code) or
    /// `project` (the project's setting, from an earlier such finding).
    LoopbackOpened {
        criterion: String,
        command: String,
        why: String,
    },
    /// Agent-environment observation: a command matching a criterion ran there.
    Observed {
        criterion: String,
        passed: bool,
    },
    InboxOpened {
        item_id: String,
        title: String,
    },
    InboxResolved {
        item_id: String,
        response: String,
        /// Tower closed it (the asker stopped waiting, the run ended, a newer item replaced it): no person answered, and
        /// the trace never says one did (review 22 follow-up: "Your answer: Replaced by a newer one").
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        auto: bool,
    },
    Steered {
        text: String,
        /// What the person wrote, when Tower put words of its own around it; empty when it only told the agent what the
        /// person did. Without it `text` is theirs. The trace says "You", and learning takes a rule, from their words only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        said: Option<String>,
    },
    HumanCheck {
        criterion: String,
        checked: bool,
        /// The snapshot the human judged: the check counts only while it is the goal's snapshot (ADR-242). An
        /// older event has none, and counts on none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        pin: Option<String>,
        /// The contract version whose wording of the criterion the human judged: an amendment (a reworded
        /// criterion, another one under the same id) needs it judged again. An older event has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        contract_version: Option<u32>,
    },
    ClaimReviewed {
        claim_id: String,
        approved: bool,
    },
    /// The goal's measured spend, all its runs together (F-039): each engine
    /// process's own count is what that run added, never the goal's total.
    CostUpdated {
        total_usd: f64,
        /// A run spent what its engine could not price (it reported no cost):
        /// `total_usd` is what was measured, a lower bound, from now on.
        /// Absent while every run's spend was measured.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        unmeasured: Option<bool>,
    },
    BranchWritten {
        branch: String,
        commit: String,
    },
    EngineError {
        message: String,
    },
    Note {
        text: String,
        /// Tower wrote it, its own record of what happened (`EventKind::tower_note`); the trace marks it as Tower's, as it
        /// marks Tower's closing of a card (review 24, record only 1). A `notify` from the engine (Pi, or an extension it
        /// loaded) is not Tower's and stays unmarked, and so does a note written before this field: an unmarked line,
        /// never a mark that may be wrong.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        tower: bool,
        /// It records that you undid the last rollback, which cannot be undone again.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        undid_rollback: bool,
    },
    /// A sentinel found something in the verified snapshot that a passing
    /// test run would hide (deleted tests, skipped tests, a changed test
    /// command, writes outside the scope).
    SentinelHit {
        sentinel: String,
        severity: u8,
        title: String,
        detail: String,
    },
    /// A stall detector fired while the agent kept running.
    Stalled {
        detector: String,
        detail: String,
    },
    /// Files the human changed in the workspace while the goal was paused.
    HumanEdited {
        files: Vec<String>,
    },
    /// Git-ignored local files copied into a workspace or checkout.
    LocalFilesCopied {
        files: Vec<String>,
    },
    /// The human pushed the accepted branch (and maybe opened a PR).
    /// The human put the workspace back to where run `run_no` started;
    /// `saved` is the snapshot of what was there, for undoing it.
    RolledBack {
        run_no: u32,
        saved: String,
    },
    /// The human allowed verification's setup to use the network for the
    /// dependency changes with this fingerprint.
    SetupNetworkApproved {
        fingerprint: String,
    },
    /// The pull request's state and checks as GitHub reports them, recorded
    /// when they change.
    PrChecked {
        url: String,
        status: PrStatus,
    },
    BranchPushed {
        remote: String,
        branch: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pr_url: Option<String>,
    },
    /// Layered model escalation switched models after repeated failed reworks (`docs/18` P1.2).
    ModelEscalated {
        from_model: String,
        to_model: String,
        rework_cycle: u32,
    },
    /// The agent honestly reported the task is blocked or conflicts with the contract.
    AgentBlocked {
        reason: String,
        #[serde(default)]
        evidence: String,
    },
    /// A visible criterion failed once and passed on immediate 1x rerun.
    CriterionFlaky {
        criterion: String,
        pin: String,
        first_output_tail: String,
    },
    /// Additional structured evidence captured during a `look` verification run.
    LookEvidence {
        criterion: String,
        side: String,
        pin: String,
        #[serde(default)]
        console_errors: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        mobile_file: Option<String>,
    },
    /// A human attached a multimodal image file to this goal.
    AttachmentAdded {
        attachment: AttachmentRef,
    },
    /// A candidate memory rule entered the human ratification queue.
    MemoryProposed {
        proposal_id: String,
        text: String,
        taint_level: TaintLevel,
    },
    /// A human approved or rejected a memory proposal.
    MemoryRatified {
        proposal_id: String,
        approved: bool,
    },
    /// Dynamic loopback port block reserved for this goal.
    PortBlockAllocated {
        base: u16,
        count: u16,
    },
    /// A human explicitly ratified a synthetic holdout test draft into `holdout/`.
    HoldoutDraftRatified {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        criterion_id: Option<String>,
    },
}

impl EventKind {
    /// A note in Tower's own words: what it did or saw, or what you did through it.
    pub fn tower_note(text: impl Into<String>) -> Self {
        Self::Note { text: text.into(), tower: true, undid_rollback: false }
    }

    /// The register an event is shown in.
    pub fn source(&self) -> Source {
        match self {
            Self::Claim { .. } | Self::Submitted { .. } | Self::AssistantMessage { .. } | Self::AgentBlocked { .. } => {
                Source::Claim
            }
            Self::Observed { .. } => Source::Observation,
            Self::InboxResolved { auto: true, .. } => Source::System,
            Self::Steered { said: Some(said), .. } if said.is_empty() => Source::System,
            Self::ContractRatified { .. }
            | Self::InboxResolved { .. }
            | Self::Steered { .. }
            | Self::HumanCheck { .. }
            | Self::ClaimReviewed { .. }
            | Self::SetupNetworkApproved { .. }
            | Self::RolledBack { .. }
            | Self::AttachmentAdded { .. }
            | Self::MemoryRatified { .. }
            | Self::HoldoutDraftRatified { .. } => Source::Human,
            Self::SentinelHit { .. }
            | Self::Stalled { .. }
            | Self::HumanEdited { .. }
            | Self::LocalFilesCopied { .. }
            | Self::BranchPushed { .. }
            | Self::PrChecked { .. }
            | Self::ToolStarted { .. }
            | Self::ToolEnded { .. }
            | Self::Pinned { .. }
            | Self::VerifyStarted { .. }
            | Self::SetupFinished { .. }
            | Self::CriterionResult { .. }
            | Self::CriterionFlaky { .. }
            | Self::BaselineResult { .. }
            | Self::OriginalTestsResult { .. }
            | Self::CanaryChecked { .. }
            | Self::LookCaptured { .. }
            | Self::LookEvidence { .. }
            | Self::VerifyFinished { .. }
            | Self::CostUpdated { .. }
            | Self::BranchWritten { .. }
            | Self::WorkspacePrepared { .. }
            | Self::ModelEscalated { .. }
            | Self::PortBlockAllocated { .. } => Source::Fact,
            _ => Source::System,
        }
    }

    /// Whether a goal's details (`GoalDetail`, its diff) may read differently after it. No wildcard: a new kind of event
    /// has to say.
    pub fn changes_detail(&self) -> bool {
        match self {
            Self::Note { undid_rollback, .. } => *undid_rollback,
            Self::ModeChanged { .. }
            | Self::Injected { .. }
            | Self::ToolStarted { .. }
            | Self::ToolEnded { .. }
            | Self::AssistantMessage { .. }
            | Self::InboxResolved { .. }
            | Self::Steered { .. }
            | Self::CostUpdated { .. }
            | Self::PrChecked { .. } => false,
            Self::GoalCreated { .. }
            | Self::ContractRatified { .. }
            | Self::StateChanged { .. }
            | Self::WorkspacePrepared { .. }
            | Self::SessionAttached { .. }
            | Self::WorkspaceRemoved
            | Self::RunStarted { .. }
            | Self::RunEnded { .. }
            | Self::Claim { .. }
            | Self::Submitted { .. }
            | Self::Pinned { .. }
            | Self::VerifyStarted { .. }
            | Self::SetupFinished { .. }
            | Self::CriterionResult { .. }
            | Self::BaselineResult { .. }
            | Self::OriginalTestsResult { .. }
            | Self::CanaryChecked { .. }
            | Self::LoopbackOpened { .. }
            | Self::LookCaptured { .. }
            | Self::VerifyFinished { .. }
            | Self::Observed { .. }
            | Self::InboxOpened { .. }
            | Self::HumanCheck { .. }
            | Self::ClaimReviewed { .. }
            | Self::BranchWritten { .. }
            | Self::EngineError { .. }
            | Self::SentinelHit { .. }
            | Self::Stalled { .. }
            | Self::HumanEdited { .. }
            | Self::LocalFilesCopied { .. }
            | Self::BranchPushed { .. }
            | Self::SetupNetworkApproved { .. }
            | Self::RolledBack { .. }
            | Self::ModelEscalated { .. }
            | Self::AgentBlocked { .. }
            | Self::CriterionFlaky { .. }
            | Self::LookEvidence { .. }
            | Self::AttachmentAdded { .. }
            | Self::MemoryProposed { .. }
            | Self::MemoryRatified { .. }
            | Self::PortBlockAllocated { .. }
            | Self::HoldoutDraftRatified { .. } => true,
        }
    }

    /// Stable short name, used as an index column.
    pub fn name(&self) -> &'static str {
        match self {
            Self::GoalCreated { .. } => "goal_created",
            Self::ContractRatified { .. } => "contract_ratified",
            Self::StateChanged { .. } => "state_changed",
            Self::WorkspacePrepared { .. } => "workspace_prepared",
            Self::SessionAttached { .. } => "session_attached",
            Self::WorkspaceRemoved => "workspace_removed",
            Self::RunStarted { .. } => "run_started",
            Self::RunEnded { .. } => "run_ended",
            Self::ModeChanged { .. } => "mode_changed",
            Self::Injected { .. } => "injected",
            Self::ToolStarted { .. } => "tool_started",
            Self::ToolEnded { .. } => "tool_ended",
            Self::AssistantMessage { .. } => "assistant_message",
            Self::Claim { .. } => "claim",
            Self::Submitted { .. } => "submitted",
            Self::Pinned { .. } => "pinned",
            Self::VerifyStarted { .. } => "verify_started",
            Self::SetupFinished { .. } => "setup_finished",
            Self::CriterionResult { .. } => "criterion_result",
            Self::BaselineResult { .. } => "baseline_result",
            Self::OriginalTestsResult { .. } => "original_tests_result",
            Self::CanaryChecked { .. } => "canary_checked",
            Self::LoopbackOpened { .. } => "loopback_opened",
            Self::LookCaptured { .. } => "look_captured",
            Self::VerifyFinished { .. } => "verify_finished",
            Self::Observed { .. } => "observed",
            Self::InboxOpened { .. } => "inbox_opened",
            Self::InboxResolved { .. } => "inbox_resolved",
            Self::Steered { .. } => "steered",
            Self::HumanCheck { .. } => "human_check",
            Self::ClaimReviewed { .. } => "claim_reviewed",
            Self::CostUpdated { .. } => "cost_updated",
            Self::BranchWritten { .. } => "branch_written",
            Self::EngineError { .. } => "engine_error",
            Self::Note { .. } => "note",
            Self::SentinelHit { .. } => "sentinel_hit",
            Self::Stalled { .. } => "stalled",
            Self::HumanEdited { .. } => "human_edited",
            Self::LocalFilesCopied { .. } => "local_files_copied",
            Self::BranchPushed { .. } => "branch_pushed",
            Self::PrChecked { .. } => "pr_checked",
            Self::SetupNetworkApproved { .. } => "setup_network_approved",
            Self::RolledBack { .. } => "rolled_back",
            Self::ModelEscalated { .. } => "model_escalated",
            Self::AgentBlocked { .. } => "agent_blocked",
            Self::CriterionFlaky { .. } => "criterion_flaky",
            Self::LookEvidence { .. } => "look_evidence",
            Self::AttachmentAdded { .. } => "attachment_added",
            Self::MemoryProposed { .. } => "memory_proposed",
            Self::MemoryRatified { .. } => "memory_ratified",
            Self::PortBlockAllocated { .. } => "port_block_allocated",
            Self::HoldoutDraftRatified { .. } => "holdout_draft_ratified",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 24 (record only 1): the desk marks a note as Tower's by its `tower` field. Tower's own note carries it; the
    /// engine's does not, and neither does one written before the field, which reads as not Tower's.
    #[test]
    fn a_note_says_whether_tower_wrote_it() {
        let own =
            serde_json::to_value(EventKind::tower_note("Tower cancelled “Deploy?”: The run was stopping")).unwrap();
        assert_eq!(
            own,
            serde_json::json!({"kind": "note", "text": "Tower cancelled “Deploy?”: The run was stopping", "tower": true})
        );
        let sent =
            serde_json::to_value(EventKind::Note { text: "Compacting".into(), tower: false, undid_rollback: false })
                .unwrap();
        assert_eq!(sent, serde_json::json!({"kind": "note", "text": "Compacting"}));
        let older: EventKind =
            serde_json::from_value(serde_json::json!({"kind": "note", "text": "Run 2 ended"})).unwrap();
        assert_eq!(older, EventKind::Note { text: "Run 2 ended".into(), tower: false, undid_rollback: false });
    }

    /// ADR-243: a run's end pin and brief are optional both ways: a run end an older Tower wrote reads as before (no
    /// end pin: no edit after it is said to be the human's; no brief: the next session is briefed), and one without
    /// them reads the same in an older Tower.
    #[test]
    fn a_runs_end_pin_is_optional_both_ways() {
        let older: EventKind =
            serde_json::from_value(serde_json::json!({"kind": "run_ended", "run_no": 2, "outcome": "paused"})).unwrap();
        assert_eq!(
            older,
            EventKind::RunEnded {
                run_no: 2,
                outcome: "paused".into(),
                end_pin: None,
                brief: None,
                unopened: false,
                ran_ms: None
            }
        );
        let ended = EventKind::RunEnded {
            run_no: 2,
            outcome: "crashed".into(),
            end_pin: Some("abc".into()),
            brief: Some(3),
            unopened: false,
            ran_ms: Some(1_500),
        };
        assert_eq!(serde_json::to_value(&ended).unwrap()["end_pin"], "abc");
        assert_eq!(serde_json::to_value(&ended).unwrap()["brief"], 3);
        assert_eq!(serde_json::to_value(&ended).unwrap()["ran_ms"], 1_500);
        let plain = EventKind::RunEnded {
            run_no: 2,
            outcome: "paused".into(),
            end_pin: None,
            brief: None,
            unopened: false,
            ran_ms: None,
        };
        assert_eq!(
            serde_json::to_value(plain).unwrap(),
            serde_json::json!({"kind": "run_ended", "run_no": 2, "outcome": "paused"})
        );
    }

    /// F-039: a cost update's `unmeasured` is optional both ways, as a run end's `ran_ms` is: one an older Tower wrote
    /// reads as measured, and a measured one reads the same in an older Tower.
    #[test]
    fn a_cost_updates_unmeasured_mark_is_optional_both_ways() {
        let older: EventKind =
            serde_json::from_value(serde_json::json!({"kind": "cost_updated", "total_usd": 1.5})).unwrap();
        assert_eq!(older, EventKind::CostUpdated { total_usd: 1.5, unmeasured: None });
        let measured = EventKind::CostUpdated { total_usd: 1.5, unmeasured: None };
        assert_eq!(
            serde_json::to_value(measured).unwrap(),
            serde_json::json!({"kind": "cost_updated", "total_usd": 1.5})
        );
        let not = EventKind::CostUpdated { total_usd: 1.5, unmeasured: Some(true) };
        assert_eq!(serde_json::to_value(not).unwrap()["unmeasured"], true);
    }

    /// ADR-243: a session's engine and a brief's contract version are optional both ways, as the end pin is: a
    /// session an older Tower attached has no engine (no engine resumes it), and a prompt without a brief reads the
    /// same in an older Tower.
    #[test]
    fn a_sessions_engine_and_a_briefs_version_are_optional_both_ways() {
        let older: EventKind =
            serde_json::from_value(serde_json::json!({"kind": "session_attached", "session_file": "s.jsonl"})).unwrap();
        assert_eq!(older, EventKind::SessionAttached { session_file: "s.jsonl".into(), engine: None });
        let older: EventKind =
            serde_json::from_value(serde_json::json!({"kind": "injected", "channel": "steer", "text": "x"})).unwrap();
        assert_eq!(older, EventKind::Injected { channel: "steer".into(), text: "x".into(), brief: None });
        let plain = EventKind::Injected { channel: "steer".into(), text: "x".into(), brief: None };
        assert_eq!(
            serde_json::to_value(plain).unwrap(),
            serde_json::json!({"kind": "injected", "channel": "steer", "text": "x"})
        );
        let briefed = EventKind::Injected { channel: "prompt".into(), text: "# Goal".into(), brief: Some(3) };
        assert_eq!(serde_json::to_value(&briefed).unwrap()["brief"], 3);
        let attached = EventKind::SessionAttached { session_file: "a.json".into(), engine: Some("claude-code".into()) };
        assert_eq!(serde_json::to_value(&attached).unwrap()["engine"], "claude-code");
    }

    /// The list of docs/06 §6.4: what the details do not show. Everything else counts.
    #[test]
    fn every_event_says_whether_the_detail_changed() {
        let of = |json: serde_json::Value| serde_json::from_value::<EventKind>(json).unwrap();
        for quiet in [
            serde_json::json!({"kind": "tool_started", "call_id": "1", "tool": "bash", "summary": ""}),
            serde_json::json!({"kind": "tool_ended", "call_id": "1", "tool": "bash", "is_error": false, "summary": "", "duration_ms": 1}),
            serde_json::json!({"kind": "mode_changed", "mode": "thinking"}),
            serde_json::json!({"kind": "assistant_message", "text": ""}),
            serde_json::json!({"kind": "cost_updated", "total_usd": 1.0}),
            serde_json::json!({"kind": "inbox_resolved", "item_id": "I", "response": ""}),
            serde_json::json!({"kind": "steered", "text": ""}),
            serde_json::json!({"kind": "injected", "channel": "prompt", "text": ""}),
            serde_json::json!({"kind": "pr_checked", "url": "", "status": {"state": "open", "passed": 1, "failed": 0, "pending": 0, "failing": []}}),
            serde_json::json!({"kind": "note", "text": "Compacting"}),
        ] {
            let event = of(quiet);
            assert!(!event.changes_detail(), "{event:?}");
        }
        for told in [
            serde_json::json!({"kind": "note", "text": "", "undid_rollback": true}),
            serde_json::json!({"kind": "goal_created", "title": ""}),
            serde_json::json!({"kind": "state_changed", "from": "running", "to": "paused"}),
            serde_json::json!({"kind": "workspace_prepared", "workspace": "", "base_commit": ""}),
            serde_json::json!({"kind": "session_attached", "session_file": ""}),
            serde_json::json!({"kind": "workspace_removed"}),
            serde_json::json!({"kind": "run_started", "run_no": 1, "purpose": ""}),
            serde_json::json!({"kind": "run_ended", "run_no": 1, "outcome": ""}),
            serde_json::json!({"kind": "claim", "claim_id": "", "claim": "next", "text": ""}),
            serde_json::json!({"kind": "submitted", "summary": ""}),
            serde_json::json!({"kind": "pinned", "pin": "", "files": 1, "additions": 1, "deletions": 1}),
            serde_json::json!({"kind": "verify_started", "pin": ""}),
            serde_json::json!({"kind": "setup_finished", "command": "", "ok": true, "exit_code": 0, "duration_ms": 1}),
            serde_json::json!({"kind": "criterion_result", "criterion": "C1", "pin": "", "passed": true, "exit_code": 0, "duration_ms": 1, "output_tail": ""}),
            serde_json::json!({"kind": "verify_finished", "pin": "", "passed": true, "env_error": false}),
            serde_json::json!({"kind": "baseline_result", "criterion": "C1", "command": "", "base": "", "passed": true}),
            serde_json::json!({"kind": "look_captured", "criterion": "C1", "side": "pin", "pin": "", "file": null, "error": null}),
            serde_json::json!({"kind": "original_tests_result", "criterion": "C1", "pin": "", "passed": true}),
            serde_json::json!({"kind": "canary_checked", "criterion": "C1", "pin": "", "state": "tampered"}),
            serde_json::json!({"kind": "loopback_opened", "criterion": "C1", "command": "", "why": "base"}),
            serde_json::json!({"kind": "observed", "criterion": "C1", "passed": true}),
            serde_json::json!({"kind": "inbox_opened", "item_id": "I", "title": ""}),
            serde_json::json!({"kind": "human_check", "criterion": "C1", "checked": true}),
            serde_json::json!({"kind": "claim_reviewed", "claim_id": "", "approved": true}),
            serde_json::json!({"kind": "branch_written", "branch": "", "commit": ""}),
            serde_json::json!({"kind": "engine_error", "message": ""}),
            serde_json::json!({"kind": "sentinel_hit", "sentinel": "", "severity": 1, "title": "", "detail": ""}),
            serde_json::json!({"kind": "stalled", "detector": "", "detail": ""}),
            serde_json::json!({"kind": "human_edited", "files": []}),
            serde_json::json!({"kind": "local_files_copied", "files": []}),
            serde_json::json!({"kind": "rolled_back", "run_no": 1, "saved": ""}),
            serde_json::json!({"kind": "setup_network_approved", "fingerprint": ""}),
            serde_json::json!({"kind": "branch_pushed", "remote": "", "branch": ""}),
            serde_json::json!({"kind": "model_escalated", "from_model": "", "to_model": "", "rework_cycle": 1}),
            serde_json::json!({"kind": "agent_blocked", "reason": ""}),
            serde_json::json!({"kind": "criterion_flaky", "criterion": "C1", "pin": "", "first_output_tail": ""}),
            serde_json::json!({"kind": "look_evidence", "criterion": "C1", "side": "pin", "pin": ""}),
            serde_json::json!({"kind": "memory_proposed", "proposal_id": "", "text": "", "taint_level": "standard"}),
            serde_json::json!({"kind": "memory_ratified", "proposal_id": "", "approved": true}),
            serde_json::json!({"kind": "port_block_allocated", "base": 1, "count": 10}),
            serde_json::json!({"kind": "holdout_draft_ratified", "file": ""}),
        ] {
            let event = of(told);
            assert!(event.changes_detail(), "{event:?}");
        }
        let contract = crate::contract::Contract::quick("", None, crate::Lang::En);
        assert!(EventKind::ContractRatified { contract }.changes_detail());
        let attachment = AttachmentRef {
            id: "1".into(),
            name: "a.png".into(),
            mime: "image/png".into(),
            path: "a.png".into(),
            size_bytes: 1,
            created_at: 0,
        };
        assert!(EventKind::AttachmentAdded { attachment }.changes_detail());
    }

    #[test]
    fn events_round_trip_through_json() {
        let e = EventKind::CriterionResult {
            criterion: "C1".into(),
            pin: "abc".into(),
            passed: true,
            exit_code: Some(0),
            duration_ms: 12,
            output_tail: "ok".into(),
            held_out: false,
            held_out_proof: None,
            contract_version: Some(2),
            command: Some("npm test".into()),
            flaky: Some(true),
            inputs: Some("k".into()),
        };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains("\"kind\":\"criterion_result\""));
        assert_eq!(serde_json::from_str::<EventKind>(&json).unwrap(), e);
        assert_eq!(e.source(), Source::Fact);
    }

    /// ADR-242: a verification event an older Tower wrote reads with no contract version, so it counts for none.
    #[test]
    fn an_older_verification_event_has_no_contract_version() {
        let older: EventKind = serde_json::from_value(serde_json::json!({
            "kind": "criterion_result", "criterion": "C1", "pin": "abc", "passed": true, "exit_code": 0,
            "duration_ms": 1, "output_tail": ""
        }))
        .unwrap();
        assert!(matches!(
            older,
            EventKind::CriterionResult { contract_version: None, command: None, flaky: None, inputs: None, .. }
        ));
        let older: EventKind = serde_json::from_value(serde_json::json!({
            "kind": "verify_finished", "pin": "abc", "passed": true, "env_error": false
        }))
        .unwrap();
        assert!(matches!(older, EventKind::VerifyFinished { contract_version: None, inputs: None, .. }));
    }

    #[test]
    fn agent_words_are_always_claims() {
        let e = EventKind::Submitted { summary: "done".into() };
        assert_eq!(e.source(), Source::Claim);
        let e = EventKind::AssistantMessage { text: "all tests pass".into() };
        assert_eq!(e.source(), Source::Claim);
    }
}
