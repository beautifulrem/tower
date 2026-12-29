//! Inputs and updates crossing the UI boundary.

use serde::{Deserialize, Serialize};
use tower_core::contract::Contract;
use tower_core::ops::{Counts, Desk};
use tower_core::view::{GoalSummary, InboxItem, ProjectView, Settings, TraceEntry};
use ts_rs::TS;

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct NewGoalInput {
    pub project_id: String,
    pub title: String,
    pub contract: Contract,
    /// Ratify immediately (the contract editor's "Ratify and start").
    pub ratify: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct NewScheduledGoalInput {
    pub project_id: String,
    pub title: String,
    pub cron_expr: String,
    pub contract_template: Contract,
    pub enabled: bool,
    pub unattended_strict: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct UpdateScheduledGoalInput {
    pub title: String,
    pub cron_expr: String,
    pub contract_template: Contract,
    pub unattended_strict: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct ReviewComment {
    pub path: String,
    /// A line of the new file.
    pub line: Option<u32>,
    /// A deleted line, by its number in the old file.
    #[serde(default)]
    #[ts(optional)]
    pub old_line: Option<u32>,
    pub text: String,
}

/// Where to open a goal's workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OpenTarget {
    Editor,
    Terminal,
    Finder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ToastLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// Pushed to the renderer. Attention-critical updates (inbox, state changes)
/// are sent immediately; summaries are coalesced (`docs/13` §13.3).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "type")]
#[ts(export)]
#[allow(clippy::large_enum_variant)] // short-lived, sent once
pub enum UiUpdate {
    Goal {
        goal: GoalSummary,
    },
    Inbox {
        items: Vec<InboxItem>,
        /// Open items put aside until later.
        snoozed: Vec<InboxItem>,
    },
    /// New trace entries, in order, batched (at most ten batches a second).
    Traces {
        entries: Vec<TraceEntry>,
    },
    /// Assistant text being streamed, for Watch mode. Not persisted.
    Stream {
        goal_id: String,
        text: String,
    },
    Projects {
        projects: Vec<ProjectView>,
    },
    Settings {
        settings: Settings,
    },
    Desk {
        desk: Desk,
    },
    Counts {
        counts: Counts,
    },
    Toast {
        level: ToastLevel,
        text: String,
        /// The goal it is about, so the interface can offer to open it (and
        /// stay quiet when you are already looking at it).
        goal_id: Option<String>,
    },
}

/// An update and its number, one more than the number of the update sent before it. A gap tells the interface that one
/// was lost on the way: it then reads the [`Snapshot`] again.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Envelope {
    pub rev: u64,
    pub update: UiUpdate,
}

/// Everything the interface keeps, read in one go: what it starts from, and starts again from.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Snapshot {
    /// The number of the latest update sent before the rest was read.
    pub rev: u64,
    pub goals: Vec<GoalSummary>,
    pub inbox: Vec<InboxItem>,
    /// Open items put aside until later.
    pub snoozed: Vec<InboxItem>,
    pub projects: Vec<ProjectView>,
    pub settings: Settings,
    pub desk: Desk,
    pub counts: Counts,
}

pub trait UiSink: Send + Sync + 'static {
    /// Takes an update. It is called on the thread the change happened on, under the lock that numbers the updates, so
    /// it must neither wait for another thread (one may be waiting for that lock) nor send an update itself.
    fn emit(&self, envelope: Envelope);
}

/// A sink that drops everything (tests, headless use).
#[derive(Debug, Default)]
pub struct NullSink;

impl UiSink for NullSink {
    fn emit(&self, _envelope: Envelope) {}
}
