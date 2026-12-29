//! The append path: event + projections in one transaction.

use rusqlite::{Connection, params};
use tower_core::lifecycle::{self, Transition};
use tower_core::view::{DiffStat, LiveLine, PrStatus, PrView, TraceEntry};
use tower_core::{EventKind, LifecycleState, Millis, Mode, PauseReason, Source};

use crate::goals::{enum_str, parse_state};
use crate::{Result, Store, StoreError};

/// What a human accepted ([`Store::accepted_work`]): the snapshot and the contract version the verification their
/// acceptance rested on passed (`None` for a log that does not say, e.g. one an older Tower wrote).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedWork {
    pub pin: Option<String>,
    pub contract_version: Option<u32>,
}

pub(crate) fn insert_event(tx: &Connection, goal_id: &str, at: Millis, e: &EventKind) -> Result<i64> {
    tx.execute(
        "INSERT INTO events (goal_id, at, kind, source, payload) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![goal_id, at, e.name(), e.source().as_str(), serde_json::to_string(e)?],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Updates the projections an event affects. Kept next to the insert so the
/// two can never disagree.
fn project(tx: &Connection, goal_id: &str, at: Millis, e: &EventKind) -> Result<()> {
    match e {
        EventKind::ContractRatified { contract } => {
            // What was verified was another version: the snapshot is not verified for this one (ADR-242).
            tx.execute(
                "UPDATE goals SET contract = ?2,
                    verified_pin = CASE WHEN verified_version IS ?3 THEN verified_pin END,
                    verified_inputs = CASE WHEN verified_version IS ?3 THEN verified_inputs END,
                    verified_version = CASE WHEN verified_version IS ?3 THEN verified_version END
                 WHERE id = ?1",
                params![goal_id, serde_json::to_string(contract)?, contract.version],
            )?;
            tx.execute(
                "UPDATE observations SET superseded = 1 WHERE goal_id = ?1 AND contract_version IS NOT ?2",
                params![goal_id, contract.version],
            )?;
            tx.execute("DELETE FROM goal_dependencies WHERE goal_id = ?1", [goal_id])?;
            for dep in contract.depends_on.iter().map(|s| s.trim()).filter(|s| !s.is_empty() && *s != goal_id) {
                tx.execute(
                    "INSERT OR IGNORE INTO goal_dependencies (goal_id, depends_on_goal_id) VALUES (?1, ?2)",
                    params![goal_id, dep],
                )?;
            }
            for att in &contract.attachments {
                tx.execute(
                    "INSERT OR IGNORE INTO goal_attachments (id, goal_id, name, mime, path, size_bytes, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![att.id, goal_id, att.name, att.mime, att.path, att.size_bytes as i64, att.created_at],
                )?;
            }
        }
        EventKind::StateChanged { from, to, reason, .. } => {
            let current: String = tx.query_row("SELECT state FROM goals WHERE id = ?1", [goal_id], |r| r.get(0))?;
            let current = parse_state(&current)?;
            if current != *from {
                return Err(StoreError::Conflict(format!(
                    "goal {goal_id} is {} but the transition expected {}",
                    current.as_str(),
                    from.as_str()
                )));
            }
            let reason = (*to == LifecycleState::Paused).then_some(*reason).flatten().map(|r| enum_str(&r));
            tx.execute(
                "UPDATE goals SET state = ?2, pause_reason = ?3,
                    run_started_at = CASE WHEN ?2 = 'running' THEN run_started_at ELSE NULL END
                 WHERE id = ?1",
                params![goal_id, to.as_str(), reason],
            )?;
        }
        EventKind::WorkspacePrepared { workspace, base_commit } => {
            tx.execute(
                "UPDATE goals SET workspace = ?2, base_commit = ?3 WHERE id = ?1",
                params![goal_id, workspace, base_commit],
            )?;
        }
        EventKind::WorkspaceRemoved => {
            tx.execute("UPDATE goals SET workspace = NULL WHERE id = ?1", [goal_id])?;
        }
        EventKind::SessionAttached { session_file, .. } => {
            tx.execute("UPDATE goals SET session_file = ?2 WHERE id = ?1", params![goal_id, session_file])?;
        }
        EventKind::RunStarted { run_no, purpose, start_pin } => {
            tx.execute(
                "INSERT INTO runs (goal_id, run_no, purpose, started_at, start_pin) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (goal_id, run_no) DO UPDATE SET ended_at = NULL, outcome = NULL, end_pin = NULL",
                params![goal_id, run_no, purpose, at, start_pin],
            )?;
            tx.execute(
                "UPDATE goals SET run_no = ?2, run_started_at = ?3,
                    rework_cycles = rework_cycles + CASE WHEN ?4 = 'rework' THEN 1 ELSE 0 END
                 WHERE id = ?1",
                params![goal_id, run_no, at, purpose],
            )?;
            // The agent is changing what was verified; the pin moves only at the next snapshot (F-014).
            tx.execute("UPDATE criterion_results SET superseded = 1 WHERE goal_id = ?1", [goal_id])?;
            tx.execute("UPDATE observations SET superseded = 1 WHERE goal_id = ?1", [goal_id])?;
        }
        EventKind::RunEnded { run_no, outcome, end_pin, ran_ms, .. } => {
            tx.execute(
                "UPDATE runs SET ended_at = ?3, outcome = ?4, end_pin = ?5 WHERE goal_id = ?1 AND run_no = ?2",
                params![goal_id, run_no, at, outcome, end_pin],
            )?;
            if end_pin.is_none() {
                // A run that ended without a snapshot cannot prove what workspace its observations saw.
                tx.execute(
                    "UPDATE observations SET superseded = 1 WHERE goal_id = ?1 AND run_no = ?2 AND superseded = 0",
                    params![goal_id, run_no],
                )?;
            }
            // The goal's wall clock: every run, a continued one included, adds what it ran (F-039).
            if let Some(ms) = ran_ms {
                let ms = i64::try_from(*ms).unwrap_or(i64::MAX);
                tx.execute("UPDATE goals SET wall_ms = wall_ms + ?2 WHERE id = ?1", params![goal_id, ms])?;
            }
        }
        EventKind::ModeChanged { mode } => {
            tx.execute("UPDATE goals SET mode = ?2 WHERE id = ?1", params![goal_id, enum_str(mode)])?;
            if matches!(mode, Mode::Idle | Mode::Settled) {
                tx.execute("UPDATE goals SET live_line = NULL WHERE id = ?1", [goal_id])?;
            }
        }
        // The live line names work: a note (log), the hand-in (submit) and a question to you (ask_user, whose own
        // card says it) are not, and never take the line from the call at work (review 18).
        EventKind::ToolStarted { tool, summary, .. } if !matches!(tool.as_str(), "log" | "submit" | "ask_user") => {
            let line = LiveLine {
                mode: Mode::for_tool(tool),
                action: tool.clone(),
                target: summary.clone(),
                at,
                running: true,
            };
            // A goal at rest (idle, settled) has no live line: a call its stopped run's engine started, handled after
            // the stop, does not put one back as running (iteration 21).
            tx.execute(
                "UPDATE goals SET live_line = ?2 WHERE id = ?1 AND mode NOT IN (?3, ?4)",
                params![goal_id, serde_json::to_string(&line)?, enum_str(&Mode::Idle), enum_str(&Mode::Settled)],
            )?;
        }
        EventKind::Claim { claim_id, claim, text, criterion } => {
            let run_no: u32 = tx.query_row("SELECT run_no FROM goals WHERE id = ?1", [goal_id], |r| r.get(0))?;
            tx.execute(
                "INSERT OR REPLACE INTO claims (id, goal_id, kind, text, criterion, at, run_no)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![claim_id, goal_id, enum_str(claim), text, criterion, at, run_no],
            )?;
        }
        EventKind::Submitted { summary } => {
            tx.execute("UPDATE goals SET submit_summary = ?2 WHERE id = ?1", params![goal_id, summary])?;
        }
        // A new verification judges afresh: the results before it count only with the findings of the
        // verification that produced them, which `sentinel_hits` now leaves out (F-012). A run's start does the
        // same (below).
        EventKind::VerifyStarted { .. } => {
            tx.execute("UPDATE criterion_results SET superseded = 1 WHERE goal_id = ?1", [goal_id])?;
        }
        EventKind::Pinned { pin, files, additions, deletions } => {
            let stat = DiffStat { files: *files, additions: *additions, deletions: *deletions };
            tx.execute(
                "UPDATE goals SET pin = ?2, diffstat = ?3 WHERE id = ?1",
                params![goal_id, pin, serde_json::to_string(&stat)?],
            )?;
            // Observations bound to another snapshot, from another run (including legacy rows without a run_no),
            // or from an ended run whose recorded end snapshot does not match this pin are superseded; unpinned
            // observations from the active run or matching its recorded end_pin bind to this snapshot.
            tx.execute(
                "UPDATE observations SET superseded = 1
                 WHERE goal_id = ?1 AND superseded = 0
                   AND ((pin IS NOT NULL AND pin != ?2)
                     OR run_no IS NOT (SELECT run_no FROM goals WHERE id = ?1)
                     OR (pin IS NULL AND NOT EXISTS (
                         SELECT 1 FROM runs r
                         WHERE r.goal_id = observations.goal_id
                           AND r.run_no = observations.run_no
                           AND (r.ended_at IS NULL OR r.end_pin = ?2)
                     )))",
                params![goal_id, pin],
            )?;
            tx.execute(
                "UPDATE observations SET pin = ?2
                 WHERE goal_id = ?1 AND superseded = 0 AND pin IS NULL
                   AND run_no = (SELECT run_no FROM goals WHERE id = ?1)
                   AND EXISTS (
                       SELECT 1 FROM runs r
                       WHERE r.goal_id = observations.goal_id
                         AND r.run_no = observations.run_no
                         AND (r.ended_at IS NULL OR r.end_pin = ?2)
                   )",
                params![goal_id, pin],
            )?;
        }
        EventKind::CriterionResult {
            criterion,
            pin,
            passed,
            exit_code,
            duration_ms,
            output_tail,
            held_out,
            held_out_proof,
            contract_version,
            command,
            flaky,
            inputs,
        } => {
            let proof = held_out_proof.as_ref().map(serde_json::to_string).transpose()?;
            // A later result of the same verification (the held-out run of the same criterion) keeps the flag of
            // the rerun before it: a new verification or run supersedes the row first (F-013).
            tx.execute(
                "INSERT OR REPLACE INTO criterion_results
                    (goal_id, criterion, pin, passed, exit_code, duration_ms, output_tail, at, held_out, held_out_proof,
                     contract_version, command, flaky, inputs)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                    ?13 OR COALESCE((SELECT flaky FROM criterion_results WHERE goal_id = ?1 AND criterion = ?2
                        AND pin = ?3 AND superseded = 0 AND contract_version IS ?11), 0), ?14)",
                params![
                    goal_id,
                    criterion,
                    pin,
                    passed,
                    exit_code,
                    duration_ms,
                    output_tail,
                    at,
                    held_out,
                    proof,
                    contract_version,
                    command,
                    *flaky == Some(true),
                    inputs
                ],
            )?;
        }
        EventKind::BranchPushed { pr_url: Some(url), .. } => {
            let pr = PrView {
                url: url.clone(),
                status: PrStatus { state: "open".into(), passed: 0, failed: 0, pending: 0, failing: Vec::new() },
            };
            tx.execute("UPDATE goals SET pr = ?2 WHERE id = ?1", params![goal_id, serde_json::to_string(&pr)?])?;
        }
        EventKind::PrChecked { url, status } => {
            let pr = PrView { url: url.clone(), status: status.clone() };
            tx.execute("UPDATE goals SET pr = ?2 WHERE id = ?1", params![goal_id, serde_json::to_string(&pr)?])?;
        }
        EventKind::LookCaptured { criterion, side, pin, file, error } => {
            tx.execute(
                "INSERT OR REPLACE INTO looks (goal_id, criterion, side, pin, file, error) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![goal_id, criterion, side, pin, file, error],
            )?;
        }
        EventKind::CanaryChecked { criterion, pin, state } => {
            tx.execute(
                "INSERT OR REPLACE INTO canary_results (goal_id, criterion, pin, state) VALUES (?1, ?2, ?3, ?4)",
                params![goal_id, criterion, pin, serde_json::to_value(state)?.as_str().unwrap_or_default()],
            )?;
        }
        EventKind::LoopbackOpened { criterion, command, why } => {
            tx.execute(
                "INSERT OR REPLACE INTO loopback_opened (goal_id, criterion, command, why) VALUES (?1, ?2, ?3, ?4)",
                params![goal_id, criterion, command, why],
            )?;
        }
        EventKind::OriginalTestsResult { criterion, pin, passed } => {
            tx.execute(
                "INSERT OR REPLACE INTO original_results (goal_id, criterion, pin, passed) VALUES (?1, ?2, ?3, ?4)",
                params![goal_id, criterion, pin, passed],
            )?;
        }
        EventKind::BaselineResult { criterion, command, base, passed, error } => {
            tx.execute(
                "INSERT OR REPLACE INTO baseline_results (goal_id, criterion, command, base, passed, at, error)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![goal_id, criterion, command, base, passed, at, error],
            )?;
        }
        EventKind::VerifyFinished { pin, passed, contract_version, inputs, .. } => {
            // Verified only for the version it judged, and only if that is still the contract's: an amendment while
            // it ran (or an older event, with no version) leaves the snapshot unverified (ADR-242). The inputs it
            // ran with go with it (F-092).
            let verified = passed.then_some(pin.as_str());
            tx.execute(
                "UPDATE goals SET
                    verified_pin = CASE WHEN json_extract(contract, '$.version') IS ?3 THEN ?2 END,
                    verified_version = CASE WHEN json_extract(contract, '$.version') IS ?3 AND ?2 IS NOT NULL
                        THEN ?3 END,
                    verified_inputs = CASE WHEN json_extract(contract, '$.version') IS ?3 AND ?2 IS NOT NULL
                        THEN ?4 END
                 WHERE id = ?1",
                params![goal_id, verified, contract_version, inputs],
            )?;
        }
        EventKind::Observed { criterion, passed, run_no, contract_version } => {
            tx.execute(
                "INSERT OR REPLACE INTO observations
                    (goal_id, criterion, passed, at, pin, contract_version, run_no, superseded)
                 SELECT ?1, ?2, ?3, ?4,
                    CASE WHEN EXISTS(
                        SELECT 1 FROM runs r
                        WHERE r.goal_id = g.id AND r.run_no = COALESCE(?5, g.run_no) AND r.ended_at IS NULL
                    ) THEN NULL ELSE (
                        SELECT r.end_pin FROM runs r WHERE r.goal_id = g.id AND r.run_no = COALESCE(?5, g.run_no)
                    ) END,
                    COALESCE(?6, json_extract(g.contract, '$.version')),
                    COALESCE(?5, g.run_no),
                    CASE WHEN EXISTS(
                        SELECT 1 FROM runs r
                        WHERE r.goal_id = g.id AND r.run_no = COALESCE(?5, g.run_no)
                          AND r.ended_at IS NOT NULL AND r.end_pin IS NULL
                    ) OR EXISTS(
                        SELECT 1 FROM runs r
                        JOIN events ev ON ev.goal_id = r.goal_id AND ev.kind = 'pinned'
                        WHERE r.goal_id = g.id
                          AND r.run_no = COALESCE(?5, g.run_no)
                          AND r.ended_at IS NOT NULL
                          AND ev.seq > (
                              SELECT MAX(re.seq) FROM events re
                              WHERE re.goal_id = g.id AND re.kind = 'run_ended'
                                AND json_extract(re.payload, '$.run_no') = r.run_no
                          )
                          AND json_extract(ev.payload, '$.pin') IS NOT r.end_pin
                    ) THEN 1 ELSE 0 END
                 FROM goals g
                 WHERE g.id = ?1
                   AND (?5 IS NULL OR ?5 = g.run_no)
                   AND (?6 IS NULL OR ?6 = json_extract(g.contract, '$.version'))
                   AND NOT EXISTS(
                       SELECT 1 FROM events ev
                       WHERE ev.goal_id = g.id
                         AND ev.kind IN ('human_edited', 'rolled_back')
                         AND ev.seq > COALESCE(
                             (SELECT MAX(rs.seq) FROM events rs
                              WHERE rs.goal_id = g.id AND rs.kind = 'run_started'
                                AND json_extract(rs.payload, '$.run_no') = COALESCE(?5, g.run_no)),
                             0
                         )
                   )",
                params![goal_id, criterion, passed, at, run_no, contract_version],
            )?;
        }
        EventKind::HumanEdited { .. } | EventKind::RolledBack { .. } => {
            tx.execute("UPDATE observations SET superseded = 1 WHERE goal_id = ?1", [goal_id])?;
        }
        EventKind::HumanCheck { criterion, checked, pin, contract_version } => {
            tx.execute(
                "INSERT OR REPLACE INTO human_checks (goal_id, criterion, checked, at, pin, contract_version)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![goal_id, criterion, checked, at, pin, contract_version],
            )?;
        }
        EventKind::ClaimReviewed { claim_id, approved } => {
            tx.execute(
                "UPDATE claims SET approved = ?3 WHERE id = ?2 AND goal_id = ?1",
                params![goal_id, claim_id, approved],
            )?;
        }
        EventKind::CostUpdated { total_usd, unmeasured } => {
            // Once part of the spend was not measured, the total stays a lower bound.
            tx.execute(
                "UPDATE goals SET cost_usd = ?2, cost_unmeasured = MAX(cost_unmeasured, ?3) WHERE id = ?1",
                params![goal_id, total_usd, unmeasured.unwrap_or(false)],
            )?;
        }
        EventKind::BranchWritten { branch, .. } => {
            tx.execute("UPDATE goals SET branch = ?2 WHERE id = ?1", params![goal_id, branch])?;
        }
        EventKind::CriterionFlaky { criterion, pin, .. } => {
            tx.execute(
                "UPDATE criterion_results SET flaky = 1 WHERE goal_id = ?1 AND criterion = ?2 AND pin = ?3",
                params![goal_id, criterion, pin],
            )?;
        }
        EventKind::LookEvidence { criterion, side, pin, console_errors, mobile_file } => {
            let errs = serde_json::to_string(console_errors)?;
            tx.execute(
                "INSERT INTO looks (goal_id, criterion, side, pin, console_errors, mobile_file)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(goal_id, criterion, side) DO UPDATE SET
                    pin = excluded.pin,
                    console_errors = excluded.console_errors,
                    mobile_file = COALESCE(excluded.mobile_file, looks.mobile_file)",
                params![goal_id, criterion, side, pin, errs, mobile_file],
            )?;
        }
        EventKind::ModelEscalated { to_model, .. } => {
            tx.execute("UPDATE goals SET escalated_model = ?2 WHERE id = ?1", params![goal_id, to_model])?;
        }
        EventKind::PortBlockAllocated { base, .. } => {
            tx.execute("UPDATE goals SET port_base = ?2 WHERE id = ?1", params![goal_id, i64::from(*base)])?;
        }
        EventKind::AttachmentAdded { attachment } => {
            tx.execute(
                "INSERT OR REPLACE INTO goal_attachments (id, goal_id, name, mime, path, size_bytes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    attachment.id,
                    goal_id,
                    attachment.name,
                    attachment.mime,
                    attachment.path,
                    attachment.size_bytes as i64,
                    attachment.created_at
                ],
            )?;
        }
        _ => {}
    }
    tx.execute("UPDATE goals SET updated_at = ?2 WHERE id = ?1", params![goal_id, at])?;
    Ok(())
}

fn row_to_trace(r: &rusqlite::Row<'_>) -> rusqlite::Result<TraceEntry> {
    let source: String = r.get("source")?;
    let payload: String = r.get("payload")?;
    Ok(TraceEntry {
        seq: r.get("seq")?,
        goal_id: r.get("goal_id")?,
        at: r.get("at")?,
        source: Source::parse(&source).unwrap_or(Source::System),
        event: serde_json::from_str(&payload).map_err(|e| crate::goals::bad_value("payload", &e.to_string()))?,
        words: None,
    })
}

impl Store {
    /// Sets what a goal's live line says without an event: the supervisor's own reading of which call is at work,
    /// when the one it named has ended and another still runs (the trace already holds both calls).
    pub fn set_live_line(&mut self, goal_id: &str, line: &LiveLine) -> Result<()> {
        self.conn
            .execute("UPDATE goals SET live_line = ?2 WHERE id = ?1", params![goal_id, serde_json::to_string(line)?])?;
        Ok(())
    }

    /// Marks a goal's live line as naming no call in flight any more, its words kept (the last call's): the
    /// supervisor's reading when the last call at work has ended, or the agent's turn is over (review 18).
    pub fn stop_live_line(&mut self, goal_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE goals SET live_line = json_set(live_line, '$.running', json('false'))
             WHERE id = ?1 AND live_line IS NOT NULL",
            [goal_id],
        )?;
        Ok(())
    }

    /// Appends an event and updates projections atomically.
    pub fn append(&mut self, goal_id: &str, event: EventKind) -> Result<TraceEntry> {
        let at = self.now();
        // A savepoint, so an append can be part of a larger transaction
        // (`Store::atomically`); on its own it is one.
        let tx = self.conn.savepoint()?;
        let seq = insert_event(&tx, goal_id, at, &event)?;
        project(&tx, goal_id, at, &event)?;
        tx.commit()?;
        let words = tower_core::i18n::event_words(&event, || self.lang());
        Ok(TraceEntry { seq, goal_id: goal_id.into(), at, source: event.source(), event, words })
    }

    /// Applies a lifecycle transition through the single transition function
    /// and records it. `reason` is required when the result is `paused`.
    pub fn transition(
        &mut self,
        goal_id: &str,
        t: Transition,
        reason: Option<PauseReason>,
        note: impl Into<String>,
    ) -> Result<TraceEntry> {
        let from = self.goal(goal_id)?.state;
        let to = lifecycle::apply(from, t).map_err(|e| StoreError::Conflict(e.to_string()))?;
        let reason = match t {
            Transition::Pause { reason } => Some(reason),
            _ => reason,
        };
        if to == LifecycleState::Paused && reason.is_none() {
            return Err(StoreError::Conflict(format!("transition {t:?} to paused needs a reason")));
        }
        self.append(goal_id, EventKind::StateChanged { from, to, reason, note: note.into() })
    }

    /// Trace page, newest first, before `before_seq` (exclusive).
    pub fn trace(&self, goal_id: &str, before_seq: Option<i64>, limit: u32) -> Result<Vec<TraceEntry>> {
        let mut stmt =
            self.conn.prepare("SELECT * FROM events WHERE goal_id = ?1 AND seq < ?2 ORDER BY seq DESC LIMIT ?3")?;
        let rows = stmt.query_map(params![goal_id, before_seq.unwrap_or(i64::MAX), limit], row_to_trace)?;
        self.worded(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn events_since(&self, goal_id: &str, since: Millis) -> Result<Vec<TraceEntry>> {
        let mut stmt = self.conn.prepare("SELECT * FROM events WHERE goal_id = ?1 AND at > ?2 ORDER BY seq")?;
        let rows = stmt.query_map(params![goal_id, since], row_to_trace)?;
        self.worded(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Fills the words of the entries the desk has no row of its own for, in the language of the moment (read once).
    /// A closing of Tower's that an older Tower wrote in another form ("Withdrawn: The run stopped") reads in today's
    /// sentence, naming the item, in the language it was written in, as every closing keeps its own (its reason can
    /// hold what only that language says: a check's names, a branch). The log keeps what was written (review 24,
    /// record 3).
    fn worded(&self, mut entries: Vec<TraceEntry>) -> Result<Vec<TraceEntry>> {
        let mut lang = None;
        for e in &mut entries {
            if let EventKind::InboxResolved { item_id, response, auto: true } = &mut e.event
                && let Some((said_in, why)) = tower_core::i18n::older_closing(response)
                && let Ok(what) = self.item_name(item_id, said_in)
            {
                *response = tower_core::i18n::tower_closed(said_in, &what, &why);
            }
            e.words = tower_core::i18n::event_words(&e.event, || *lang.get_or_insert_with(|| self.lang()));
        }
        Ok(entries)
    }

    /// Sentinel findings since the latest verification started. Titles of
    /// known sentinels follow the current language.
    pub fn sentinel_hits(&self, goal_id: &str) -> Result<Vec<tower_core::sentinel::SentinelHit>> {
        let since: i64 = self
            .conn
            .prepare_cached("SELECT COALESCE(MAX(seq), 0) FROM events INDEXED BY events_goal_kind WHERE goal_id = ?1 AND kind = 'verify_started'")?
            .query_row([goal_id], |r| r.get(0))?;
        let mut stmt = self
            .conn
            .prepare_cached("SELECT * FROM events INDEXED BY events_goal_kind WHERE goal_id = ?1 AND kind = 'sentinel_hit' AND seq > ?2 ORDER BY seq")?;
        let rows = stmt.query_map(params![goal_id, since], row_to_trace)?;
        self.hits_of(rows)
    }

    /// What the runs raised themselves (a tool the trust gate refused), since the goal last went to review: each
    /// finding written while a run, not a verification, was the latest to start. A verification's own findings come
    /// after its start, so a copy it wrote is not read again. Every verification of what those runs made carries
    /// them: after an automatic rework, a resume, a second run of any kind or a second verification of the same
    /// snapshot (ENG-09, F-012). The goal goes to review only from a verification with no high finding, or when you
    /// override the one that held it: by then you have seen every finding before.
    pub fn run_time_hits(&self, goal_id: &str) -> Result<Vec<tower_core::sentinel::SentinelHit>> {
        let reviewed: i64 = self
            .conn
            .prepare_cached("SELECT COALESCE(MAX(seq), 0) FROM events INDEXED BY events_goal_kind WHERE goal_id = ?1 AND kind = 'state_changed' AND json_extract(payload, '$.to') = 'in_review'")?
            .query_row([goal_id], |r| r.get(0))?;
        let mut stmt = self.conn.prepare_cached(
            "SELECT * FROM events e INDEXED BY events_goal_kind
             WHERE e.goal_id = ?1 AND e.kind = 'sentinel_hit' AND e.seq > ?2
               AND COALESCE((SELECT MAX(r.seq) FROM events r INDEXED BY events_goal_kind
                    WHERE r.goal_id = ?1 AND r.kind = 'run_started' AND r.seq < e.seq), 0)
                 > COALESCE((SELECT MAX(v.seq) FROM events v INDEXED BY events_goal_kind
                    WHERE v.goal_id = ?1 AND v.kind = 'verify_started' AND v.seq < e.seq), 0)
             ORDER BY e.seq",
        )?;
        let rows = stmt.query_map(params![goal_id, reviewed], row_to_trace)?;
        self.hits_of(rows)
    }

    /// The findings among `rows`, titles of known sentinels in the current language.
    fn hits_of(
        &self,
        rows: impl Iterator<Item = rusqlite::Result<TraceEntry>>,
    ) -> Result<Vec<tower_core::sentinel::SentinelHit>> {
        // Read only when there is a title to word: most goals have no hits,
        // and every goal summary asks.
        let mut lang = None;
        let mut out = Vec::new();
        for r in rows {
            if let EventKind::SentinelHit { sentinel, severity, title, detail } = r?.event {
                let lang = *lang.get_or_insert_with(|| self.lang());
                let title = tower_core::i18n::sentinel_title(&sentinel, lang).map(String::from).unwrap_or(title);
                out.push(tower_core::sentinel::SentinelHit { sentinel, severity, title, detail });
            }
        }
        Ok(out)
    }

    /// The targets of every tool call the sandbox refused, oldest first.
    pub fn denied_tools(&self, goal_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM events INDEXED BY events_goal_kind WHERE goal_id = ?1 AND kind = 'tool_ended' ORDER BY seq",
        )?;
        let rows = stmt.query_map(params![goal_id], row_to_trace)?;
        let mut out = Vec::new();
        for r in rows {
            if let EventKind::ToolEnded { denied: true, tool, target, .. } = r?.event {
                out.push(target.unwrap_or(tool));
            }
        }
        Ok(out)
    }

    /// The last goal brief an engine of the goal took (`RunEnded::brief`, ADR-243): the seq of the run end that
    /// records it and the contract version it briefed. A brief that was sent but not taken is not one.
    pub fn last_brief(&self, goal_id: &str) -> Result<Option<(i64, u32)>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .conn
            .query_row(
                "SELECT seq, json_extract(payload, '$.brief') FROM events INDEXED BY events_goal_kind
                 WHERE goal_id = ?1 AND kind = 'run_ended' AND json_extract(payload, '$.brief') IS NOT NULL
                 ORDER BY seq DESC LIMIT 1",
                [goal_id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)?)),
            )
            .optional()?)
    }

    /// What you accepted and have not handed back to the agent since (F-031, ADR-245): the snapshot and contract
    /// version that the verification your latest acceptance rested on passed. `None` when the goal was never
    /// accepted, or the agent has had it again since (a run started, or it went back to running: sent back, one more
    /// rework, continued). Read from the log, so a pause or a restart in between changes nothing: every verification
    /// of the goal meanwhile (the merge queue's "verify again", "verify again" or "install with the network" on a
    /// card, one a quit cut off) judges accepted work.
    pub fn accepted_work(&self, goal_id: &str) -> Result<Option<AcceptedWork>> {
        use rusqlite::OptionalExtension;
        let accepted_at: Option<i64> = self
            .conn
            .prepare_cached(
                "SELECT MAX(seq) FROM events INDEXED BY events_goal_kind WHERE goal_id = ?1 AND kind = 'state_changed'
                 AND json_extract(payload, '$.from') = 'in_review' AND json_extract(payload, '$.to') = 'accepted'",
            )?
            .query_row([goal_id], |r| r.get(0))?;
        let Some(accepted_at) = accepted_at else { return Ok(None) };
        let handed_back: bool = self
            .conn
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM events INDEXED BY events_goal_kind
                                WHERE goal_id = ?1 AND kind = 'run_started' AND seq > ?2)
                     OR EXISTS(SELECT 1 FROM events INDEXED BY events_goal_kind
                                WHERE goal_id = ?1 AND kind = 'state_changed' AND seq > ?2
                                  AND json_extract(payload, '$.to') = 'running')",
            )?
            .query_row(params![goal_id, accepted_at], |r| r.get(0))?;
        if handed_back {
            return Ok(None);
        }
        let rested_on = self
            .conn
            .query_row(
                "SELECT * FROM events INDEXED BY events_goal_kind
                 WHERE goal_id = ?1 AND kind = 'verify_finished' AND seq < ?2 ORDER BY seq DESC LIMIT 1",
                params![goal_id, accepted_at],
                row_to_trace,
            )
            .optional()?;
        Ok(Some(match rested_on.map(|e| e.event) {
            Some(EventKind::VerifyFinished { pin, passed: true, contract_version, .. }) => {
                AcceptedWork { pin: Some(pin), contract_version }
            }
            _ => AcceptedWork { pin: None, contract_version: None },
        }))
    }

    /// Every event of a goal of these kinds, oldest first, however long its
    /// trace is.
    pub fn events_of(&self, goal_id: &str, kinds: &[&str]) -> Result<Vec<EventKind>> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM events INDEXED BY events_goal_kind
             WHERE goal_id = ?1 AND kind IN (SELECT value FROM json_each(?2)) ORDER BY seq",
        )?;
        let rows = stmt.query_map(params![goal_id, serde_json::to_string(kinds)?], row_to_trace)?;
        rows.map(|r| Ok(r?.event)).collect()
    }

    /// The most recent event of a kind, used e.g. to find the last failure.
    pub fn last_event(&self, goal_id: &str, kind: &str) -> Result<Option<TraceEntry>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .conn
            .query_row(
                "SELECT * FROM events INDEXED BY events_goal_kind WHERE goal_id = ?1 AND kind = ?2 ORDER BY seq DESC LIMIT 1",
                params![goal_id, kind],
                row_to_trace,
            )
            .optional()?)
    }

    /// The snapshot from just before a goal's latest rollback, while that can be undone: nothing ran since, and you
    /// did not undo it already.
    pub fn undoable_rollback(&self, goal_id: &str) -> Result<Option<String>> {
        let Some(TraceEntry { seq, event: EventKind::RolledBack { saved, .. }, .. }) =
            self.last_event(goal_id, "rolled_back")?
        else {
            return Ok(None);
        };
        let over: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM events WHERE goal_id = ?1 AND seq > ?2
             AND (kind = 'run_started' OR kind = 'note' AND json_extract(payload, '$.undid_rollback')))",
            params![goal_id, seq],
            |r| r.get(0),
        )?;
        Ok((!over).then_some(saved))
    }
}

#[cfg(test)]
mod tests {
    use tower_core::contract::Contract;

    use super::*;
    use crate::test_support::store;
    use crate::{NewGoal, NewProject};

    fn goal(s: &mut Store) -> String {
        let p = s
            .add_project(NewProject {
                name: "a".into(),
                root: "/a".into(),
                base_branch: "main".into(),
                test_command: None,
            })
            .unwrap();
        s.create_goal(NewGoal {
            project_id: p.id,
            title: "t".into(),
            contract: Contract::quick("x", None, tower_core::Lang::En),
        })
        .unwrap()
        .id
    }

    /// Review of F-012 (ENG-09): what a run raised itself is read at every verification after it, whatever starts in
    /// between (a resume, an automatic rework after a failed verification, a second verification), and the copy a
    /// verification wrote is not read again. Once the goal has gone to review, it is not read again.
    #[test]
    fn a_runs_own_findings_follow_its_work_until_the_goal_goes_to_review() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        let hit = |detail: &str| EventKind::SentinelHit {
            sentinel: "acp_unauthorized_tool".into(),
            severity: 3,
            title: "t".into(),
            detail: detail.into(),
        };
        let run = |n: u32, purpose: &str| EventKind::RunStarted { run_no: n, purpose: purpose.into(), start_pin: None };
        let verify = || EventKind::VerifyStarted { pin: "p".into(), contract_version: Some(1) };
        let read = |s: &Store| s.run_time_hits(&id).unwrap().into_iter().map(|h| h.detail).collect::<Vec<_>>();

        s.append(&id, run(1, "first")).unwrap();
        s.append(&id, hit("run 1")).unwrap();
        s.append(&id, run(2, "resume")).unwrap();
        assert_eq!(read(&s), ["run 1"], "a resume is not a verification");
        s.append(&id, verify()).unwrap();
        s.append(&id, hit("run 1")).unwrap(); // the verification's copy
        s.append(
            &id,
            EventKind::VerifyFinished {
                pin: "p".into(),
                passed: false,
                env_error: false,
                contract_version: Some(1),
                tree: None,
                inputs: None,
            },
        )
        .unwrap();
        s.append(&id, run(3, "rework")).unwrap();
        s.append(&id, hit("run 3")).unwrap();
        s.append(&id, verify()).unwrap();
        assert_eq!(read(&s), ["run 1", "run 3"], "after a failed verification and a rework");
        s.append(&id, verify()).unwrap();
        assert_eq!(read(&s), ["run 1", "run 3"], "verified again");

        // You overrode the hold: the goal went to review with them seen.
        s.conn.execute("UPDATE goals SET state = 'verifying' WHERE id = ?1", [&id]).unwrap();
        let to_review = EventKind::StateChanged {
            from: LifecycleState::Verifying,
            to: LifecycleState::InReview,
            reason: None,
            note: String::new(),
        };
        s.append(&id, to_review).unwrap();
        s.append(&id, run(4, "request_changes")).unwrap();
        s.append(&id, verify()).unwrap();
        assert_eq!(read(&s), Vec::<String>::new());
    }

    /// ADR-243: the last brief is the newest one a run's end records as taken, whatever ran after it; a brief that
    /// was only sent (the prompt that carried it) is not one.
    #[test]
    fn the_last_brief_is_the_newest_one_a_run_took() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        assert_eq!(s.last_brief(&id).unwrap(), None);
        let injected = |text: &str, brief| EventKind::Injected { channel: "prompt".into(), text: text.into(), brief };
        let ended = |run_no, brief| EventKind::RunEnded {
            run_no,
            outcome: "paused".into(),
            end_pin: None,
            brief,
            unopened: false,
            ran_ms: None,
        };
        s.append(&id, injected("# Goal v1", Some(1))).unwrap();
        assert_eq!(s.last_brief(&id).unwrap(), None, "sent, not yet taken");
        let first = s.append(&id, ended(1, Some(1))).unwrap();
        s.append(&id, injected("# Goal v2", Some(2))).unwrap();
        s.append(&id, ended(2, None)).unwrap();
        s.append(&id, injected("continue", None)).unwrap();
        s.append(&id, ended(3, None)).unwrap();
        assert_eq!(s.last_brief(&id).unwrap(), Some((first.seq, 1)), "v2 was refused");
        let third = s.append(&id, ended(4, Some(2))).unwrap();
        assert_eq!(s.last_brief(&id).unwrap(), Some((third.seq, 2)));
    }

    /// F-039: the goal's wall clock is the sum of its runs, and a spend once not measured stays marked so.
    #[test]
    fn runs_add_up_on_the_goal_and_an_unmeasured_spend_stays_marked() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        let ended = |run_no, ran_ms| EventKind::RunEnded {
            run_no,
            outcome: "paused".into(),
            end_pin: None,
            brief: None,
            unopened: false,
            ran_ms,
        };
        let cost = |total_usd, unmeasured| EventKind::CostUpdated { total_usd, unmeasured };
        s.append(&id, ended(1, Some(1_500))).unwrap();
        s.append(&id, ended(2, None)).unwrap();
        s.append(&id, ended(3, Some(2_000))).unwrap();
        assert_eq!((s.goal(&id).unwrap().wall_ms, s.summary(&id).unwrap().wall_ms), (3_500, 3_500));
        s.append(&id, cost(0.5, None)).unwrap();
        assert_eq!(s.summary(&id).unwrap().cost_unmeasured, None, "measured");
        s.append(&id, cost(0.5, Some(true))).unwrap();
        s.append(&id, cost(0.75, None)).unwrap();
        let (rec, sum) = (s.goal(&id).unwrap(), s.summary(&id).unwrap());
        assert!(rec.cost_unmeasured && (rec.cost_usd - 0.75).abs() < 1e-9);
        assert_eq!(sum.cost_unmeasured, Some(true), "a later measured total is still a lower bound");
    }

    /// Iteration 24: an event with no row of its own reaches the desk with its words, read back or just appended, in
    /// the language of the moment; any other event carries none.
    #[test]
    fn an_event_with_no_row_of_its_own_comes_worded() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        let canary = EventKind::CanaryChecked {
            criterion: "C1".into(),
            pin: "abc".into(),
            state: tower_core::view::CanaryState::Intact,
        };
        let appended = s.append(&id, canary).unwrap();
        let said = tower_core::i18n::event_words(&appended.event, || s.lang());
        assert!(said.is_some());
        assert_eq!(appended.words, said);
        assert_eq!(s.append(&id, EventKind::tower_note("n")).unwrap().words, None);
        let read: Vec<Option<String>> = s.trace(&id, None, 100).unwrap().into_iter().map(|e| e.words).collect();
        assert!(read.contains(&said), "{read:?}");
        assert_eq!(read.iter().filter(|w| w.is_some()).count(), 1, "{read:?}");
        assert_eq!(s.events_since(&id, 0).unwrap().iter().filter(|e| e.words == said).count(), 1);
    }

    /// Review 18: the live line names work. A note, the hand-in and a question to you leave it on the call at work;
    /// stopped, it keeps the last call's words and says no call is in flight. A goal at rest gets none from a call
    /// (iteration 21: one its stopped run's engine started, handled after the stop).
    #[test]
    fn the_live_line_names_work_and_says_when_none_is_in_flight() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        // A run at work: a new goal is idle.
        s.append(&id, EventKind::ModeChanged { mode: Mode::Thinking }).unwrap();
        let start = |s: &mut Store, id: &str, call: &str, tool: &str| {
            s.append(
                id,
                EventKind::ToolStarted { call_id: call.into(), tool: tool.into(), summary: format!("{tool} it") },
            )
            .unwrap();
        };
        let line = |s: &Store| s.summary(&id).unwrap().live_line.expect("a live line");
        start(&mut s, &id, "1", "bash");
        assert_eq!((line(&s).action, line(&s).target, line(&s).running), ("bash".into(), "bash it".into(), true));
        for (call, tool) in [("2", "log"), ("3", "submit"), ("4", "ask_user")] {
            start(&mut s, &id, call, tool);
            assert_eq!((line(&s).action, line(&s).running), ("bash".into(), true), "{tool} is not work");
        }
        s.stop_live_line(&id).unwrap();
        assert_eq!((line(&s).action, line(&s).target, line(&s).running), ("bash".into(), "bash it".into(), false));
        // A goal with no live line has none to stop.
        let project_id = s.goal(&id).unwrap().project_id;
        let other = s
            .create_goal(NewGoal {
                project_id,
                title: "u".into(),
                contract: Contract::quick("y", None, tower_core::Lang::En),
            })
            .unwrap()
            .id;
        s.stop_live_line(&other).unwrap();
        assert_eq!(s.summary(&other).unwrap().live_line, None);
        // At rest, idle or settled, a call's start puts no live line up.
        start(&mut s, &other, "5", "bash");
        assert_eq!(s.summary(&other).unwrap().live_line, None, "idle");
        s.append(&other, EventKind::ModeChanged { mode: Mode::Settled }).unwrap();
        start(&mut s, &other, "6", "bash");
        assert_eq!(s.summary(&other).unwrap().live_line, None, "settled");
    }

    #[test]
    fn transitions_go_through_the_state_machine() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        assert!(s.transition(&id, Transition::Submitted, None, "").is_err(), "draft cannot be claimed");
        s.transition(&id, Transition::Ratify, None, "").unwrap();
        s.transition(&id, Transition::Pause { reason: PauseReason::Human }, None, "").unwrap();
        let g = s.goal(&id).unwrap();
        assert_eq!(g.state, LifecycleState::Paused);
        assert_eq!(g.pause_reason, Some(PauseReason::Human));
        s.transition(&id, Transition::RunStarted, None, "").unwrap();
        assert_eq!(s.goal(&id).unwrap().pause_reason, None);
    }

    /// F-031 review round 1: accepted work is what the verification your acceptance rested on passed; a later
    /// verification's record or a pause does not change it; the agent having it again ends it.
    #[test]
    fn accepted_work_is_what_your_acceptance_rested_on_until_you_hand_it_back() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        let go = |s: &mut Store, t: Transition, reason: Option<PauseReason>| {
            s.transition(&id, t, reason, "").unwrap();
        };
        let finished = |pin: &str, passed: bool| EventKind::VerifyFinished {
            pin: pin.into(),
            passed,
            env_error: false,
            contract_version: Some(1),
            tree: None,
            inputs: None,
        };
        go(&mut s, Transition::Ratify, None);
        go(&mut s, Transition::RunStarted, None);
        go(&mut s, Transition::Submitted, None);
        go(&mut s, Transition::VerifyStarted, None);
        s.append(&id, finished("p1", true)).unwrap();
        go(&mut s, Transition::VerifyPassed, None);
        assert_eq!(s.accepted_work(&id).unwrap(), None, "not accepted yet");
        go(&mut s, Transition::Accept, None);
        let p1 = Some(AcceptedWork { pin: Some("p1".into()), contract_version: Some(1) });
        assert_eq!(s.accepted_work(&id).unwrap(), p1);

        // Verified again: changed work passed and was recorded, then it paused.
        go(&mut s, Transition::VerifyStarted, None);
        s.append(&id, finished("p2", true)).unwrap();
        go(&mut s, Transition::VerifyFailed { rework: false }, Some(PauseReason::VerifyEnvError));
        assert_eq!(s.accepted_work(&id).unwrap(), p1, "still what you accepted");

        // You continued it: the agent has it again.
        go(&mut s, Transition::RunStarted, None);
        assert_eq!(s.accepted_work(&id).unwrap(), None);
    }

    #[test]
    fn a_stale_state_change_is_rejected() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        let err = s.append(
            &id,
            EventKind::StateChanged {
                from: LifecycleState::Running,
                to: LifecycleState::Claimed,
                reason: None,
                note: String::new(),
            },
        );
        assert!(matches!(err, Err(StoreError::Conflict(_))));
        // Nothing was written: the transaction rolled back.
        assert_eq!(s.trace(&id, None, 10).unwrap().len(), 1);
    }

    #[test]
    fn rework_runs_are_counted() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        s.append(&id, EventKind::RunStarted { run_no: 1, purpose: "initial".into(), start_pin: None }).unwrap();
        s.append(&id, EventKind::RunStarted { run_no: 2, purpose: "rework".into(), start_pin: None }).unwrap();
        let g = s.goal(&id).unwrap();
        assert_eq!((g.run_no, g.rework_cycles), (2, 1));
    }

    #[test]
    fn trace_pages_newest_first() {
        let (mut s, _) = store();
        let id = goal(&mut s);
        for i in 0..5 {
            s.append(&id, EventKind::tower_note(i.to_string())).unwrap();
        }
        let page = s.trace(&id, None, 3).unwrap();
        assert_eq!(page.len(), 3);
        let next = s.trace(&id, Some(page[2].seq), 10).unwrap();
        assert_eq!(next.len(), 3, "two notes plus goal_created");
    }
}
