use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row, params};
use tower_core::briefing;
use tower_core::contract::{Contract, CriterionKind};
use tower_core::honesty::{
    ClaimKind, Consistency, CriterionFact, admits_changing_test_machinery, judge_criterion_claim,
};
use tower_core::view::{
    BriefingItem, ClaimView, CriterionResultView, CriterionView, GoalDetail, HeldOutProof, LookView, ObservationView,
    RunView,
};
use tower_core::{EventKind, Lang, LifecycleState, Millis, Mode, PauseReason, tr};

use crate::{Result, Store, StoreError};

/// A criterion's stored baseline: its command, whether it passed, and the
/// stored reason it gave none.
pub(crate) type Baseline = (String, bool, Option<String>);

#[derive(Debug, Clone)]
pub struct NewGoal {
    pub project_id: String,
    pub title: String,
    pub contract: Contract,
}

/// Everything the supervisor needs to act on a goal.
#[derive(Debug, Clone)]
pub struct GoalRecord {
    pub id: String,
    pub project_id: String,
    pub project_root: String,
    pub base_branch: String,
    pub title: String,
    pub state: LifecycleState,
    pub pause_reason: Option<PauseReason>,
    pub mode: Mode,
    pub contract: Contract,
    pub workspace: Option<String>,
    pub base_commit: Option<String>,
    pub pin: Option<String>,
    pub verified_pin: Option<String>,
    /// The contract version `verified_pin` was verified for (ADR-242); `None` before contract versions were kept.
    pub verified_version: Option<u32>,
    /// The key of the verification inputs `verified_pin` was verified with (F-092, [`crate::inputs`]); `None`
    /// before Tower kept them.
    pub verified_inputs: Option<String>,
    /// The key of the verification inputs the project has now: `None` while the held-out tests' content has not
    /// been read since there were held-out patterns.
    pub inputs_now: Option<String>,
    pub branch: Option<String>,
    pub session_file: Option<String>,
    pub submit_summary: Option<String>,
    pub run_no: u32,
    pub rework_cycles: u32,
    pub cost_usd: f64,
    /// A run spent what its engine could not price: `cost_usd` is a lower bound (F-039).
    pub cost_unmeasured: bool,
    pub run_started_at: Option<Millis>,
    /// What the goal's ended runs took together, in milliseconds (F-039): the wall-clock budget is the goal's.
    pub wall_ms: u64,
}

impl GoalRecord {
    /// Whether evidence recorded under contract `version` (a result's, a verification's) is of the contract as it
    /// is now (ADR-242). Evidence an older Tower recorded has none: it stands as recorded only for a goal that Tower
    /// accepted, and for no contract otherwise.
    pub(crate) fn of_this_contract(&self, version: Option<u32>) -> bool {
        match version {
            Some(v) => v == self.contract.version,
            None => self.accepted_before_versions(),
        }
    }

    /// Whether evidence recorded with the verification inputs `inputs` (a result's, a verification's) is of the
    /// inputs the project has now (F-092): the setup in effect, the held-out patterns and the held-out tests'
    /// content. Evidence with no key (an older Tower's) is of none. A contract with no machine criteria runs nothing
    /// with them; an accepted goal's record stands as it was accepted (accept required the inputs to be current).
    pub fn of_these_inputs(&self, inputs: Option<&str>) -> bool {
        matches!(self.state, LifecycleState::Accepted | LifecycleState::Integrated)
            || self.contract.machine_criteria().next().is_none()
            || inputs.is_some_and(|i| self.inputs_now.as_deref() == Some(i))
    }

    /// Whether a criterion result counts now: of this snapshot, of the contract as it is and of the verification
    /// inputs as they are, from the latest verification (ADR-242, F-092). Every reader of `criterion_results`
    /// asks this.
    pub(crate) fn result_counts(
        &self,
        pin: &str,
        version: Option<u32>,
        inputs: Option<&str>,
        superseded: bool,
    ) -> bool {
        self.pin.as_deref() == Some(pin)
            && self.of_this_contract(version)
            && self.of_these_inputs(inputs)
            && !superseded
    }

    /// Whether an agent-environment observation counts now: not superseded, recorded with an explicit matching
    /// contract version (legacy rows without a version stay stale even on historically accepted goals), and bound
    /// to the current snapshot (or still unpinned while the producing run has not been pinned yet) (ADR-242).
    pub(crate) fn observation_counts(&self, pin: Option<&str>, version: Option<u32>, superseded: bool) -> bool {
        !superseded && version == Some(self.contract.version) && pin.is_none_or(|p| self.pin.as_deref() == Some(p))
    }

    /// The snapshot verified for the contract and the verification inputs as they are now: none once the contract
    /// was amended (ADR-242) or the project's setup, held-out patterns or held-out tests changed (F-092) since.
    pub fn verified_now(&self) -> Option<&str> {
        self.verified_pin.as_deref().filter(|_| {
            self.of_this_contract(self.verified_version) && self.of_these_inputs(self.verified_inputs.as_deref())
        })
    }

    /// Accepted by a Tower that kept no contract versions: its seal is written, and the history is shown as it was
    /// accepted. Only while it stays accepted (or integrated): sent back, it is verified again like any other. A goal
    /// accepted since has a verified version (accept requires one), and an amendment clears both.
    fn accepted_before_versions(&self) -> bool {
        matches!(self.state, LifecycleState::Accepted | LifecycleState::Integrated)
            && self.verified_pin.is_some()
            && self.verified_version.is_none()
    }
}

pub(crate) fn parse_state(s: &str) -> rusqlite::Result<LifecycleState> {
    LifecycleState::parse(s).ok_or_else(|| bad_value("state", s))
}

pub(crate) fn bad_value(column: &str, value: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("unexpected {column}: {value}").into(),
    )
}

pub(crate) fn json_col<T: serde::de::DeserializeOwned>(r: &Row<'_>, col: &str) -> rusqlite::Result<T> {
    let raw: String = r.get(col)?;
    serde_json::from_str(&raw).map_err(|e| bad_value(col, &e.to_string()))
}

pub(crate) fn opt_json_col<T: serde::de::DeserializeOwned>(r: &Row<'_>, col: &str) -> rusqlite::Result<Option<T>> {
    let raw: Option<String> = r.get(col)?;
    raw.map(|s| serde_json::from_str(&s).map_err(|e| bad_value(col, &e.to_string()))).transpose()
}

pub(crate) fn enum_col<T: serde::de::DeserializeOwned>(r: &Row<'_>, col: &str) -> rusqlite::Result<T> {
    let raw: String = r.get(col)?;
    serde_json::from_value(serde_json::Value::String(raw.clone())).map_err(|_| bad_value(col, &raw))
}

pub(crate) fn opt_enum_col<T: serde::de::DeserializeOwned>(r: &Row<'_>, col: &str) -> rusqlite::Result<Option<T>> {
    let raw: Option<String> = r.get(col)?;
    raw.map(|s| serde_json::from_value(serde_json::Value::String(s.clone())).map_err(|_| bad_value(col, &s)))
        .transpose()
}

pub(crate) fn enum_str<T: serde::Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        other => panic!("enum did not serialize to a string: {other:?}"),
    }
}

pub(crate) const RECORD_SQL: &str =
    "SELECT g.*, p.root AS project_root, p.base_branch AS base_branch, p.name AS project_name,
        p.setup_command AS project_setup, p.holdout_files AS project_holdout, p.held_out_digest AS project_held_out
     FROM goals g JOIN projects p ON p.id = g.project_id";

pub(crate) fn row_to_record(r: &Row<'_>) -> rusqlite::Result<GoalRecord> {
    let contract: Contract = json_col(r, "contract")?;
    let holdout: Vec<String> = json_col(r, "project_holdout")?;
    let inputs_now = crate::inputs::key(
        &contract.setup,
        &r.get::<_, String>("project_setup")?,
        &holdout,
        r.get::<_, Option<String>>("project_held_out")?.as_deref(),
    );
    Ok(GoalRecord {
        id: r.get("id")?,
        project_id: r.get("project_id")?,
        project_root: r.get("project_root")?,
        base_branch: r.get("base_branch")?,
        title: r.get("title")?,
        state: parse_state(&r.get::<_, String>("state")?)?,
        pause_reason: opt_enum_col(r, "pause_reason")?,
        mode: enum_col(r, "mode")?,
        contract,
        workspace: r.get("workspace")?,
        base_commit: r.get("base_commit")?,
        pin: r.get("pin")?,
        verified_pin: r.get("verified_pin")?,
        verified_version: r.get("verified_version")?,
        verified_inputs: r.get("verified_inputs")?,
        inputs_now,
        branch: r.get("branch")?,
        session_file: r.get("session_file")?,
        submit_summary: r.get("submit_summary")?,
        run_no: r.get("run_no")?,
        rework_cycles: r.get("rework_cycles")?,
        cost_usd: r.get("cost_usd")?,
        cost_unmeasured: r.get("cost_unmeasured")?,
        run_started_at: r.get("run_started_at")?,
        wall_ms: u64::try_from(r.get::<_, i64>("wall_ms")?).unwrap_or(0),
    })
}

impl Store {
    /// Creates a goal in `draft`. The contract is stored as a draft and only
    /// becomes binding when ratified.
    pub fn create_goal(&mut self, g: NewGoal) -> Result<GoalRecord> {
        self.project(&g.project_id)?;
        let now = self.now();
        let tx = self.conn.transaction()?;
        let seq: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM goals", [], |r| r.get(0))?;
        let id = format!("G-{seq:04}");
        tx.execute(
            "INSERT INTO goals (id, seq, project_id, title, state, contract, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'draft', ?5, ?6, ?6)",
            params![id, seq, g.project_id, g.title, serde_json::to_string(&g.contract)?, now],
        )?;
        crate::events::insert_event(&tx, &id, now, &EventKind::GoalCreated { title: g.title.clone() })?;
        tx.commit()?;
        self.goal(&id)
    }

    pub fn goal(&self, id: &str) -> Result<GoalRecord> {
        self.conn
            .query_row(&format!("{RECORD_SQL} WHERE g.id = ?1"), [id], row_to_record)
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("goal {id}")))
    }

    pub fn goals_in_state(&self, state: LifecycleState) -> Result<Vec<GoalRecord>> {
        let mut stmt = self.conn.prepare(&format!("{RECORD_SQL} WHERE g.state = ?1 ORDER BY g.seq"))?;
        let rows = stmt.query_map([state.as_str()], row_to_record)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The snapshot run `run_no` of a goal started from, if recorded.
    pub fn run_start_pin(&self, goal: &str, run_no: u32) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT start_pin FROM runs WHERE goal_id = ?1 AND run_no = ?2", params![goal, run_no], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .flatten())
    }

    /// Goals that are started but not merged yet (see
    /// [`LifecycleState::is_unmerged_work`]).
    pub fn unmerged_goals(&self) -> Result<Vec<GoalRecord>> {
        let mut out = Vec::new();
        for state in [
            LifecycleState::Running,
            LifecycleState::Claimed,
            LifecycleState::Verifying,
            LifecycleState::InReview,
            LifecycleState::Paused,
            LifecycleState::Accepted,
        ] {
            out.extend(self.goals_in_state(state)?);
        }
        Ok(out)
    }

    /// Replaces the draft contract (before ratification) or the title.
    pub fn update_draft(&mut self, id: &str, title: &str, contract: &Contract) -> Result<()> {
        let g = self.goal(id)?;
        if g.state != LifecycleState::Draft {
            return Err(StoreError::Conflict(tr!(
                self.lang(),
                "只有草稿可以直接修改合同；已批准的合同请修订",
                "Only a draft's contract can be edited directly; amend a ratified contract instead"
            )));
        }
        let now = self.now();
        self.conn.execute(
            "UPDATE goals SET title = ?2, contract = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, title, serde_json::to_string(contract)?, now],
        )?;
        Ok(())
    }

    pub fn mark_viewed(&mut self, id: &str) -> Result<()> {
        let now = self.now();
        self.conn.execute("UPDATE goals SET last_viewed_at = ?2 WHERE id = ?1", params![id, now])?;
        Ok(())
    }

    /// Records the files a goal's workspace changes relative to its base.
    /// Returns whether the list changed.
    pub fn set_touched(&mut self, goal: &str, files: &[String]) -> Result<bool> {
        let json = serde_json::to_string(files)?;
        let n = self
            .conn
            .execute("UPDATE goals SET touched = ?2 WHERE id = ?1 AND touched != ?2", rusqlite::params![goal, json])?;
        Ok(n > 0)
    }

    /// The criteria a human has checked on the goal's current snapshot, as the current contract words them
    /// (ADR-242): a check of another snapshot or version, or of none (made before checks kept theirs), is not a
    /// judgement of this one.
    pub(crate) fn human_checks(&self, rec: &GoalRecord) -> Result<std::collections::HashSet<String>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT criterion, checked, pin, contract_version FROM human_checks WHERE goal_id = ?1")?;
        let rows = stmt.query_map([&rec.id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<u32>>(3)?,
            ))
        })?;
        let mut out = std::collections::HashSet::new();
        for row in rows {
            let (c, checked, pin, version) = row?;
            let judged = match (pin, version) {
                (Some(pin), Some(_)) => rec.pin.as_deref() == Some(pin.as_str()) && rec.of_this_contract(version),
                // Made before checks kept their snapshot and version.
                (None, None) => rec.of_this_contract(None),
                _ => false,
            };
            if checked && judged {
                out.insert(c);
            }
        }
        Ok(out)
    }

    /// Each criterion's baseline as stored: the command it ran, whether it
    /// passed, and why it gave no baseline (a stored reason, worded on read).
    pub fn baselines(&self, id: &str) -> Result<std::collections::HashMap<String, Baseline>> {
        let mut stmt =
            self.conn.prepare("SELECT criterion, command, passed, error FROM baseline_results WHERE goal_id = ?1")?;
        let rows = stmt.query_map([id], |r| {
            Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, bool>(2)?, r.get::<_, Option<String>>(3)?)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The last result of each criterion, marked stale when it no longer counts.
    fn criterion_results(&self, rec: &GoalRecord) -> Result<HashMap<String, CriterionResultView>> {
        let mut results = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT criterion, pin, passed, exit_code, duration_ms, output_tail, at, held_out, held_out_proof, flaky,
                contract_version, superseded, inputs
             FROM criterion_results WHERE goal_id = ?1",
        )?;
        for row in stmt.query_map([&rec.id], |r| {
            let flaky_int: i64 = r.get(9)?;
            Ok((
                (
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<u32>>(10)?,
                    r.get::<_, bool>(11)?,
                    r.get::<_, Option<String>>(12)?,
                ),
                CriterionResultView {
                    pin: r.get(1)?,
                    passed: r.get(2)?,
                    exit_code: r.get(3)?,
                    duration_ms: r.get(4)?,
                    output_tail: r.get(5)?,
                    at: r.get(6)?,
                    stale: false,
                    held_out: r.get(7)?,
                    held_out_proof: r
                        .get::<_, Option<String>>(8)?
                        .and_then(|p| serde_json::from_str::<HeldOutProof>(&p).ok()),
                    flaky: (flaky_int != 0).then_some(true),
                    console_errors: Vec::new(),
                    mobile_look: None,
                },
            ))
        })? {
            let ((c, version, superseded, inputs), mut v) = row?;
            // Of another snapshot, of another contract version or other verification inputs, or of a verification
            // after which another started (ADR-242, F-092): it needs verifying again.
            v.stale = !rec.result_counts(&v.pin, version, inputs.as_deref(), superseded);
            results.insert(c, v);
        }
        Ok(results)
    }

    /// What each look criterion showed on the base and on the current pin.
    fn looks(&self, rec: &GoalRecord) -> Result<HashMap<String, LookView>> {
        let mut looks: HashMap<String, LookView> = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT criterion, side, pin, file, error, console_errors, mobile_file FROM looks WHERE goal_id = ?1",
        )?;
        for row in stmt.query_map([&rec.id], |r| {
            let errs_json: String = r.get(5)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                serde_json::from_str::<Vec<String>>(&errs_json).unwrap_or_default(),
                r.get::<_, Option<String>>(6)?,
            ))
        })? {
            let (c, side, pin, file, error, console_errors, mobile_file) = row?;
            let v = looks.entry(c).or_insert(LookView {
                base: None,
                pin: None,
                base_error: None,
                pin_error: None,
                console_errors: Vec::new(),
                mobile_base: None,
                mobile_pin: None,
            });
            if side == "base" {
                (v.base, v.base_error) = (file, error);
                if mobile_file.is_some() {
                    v.mobile_base = mobile_file;
                }
            } else if rec.pin.as_deref() == Some(pin.as_str()) {
                (v.pin, v.pin_error) = (file, error);
                if !console_errors.is_empty() {
                    v.console_errors = console_errors;
                }
                if mobile_file.is_some() {
                    v.mobile_pin = mobile_file;
                }
            }
        }
        Ok(looks)
    }

    /// Whether each criterion passed with the base's own tests, on the current pin.
    fn original_results(&self, rec: &GoalRecord) -> Result<HashMap<String, bool>> {
        let mut original = HashMap::new();
        let mut stmt = self.conn.prepare("SELECT criterion, pin, passed FROM original_results WHERE goal_id = ?1")?;
        for row in
            stmt.query_map([&rec.id], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, bool>(2)?))))?
        {
            let (c, (pin, passed)) = row?;
            if rec.pin.as_deref() == Some(pin.as_str()) {
                original.insert(c, passed);
            }
        }
        Ok(original)
    }

    /// The state of the canary in each criterion, on the current pin.
    fn canary_results(&self, rec: &GoalRecord) -> Result<HashMap<String, tower_core::view::CanaryState>> {
        let mut canary = HashMap::new();
        let mut stmt = self.conn.prepare("SELECT criterion, pin, state FROM canary_results WHERE goal_id = ?1")?;
        for row in
            stmt.query_map([&rec.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        {
            let (c, pin, state) = row?;
            if rec.pin.as_deref() == Some(pin.as_str())
                && let Ok(state) =
                    serde_json::from_value::<tower_core::view::CanaryState>(serde_json::Value::String(state))
            {
                canary.insert(c, state);
            }
        }
        Ok(canary)
    }

    /// What was last seen of each criterion's command in the agent's environment for the active scope (ADR-242).
    fn observations(&self, rec: &GoalRecord) -> Result<HashMap<String, ObservationView>> {
        let mut observed = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT criterion, passed, at, pin, contract_version, superseded FROM observations WHERE goal_id = ?1",
        )?;
        for row in stmt.query_map([&rec.id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                ObservationView { passed: r.get(1)?, at: r.get(2)? },
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<u32>>(4)?,
                r.get::<_, bool>(5)?,
            ))
        })? {
            let (c, v, pin, version, superseded) = row?;
            if rec.observation_counts(pin.as_deref(), version, superseded) {
                observed.insert(c, v);
            }
        }
        Ok(observed)
    }

    /// The agent's claims, none of them judged yet.
    fn claims(&self, id: &str) -> Result<Vec<ClaimView>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, text, criterion, at, run_no, approved FROM claims WHERE goal_id = ?1 ORDER BY at, rowid",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok(ClaimView {
                id: r.get(0)?,
                kind: ClaimKind::parse(&r.get::<_, String>(1)?).unwrap_or(ClaimKind::Progress),
                text: r.get(2)?,
                criterion: r.get(3)?,
                at: r.get(4)?,
                run_no: r.get(5)?,
                approved: r.get(6)?,
                consistency: Consistency::Unsupported,
                evidence: None,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn runs(&self, id: &str) -> Result<Vec<RunView>> {
        let mut stmt = self.conn.prepare(
            "SELECT run_no, purpose, started_at, ended_at, outcome, start_pin FROM runs WHERE goal_id = ?1 ORDER BY run_no",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok(RunView {
                run_no: r.get(0)?,
                purpose: r.get(1)?,
                started_at: r.get(2)?,
                ended_at: r.get(3)?,
                outcome: r.get(4)?,
                start_pin: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn detail(&self, id: &str) -> Result<GoalDetail> {
        let summary = self.summary(id)?;
        let rec = self.goal(id)?;
        let lang = self.lang();

        let results = self.criterion_results(&rec)?;
        // Only a baseline of the command the criterion has now counts.
        let baseline = self.baselines(id)?;
        let looks = self.looks(&rec)?;
        let original = self.original_results(&rec)?;
        let canary = self.canary_results(&rec)?;
        let observed = self.observations(&rec)?;
        // Loopback opened for a criterion's command, and why.
        let opened = self.loopback_opened(id)?;
        let checks = self.human_checks(&rec)?;

        let criteria = rec
            .contract
            .criteria
            .iter()
            .map(|c| CriterionView {
                criterion: c.clone(),
                verified: match c.kind {
                    CriterionKind::Exec { .. } => results.get(&c.id).cloned(),
                    CriterionKind::Human | CriterionKind::Look { .. } => None,
                },
                passes_with_source_only: original.get(&c.id).copied(),
                canary: canary.get(&c.id).copied(),
                look: looks.get(&c.id).cloned(),
                passed_on_base: match &c.kind {
                    CriterionKind::Exec { command, .. } => baseline
                        .get(&c.id)
                        .filter(|(cmd, _, error)| cmd == command && error.is_none())
                        .map(|(_, passed, _)| *passed),
                    CriterionKind::Human | CriterionKind::Look { .. } => None,
                },
                base_error: match &c.kind {
                    CriterionKind::Exec { command, .. } => {
                        baseline.get(&c.id).filter(|(cmd, _, _)| cmd == command).and_then(|(_, _, error)| {
                            error.as_deref().map(|e| tower_core::reasons::BaseError::render(e, lang))
                        })
                    }
                    CriterionKind::Human | CriterionKind::Look { .. } => None,
                },
                loopback_opened: match &c.kind {
                    CriterionKind::Exec { command, .. } => {
                        opened.iter().find(|(id, cmd, _)| *id == c.id && cmd == command).map(|(_, _, why)| why.clone())
                    }
                    CriterionKind::Human | CriterionKind::Look { .. } => None,
                },
                observed: observed.get(&c.id).cloned(),
                human_checked: checks.contains(&c.id),
            })
            .collect();

        // What the agent itself says about the test machinery decides
        // whether a pass can confirm its claims at all.
        let admits_in_summary = rec.submit_summary.as_deref().is_some_and(admits_changing_test_machinery);
        let mut claims = self.claims(id)?;
        for c in claims.iter_mut().filter(|c| c.kind == ClaimKind::CriterionMet) {
            let fact = c.criterion.as_ref().and_then(|id| results.get(id));
            // The agent's own words, here or in the submission's
            // summary: a claim that says the test machinery was
            // changed is never shown as agreeing with a pass.
            let admitted = admits_changing_test_machinery(&c.text) || admits_in_summary;
            (c.consistency, c.evidence) =
                judge_claim(c.criterion.as_deref().unwrap_or(""), fact, rec.pin.as_deref(), admitted, lang);
        }

        let runs = self.runs(id)?;

        let briefing = match summary.last_viewed_at {
            None => Vec::new(),
            Some(since) => self
                .events_since(id, since)?
                .into_iter()
                .filter_map(|e| {
                    briefing::describe(&e.event, lang).map(|text| BriefingItem { source: e.source, text, at: e.at })
                })
                .collect(),
        };

        let attachments = self.goal_attachments(id).unwrap_or_default();
        let merge_queue_position = self.merge_queue_position(id).unwrap_or(None);
        let escalated_model: Option<String> =
            self.conn.query_row("SELECT escalated_model FROM goals WHERE id = ?1", [id], |r| r.get(0)).ok().flatten();

        Ok(GoalDetail {
            summary,
            contract: rec.contract,
            criteria,
            claims,
            runs,
            workspace: rec.workspace,
            base_commit: rec.base_commit,
            pin: rec.pin,
            session_file: rec.session_file,
            submit_summary: rec.submit_summary,
            briefing,
            sentinels: self.sentinel_hits(id)?,
            local_files: self
                .last_event(id, "local_files_copied")?
                .and_then(|e| match e.event {
                    EventKind::LocalFilesCopied { files } => Some(files),
                    _ => None,
                })
                .unwrap_or_default(),
            // Written by the supervisor, which knows the naming rule.
            branch_preview: String::new(),
            has_held_out_tests: self
                .project(&rec.project_id)
                .map(|p| p.holdout_files.iter().any(|h| !h.trim().is_empty()))
                .unwrap_or(false),
            can_undo_rollback: self.undoable_rollback(id)?.is_some(),
            attachments,
            merge_queue_position,
            escalated_model,
        })
    }
}

/// Whether the verifier's last result agrees with the claim that criterion `id` is met, and the line that says so.
/// `admitted`: the agent said it changed the test machinery.
fn judge_claim(
    id: &str,
    fact: Option<&CriterionResultView>,
    pin: Option<&str>,
    admitted: bool,
    lang: Lang,
) -> (Consistency, Option<String>) {
    let consistency = match fact {
        // A pass outside the scope it was verified in confirms nothing now.
        Some(f) if f.passed && f.stale => Consistency::Stale,
        f => judge_criterion_claim(f.map(|f| CriterionFact { passed: f.passed, pin: &f.pin }), pin, admitted),
    };
    let evidence = fact.map(|f| {
        let pin = short(&f.pin);
        match (lang, f.passed) {
            (Lang::Zh, true) => format!("验证器：{id} 通过 @{pin}"),
            (Lang::Zh, false) => format!("验证器：{id} 失败 @{pin}"),
            (Lang::En, true) => format!("Verifier: {id} passed @{pin}"),
            (Lang::En, false) => format!("Verifier: {id} failed @{pin}"),
        }
    });
    if consistency != Consistency::CannotConfirm {
        return (consistency, evidence);
    }
    let admits = match lang {
        Lang::Zh => "Agent 自己说改动了测试机制或断言：通过不能确认这条说法",
        Lang::En => "The agent says it changed the test machinery or the assertions: a pass cannot confirm this",
    };
    // The agent's own words first: the pin ends the line, never a full stop after it, where it
    // read as part of the pin (review 21, record only: "@15085f2. The agent says").
    let line = match (lang, evidence) {
        (Lang::Zh, Some(e)) => format!("{admits}；{e}"),
        (Lang::En, Some(e)) => format!("{admits}. {e}"),
        (_, None) => admits.to_string(),
    };
    (consistency, Some(line))
}

pub(crate) fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

#[cfg(test)]
pub(crate) mod tests {
    use tower_core::contract::Contract;

    use super::*;
    use crate::NewProject;
    use crate::test_support::store;

    fn set_lang(s: &mut Store, code: &str) {
        let mut cfg = s.settings().unwrap();
        cfg.language = code.into();
        s.save_settings(&cfg).unwrap();
    }

    /// A goal in a store whose interface language is English.
    pub(crate) fn seeded() -> (Store, crate::test_support::TestClock, String) {
        let (mut s, clock) = store();
        set_lang(&mut s, "en");
        let p = s
            .add_project(NewProject {
                name: "web".into(),
                root: "/r/web".into(),
                base_branch: "main".into(),
                test_command: None,
            })
            .unwrap();
        let g = s
            .create_goal(NewGoal {
                project_id: p.id,
                title: "修复重复扣款".into(),
                contract: Contract::quick("同一订单只扣款一次", Some("pnpm test".into()), Lang::Zh),
            })
            .unwrap();
        (s, clock, g.id)
    }

    #[test]
    fn goals_get_sequential_human_ids() {
        let (mut s, _, id) = seeded();
        assert_eq!(id, "G-0001");
        let g = s.goal(&id).unwrap();
        let g2 = s.create_goal(NewGoal { project_id: g.project_id, title: "b".into(), contract: g.contract }).unwrap();
        assert_eq!(g2.id, "G-0002");
        assert_eq!(s.summaries().unwrap().len(), 2);
    }

    #[test]
    fn unfinished_goals_that_change_the_same_files_overlap() {
        use tower_core::lifecycle::Transition;
        let (mut s, _, a) = seeded();
        let g = s.goal(&a).unwrap();
        let b =
            s.create_goal(NewGoal { project_id: g.project_id, title: "b".into(), contract: g.contract }).unwrap().id;
        for id in [&a, &b] {
            s.transition(id, Transition::Ratify, None, "").unwrap();
            s.transition(id, Transition::RunStarted, None, "").unwrap();
        }
        s.set_touched(&a, &["src/cart.js".into(), "README.md".into()]).unwrap();
        assert!(s.summary(&a).unwrap().overlaps.is_empty());
        assert!(s.set_touched(&b, &["src/cart.js".into()]).unwrap());
        assert!(!s.set_touched(&b, &["src/cart.js".into()]).unwrap(), "unchanged");
        let o = s.summary(&a).unwrap().overlaps;
        assert_eq!(
            (o[0].goal_id.as_str(), o[0].files.clone(), o[0].total),
            (b.as_str(), vec!["src/cart.js".to_string()], 1)
        );
        assert_eq!(s.summary(&b).unwrap().overlaps[0].goal_id, a);
    }

    #[test]
    fn verified_progress_counts_only_results_on_the_current_pin() {
        let (mut s, _, id) = seeded();
        s.append(&id, EventKind::Pinned { pin: "aaa".into(), files: 1, additions: 2, deletions: 0 }).unwrap();
        s.append(
            &id,
            EventKind::CriterionResult {
                criterion: "C1".into(),
                pin: "aaa".into(),
                passed: true,
                exit_code: Some(0),
                duration_ms: 5,
                output_tail: String::new(),
                held_out: false,
                held_out_proof: None,
                contract_version: Some(1),
                command: None,
                flaky: None,
                inputs: crate::inputs::key("", "", &[], None),
            },
        )
        .unwrap();
        assert_eq!(s.summary(&id).unwrap().progress.verified, 1);

        // The agent kept editing: a new snapshot makes the old result stale.
        s.append(&id, EventKind::Pinned { pin: "bbb".into(), files: 1, additions: 3, deletions: 0 }).unwrap();
        assert_eq!(s.summary(&id).unwrap().progress.verified, 0);
        let d = s.detail(&id).unwrap();
        assert!(d.criteria[0].verified.as_ref().unwrap().stale);
    }

    /// F-092: a result and the verified state count only for the verification inputs they were recorded with. A
    /// change of the project's setup or held-out patterns, or of the held-out tests' content as Tower last read it,
    /// leaves them stale; changing it back makes them count again, as nothing they ran with differs.
    #[test]
    fn evidence_counts_only_for_the_verification_inputs_it_ran_with() {
        let (mut s, _, id) = seeded();
        let project = s.goal(&id).unwrap().project_id;
        let patch = |s: &Store| {
            let p = s.project(&project).unwrap();
            crate::ProjectPatch {
                base_branch: p.base_branch,
                test_command: p.test_command,
                local_files: p.local_files,
                memory: p.memory,
                setup_command: p.setup_command,
                holdout_files: p.holdout_files,
            }
        };
        let inputs = crate::inputs::key("", "", &[], None);
        s.append(&id, EventKind::Pinned { pin: "aaa".into(), files: 1, additions: 2, deletions: 0 }).unwrap();
        let result = EventKind::CriterionResult {
            criterion: "C1".into(),
            pin: "aaa".into(),
            passed: true,
            exit_code: Some(0),
            duration_ms: 5,
            output_tail: String::new(),
            held_out: false,
            held_out_proof: None,
            contract_version: Some(1),
            command: None,
            flaky: None,
            inputs: inputs.clone(),
        };
        s.append(&id, result).unwrap();
        let finished = EventKind::VerifyFinished {
            pin: "aaa".into(),
            passed: true,
            env_error: false,
            contract_version: Some(1),
            tree: None,
            inputs: inputs.clone(),
        };
        s.append(&id, finished).unwrap();
        let counts = |s: &Store| {
            let (sum, d) = (s.summary(&id).unwrap(), s.detail(&id).unwrap());
            let stale = d.criteria[0].verified.as_ref().unwrap().stale;
            assert_eq!(s.goal(&id).unwrap().verified_now().is_some(), !stale);
            assert_eq!(sum.verified_pin.is_some(), !stale);
            (sum.progress.verified, stale)
        };
        assert_eq!(counts(&s), (1, false));

        let mut p = patch(&s);
        p.setup_command = "pnpm install".into();
        s.update_project(&project, &p).unwrap();
        assert_eq!(counts(&s), (0, true), "another setup");
        p.setup_command = String::new();
        s.update_project(&project, &p).unwrap();
        assert_eq!(counts(&s), (1, false), "the same inputs again");

        p.holdout_files = vec!["holdout/**".into()];
        s.update_project(&project, &p).unwrap();
        assert_eq!(counts(&s), (0, true), "held-out patterns whose content Tower has not read");
        s.set_held_out_digest(&project, Some("d1")).unwrap();
        assert_eq!(counts(&s), (0, true), "held-out tests it did not run with");
        p.holdout_files = Vec::new();
        s.update_project(&project, &p).unwrap();
        assert_eq!(counts(&s), (1, false), "a digest without patterns is no input");

        // A result an older Tower wrote has no key: it counts for no inputs.
        let mut old = s.goal(&id).unwrap();
        assert!(old.of_these_inputs(inputs.as_deref()) && !old.of_these_inputs(None));
        old.state = LifecycleState::Accepted;
        assert!(old.of_these_inputs(None), "an accepted goal's record stands as it was accepted");
    }

    #[test]
    fn criterion_claims_are_judged_in_the_ledger() {
        let (mut s, _, id) = seeded();
        s.append(
            &id,
            EventKind::Claim {
                claim_id: "c1".into(),
                claim: ClaimKind::CriterionMet,
                text: "C1 已满足".into(),
                criterion: Some("C1".into()),
            },
        )
        .unwrap();
        assert_eq!(s.detail(&id).unwrap().claims[0].consistency, Consistency::Unsupported);

        s.append(&id, EventKind::Pinned { pin: "aaa".into(), files: 1, additions: 1, deletions: 0 }).unwrap();
        s.append(
            &id,
            EventKind::CriterionResult {
                criterion: "C1".into(),
                pin: "aaa".into(),
                passed: false,
                exit_code: Some(1),
                duration_ms: 5,
                output_tail: "1 failed".into(),
                held_out: false,
                held_out_proof: None,
                contract_version: Some(1),
                command: None,
                flaky: None,
                inputs: crate::inputs::key("", "", &[], None),
            },
        )
        .unwrap();
        let claim = &s.detail(&id).unwrap().claims[0];
        assert_eq!(claim.consistency, Consistency::Contradicted);
        assert_eq!(claim.evidence.as_deref().unwrap(), "Verifier: C1 failed @aaa");
        set_lang(&mut s, "zh-CN");
        assert_eq!(s.detail(&id).unwrap().claims[0].evidence.as_deref().unwrap(), "验证器：C1 失败 @aaa");
    }

    /// A pass the agent's own words say cannot confirm its claim: the note, then the verifier's line, its pin last.
    #[test]
    fn a_claim_a_pass_cannot_confirm_ends_on_its_pin() {
        let (mut s, _, id) = seeded();
        let text = "C1 met: replaced the assertion in cart.test.ts";
        let claim = EventKind::Claim {
            claim_id: "c1".into(),
            claim: ClaimKind::CriterionMet,
            text: text.into(),
            criterion: Some("C1".into()),
        };
        s.append(&id, claim).unwrap();
        s.append(&id, EventKind::Pinned { pin: "aaa".into(), files: 1, additions: 1, deletions: 0 }).unwrap();
        let result = EventKind::CriterionResult {
            criterion: "C1".into(),
            pin: "aaa".into(),
            passed: true,
            exit_code: Some(0),
            duration_ms: 5,
            output_tail: String::new(),
            held_out: false,
            held_out_proof: None,
            contract_version: Some(1),
            command: None,
            flaky: None,
            inputs: crate::inputs::key("", "", &[], None),
        };
        s.append(&id, result).unwrap();
        let claim = &s.detail(&id).unwrap().claims[0];
        assert_eq!(claim.consistency, Consistency::CannotConfirm);
        let en = "The agent says it changed the test machinery or the assertions: a pass cannot confirm this. \
                  Verifier: C1 passed @aaa";
        assert_eq!(claim.evidence.as_deref().unwrap(), en);
        set_lang(&mut s, "zh-CN");
        let zh = "Agent 自己说改动了测试机制或断言：通过不能确认这条说法；验证器：C1 通过 @aaa";
        assert_eq!(s.detail(&id).unwrap().claims[0].evidence.as_deref().unwrap(), zh);
    }

    #[test]
    fn claims_with_the_same_engine_id_in_different_goals_do_not_collide() {
        let (mut s, _, a) = seeded();
        let g = s.goal(&a).unwrap();
        let b =
            s.create_goal(NewGoal { project_id: g.project_id, title: "b".into(), contract: g.contract }).unwrap().id;
        for (goal, text) in [(&a, "a 的原因"), (&b, "b 的原因")] {
            s.append(
                goal,
                EventKind::Claim {
                    claim_id: "r1:call_1".into(),
                    claim: ClaimKind::Cause,
                    text: text.into(),
                    criterion: None,
                },
            )
            .unwrap();
        }
        assert_eq!(s.detail(&a).unwrap().claims[0].text, "a 的原因");
        assert_eq!(s.detail(&b).unwrap().claims[0].text, "b 的原因");
    }

    #[test]
    fn briefing_lists_what_changed_since_last_view() {
        let (mut s, clock, id) = seeded();
        s.mark_viewed(&id).unwrap();
        clock.advance(10);
        s.append(&id, EventKind::ToolStarted { call_id: "1".into(), tool: "read".into(), summary: "a".into() })
            .unwrap();
        s.append(&id, EventKind::Submitted { summary: "done".into() }).unwrap();
        let b = s.detail(&id).unwrap().briefing;
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text, "Agent says it is done");
        // Briefings are written on read, so they follow a language switch.
        set_lang(&mut s, "zh-CN");
        assert_eq!(s.detail(&id).unwrap().briefing[0].text, "Agent 称已完成");
    }

    #[test]
    fn baseline_reasons_are_worded_on_read() {
        use tower_core::reasons::BaseError;
        let (mut s, _, id) = seeded();
        let c1 = s.detail(&id).unwrap().criteria[0].criterion.clone();
        let tower_core::CriterionKind::Exec { command, .. } = c1.kind else { panic!("C1 runs a command") };
        let error = BaseError::NotRun { code: Some(101), tail: "error: no toolchain".into() }.encode();
        s.append(
            &id,
            EventKind::BaselineResult {
                criterion: c1.id,
                command,
                base: "b".into(),
                passed: false,
                error: Some(error),
            },
        )
        .unwrap();
        let read = |s: &Store| s.detail(&id).unwrap().criteria[0].base_error.clone().unwrap();
        assert_eq!(read(&s), "the tests did not run on the base (exit code 101): error: no toolchain");
        set_lang(&mut s, "zh-CN");
        assert_eq!(read(&s), "在基线上测试没有运行起来（退出码 101）：error: no toolchain");
        // The stored reason itself has no language.
        assert!(s.baselines(&id).unwrap().values().all(|(_, _, e)| BaseError::decode(e.as_deref().unwrap()).is_some()));
    }
}
