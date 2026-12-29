//! Tower domain model.
//!
//! Everything in this crate is pure: no I/O, no clocks, no processes. The
//! supervisor feeds facts in and persists what comes out, which keeps the rules
//! that matter most (the lifecycle state machine, the honesty grammar and the
//! contract fences) unit-testable in isolation. The one exception is
//! [`i18n::system_language`], read once to pick a new install's language.
//!
//! Design references: `docs/02-domain-model.md`, `docs/03-goal-lifecycle.md`,
//! `docs/07-verification-and-honesty.md`.

pub mod base64;
pub mod briefing;
pub mod contract;
pub mod env_cause;
pub mod event;
pub mod honesty;
pub mod i18n;
pub mod lifecycle;
pub mod mode;
pub mod ops;
pub mod reasons;
pub mod review;
pub mod roles;
pub mod sentinel;
pub mod text;
pub mod view;

pub use contract::{
    AttachmentRef, Autonomy, Budget, Contract, ContractIssue, Criterion, CriterionKind, SandboxTier, Scope,
};
pub use event::{EventKind, Source};
pub use honesty::{ClaimKind, Consistency};
pub use i18n::Lang;
pub use lifecycle::{LifecycleState, PauseReason, Transition, TransitionError};
pub use mode::Mode;
pub use ops::{TaintClass, TaintLevel};

/// Milliseconds since the Unix epoch. Every timestamp crossing a boundary uses this.
pub type Millis = i64;
