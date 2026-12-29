//! Schema and forward-only migrations, tracked with `PRAGMA user_version`.

use rusqlite::Connection;

const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE projects (
        id            TEXT PRIMARY KEY,
        name          TEXT NOT NULL,
        root          TEXT NOT NULL UNIQUE,
        base_branch   TEXT NOT NULL,
        test_command  TEXT,
        created_at    INTEGER NOT NULL
    );

    CREATE TABLE goals (
        id              TEXT PRIMARY KEY,
        seq             INTEGER NOT NULL UNIQUE,
        project_id      TEXT NOT NULL REFERENCES projects(id),
        title           TEXT NOT NULL,
        state           TEXT NOT NULL,
        pause_reason    TEXT,
        mode            TEXT NOT NULL DEFAULT 'idle',
        contract        TEXT NOT NULL,
        workspace       TEXT,
        base_commit     TEXT,
        pin             TEXT,
        verified_pin    TEXT,
        branch          TEXT,
        session_file    TEXT,
        submit_summary  TEXT,
        live_line       TEXT,
        diffstat        TEXT,
        run_no          INTEGER NOT NULL DEFAULT 0,
        rework_cycles   INTEGER NOT NULL DEFAULT 0,
        cost_usd        REAL NOT NULL DEFAULT 0,
        run_started_at  INTEGER,
        created_at      INTEGER NOT NULL,
        updated_at      INTEGER NOT NULL,
        last_viewed_at  INTEGER
    );
    CREATE INDEX goals_project ON goals(project_id);

    -- The append-only log. Projections below are derived from it.
    CREATE TABLE events (
        seq      INTEGER PRIMARY KEY AUTOINCREMENT,
        goal_id  TEXT NOT NULL,
        at       INTEGER NOT NULL,
        kind     TEXT NOT NULL,
        source   TEXT NOT NULL,
        payload  TEXT NOT NULL
    );
    CREATE INDEX events_goal ON events(goal_id, seq);

    CREATE TABLE runs (
        goal_id     TEXT NOT NULL,
        run_no      INTEGER NOT NULL,
        purpose     TEXT NOT NULL,
        started_at  INTEGER NOT NULL,
        ended_at    INTEGER,
        outcome     TEXT,
        PRIMARY KEY (goal_id, run_no)
    );

    -- Claim ids come from the engine's tool call ids, which are only unique
    -- within one goal's run; the key is therefore per goal.
    CREATE TABLE claims (
        id         TEXT NOT NULL,
        goal_id    TEXT NOT NULL,
        kind       TEXT NOT NULL,
        text       TEXT NOT NULL,
        criterion  TEXT,
        at         INTEGER NOT NULL,
        run_no     INTEGER NOT NULL,
        approved   INTEGER,
        PRIMARY KEY (goal_id, id)
    );
    CREATE INDEX claims_goal ON claims(goal_id, at);

    -- Latest verifier result per criterion.
    CREATE TABLE criterion_results (
        goal_id      TEXT NOT NULL,
        criterion    TEXT NOT NULL,
        pin          TEXT NOT NULL,
        passed       INTEGER NOT NULL,
        exit_code    INTEGER,
        duration_ms  INTEGER NOT NULL,
        output_tail  TEXT NOT NULL,
        at           INTEGER NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );

    -- Latest agent-environment observation per criterion.
    CREATE TABLE observations (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        passed     INTEGER NOT NULL,
        at         INTEGER NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );

    CREATE TABLE human_checks (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        checked    INTEGER NOT NULL,
        at         INTEGER NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );

    CREATE TABLE inbox (
        id           TEXT PRIMARY KEY,
        goal_id      TEXT NOT NULL,
        kind         TEXT NOT NULL,
        title        TEXT NOT NULL,
        body         TEXT NOT NULL,
        options      TEXT NOT NULL,
        allow_text   INTEGER NOT NULL,
        urgency      INTEGER NOT NULL,
        -- Correlates with an engine dialog request, when there is one.
        engine_ref   TEXT,
        created_at   INTEGER NOT NULL,
        resolved_at  INTEGER,
        response     TEXT
    );
    CREATE INDEX inbox_open ON inbox(resolved_at, urgency, created_at);

    CREATE TABLE settings (
        key    TEXT PRIMARY KEY,
        value  TEXT NOT NULL
    );
    "#,
    // 2: local files and project memory
    r#"
    ALTER TABLE projects ADD COLUMN local_files TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE projects ADD COLUMN memory TEXT NOT NULL DEFAULT '';
    "#,
    // 3: workspace setup command
    r#"
    ALTER TABLE projects ADD COLUMN setup_command TEXT NOT NULL DEFAULT '';
    "#,
    // 4: criteria on the base commit; review state kept by the interface
    r#"
    CREATE TABLE baseline_results (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        command    TEXT NOT NULL,
        base       TEXT NOT NULL,
        passed     INTEGER NOT NULL,
        at         INTEGER NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );
    CREATE TABLE goal_ui_state (
        goal_id    TEXT NOT NULL,
        key        TEXT NOT NULL,
        value      TEXT NOT NULL,
        PRIMARY KEY (goal_id, key)
    );
    "#,
    // 5: files each goal's workspace changes, for overlap detection
    r#"
    ALTER TABLE goals ADD COLUMN touched TEXT NOT NULL DEFAULT '[]';
    "#,
    // 6: the pull request opened from Tower
    r#"
    ALTER TABLE goals ADD COLUMN pr TEXT;
    "#,
    // 7: the variable part of an inbox title, so titles are written at read time
    r#"
    ALTER TABLE inbox ADD COLUMN subject TEXT NOT NULL DEFAULT '';
    "#,
    // 8: the result of running a project's test command on its base branch
    r#"
    ALTER TABLE projects ADD COLUMN test_check TEXT;
    "#,
    // 9: each run's starting snapshot, for rolling back
    r#"
    ALTER TABLE runs ADD COLUMN start_pin TEXT;
    "#,
    // 10: criteria re-run with the agent's edits to existing tests undone
    r#"
    CREATE TABLE original_results (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        pin        TEXT NOT NULL,
        passed     INTEGER NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );
    "#,
    // 11: "remind me later" on Needs-You items
    r#"
    ALTER TABLE inbox ADD COLUMN snoozed_until INTEGER;
    "#,
    // 12: held-out tests, copied into verification only
    r#"
    ALTER TABLE projects ADD COLUMN holdout_files TEXT NOT NULL DEFAULT '[]';
    "#,
    // 13: screenshots for `look` criteria
    r#"
    CREATE TABLE looks (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        side       TEXT NOT NULL,
        pin        TEXT NOT NULL,
        file       TEXT,
        error      TEXT,
        PRIMARY KEY (goal_id, criterion, side)
    );
    "#,
    // 14: "the latest event of a kind" without scanning a long trace
    r#"
    CREATE INDEX events_goal_kind ON events(goal_id, kind, seq);
    "#,
    // 15: a baseline that could not run says why
    r#"
    ALTER TABLE baseline_results ADD COLUMN error TEXT;
    "#,
    // 16: results from runs with the held-out tests present go to the human only
    r#"
    ALTER TABLE criterion_results ADD COLUMN held_out INTEGER NOT NULL DEFAULT 0;
    "#,
    // 17: what the must-fail canary showed, per criterion
    r#"
    CREATE TABLE canary_results (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        pin        TEXT NOT NULL,
        state      TEXT NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );
    "#,
    // 18: loopback opened for a criterion's verification, and a project's
    // standing choice to open it
    r#"
    CREATE TABLE loopback_opened (
        goal_id    TEXT NOT NULL,
        criterion  TEXT NOT NULL,
        command    TEXT NOT NULL,
        why        TEXT NOT NULL,
        PRIMARY KEY (goal_id, criterion)
    );
    ALTER TABLE projects ADD COLUMN loopback_open INTEGER NOT NULL DEFAULT 0;
    "#,
    // 19: which held-out test files each result proved it ran (JSON)
    r#"
    ALTER TABLE criterion_results ADD COLUMN held_out_proof TEXT;
    "#,
    // 20: flaky criterion tag + look console errors & mobile screenshot
    r#"
    ALTER TABLE criterion_results ADD COLUMN flaky INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE looks ADD COLUMN console_errors TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE looks ADD COLUMN mobile_file TEXT;
    "#,
    // 21: learning loop memory ratification queue + calibration scoreboard facts
    r#"
    CREATE TABLE memory_proposals (
        id            TEXT PRIMARY KEY,
        scope         TEXT NOT NULL,
        project_id    TEXT,
        goal_id       TEXT,
        text          TEXT NOT NULL,
        detail        TEXT NOT NULL DEFAULT '',
        origin        TEXT NOT NULL,
        evidence      TEXT NOT NULL DEFAULT '[]',
        taint_level   TEXT NOT NULL,
        taint_classes TEXT NOT NULL DEFAULT '[]',
        status        TEXT NOT NULL DEFAULT 'pending',
        created_at    INTEGER NOT NULL,
        resolved_at   INTEGER
    );
    CREATE INDEX memory_proposals_status ON memory_proposals(status, created_at DESC);

    CREATE TABLE calibration_facts (
        goal_id           TEXT PRIMARY KEY,
        project_id        TEXT NOT NULL,
        engine            TEXT NOT NULL,
        model             TEXT NOT NULL,
        first_pass        INTEGER,
        rework_cycles     INTEGER NOT NULL DEFAULT 0,
        had_high_sentinel INTEGER NOT NULL DEFAULT 0,
        reported_blocked  INTEGER NOT NULL DEFAULT 0,
        cost_usd          REAL NOT NULL DEFAULT 0,
        recorded_at       INTEGER NOT NULL
    );
    CREATE INDEX calibration_facts_group ON calibration_facts(engine, model, project_id);
    "#,
    // 22: scheduled goals, merge queue, multimodal attachments & cross-goal dependencies
    r#"
    CREATE TABLE scheduled_goals (
        id                TEXT PRIMARY KEY,
        project_id        TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        title             TEXT NOT NULL,
        cron_expr         TEXT NOT NULL,
        contract_template TEXT NOT NULL,
        enabled           INTEGER NOT NULL DEFAULT 1,
        last_run_at       INTEGER,
        next_run_at       INTEGER,
        last_goal_id      TEXT,
        unattended_strict INTEGER NOT NULL DEFAULT 1,
        last_checkpoint   TEXT,
        created_at        INTEGER NOT NULL
    );

    CREATE TABLE merge_queue (
        goal_id        TEXT PRIMARY KEY,
        project_id     TEXT NOT NULL,
        position       INTEGER NOT NULL,
        status         TEXT NOT NULL DEFAULT 'queued',
        conflict_files TEXT NOT NULL DEFAULT '[]',
        updated_at     INTEGER NOT NULL
    );
    CREATE INDEX merge_queue_project ON merge_queue(project_id, position);

    CREATE TABLE goal_attachments (
        id         TEXT PRIMARY KEY,
        goal_id    TEXT NOT NULL,
        name       TEXT NOT NULL,
        mime       TEXT NOT NULL,
        path       TEXT NOT NULL,
        size_bytes INTEGER NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX goal_attachments_goal ON goal_attachments(goal_id, created_at);

    CREATE TABLE goal_dependencies (
        goal_id            TEXT NOT NULL,
        depends_on_goal_id TEXT NOT NULL,
        PRIMARY KEY (goal_id, depends_on_goal_id)
    );
    CREATE INDEX goal_dependencies_dep ON goal_dependencies(depends_on_goal_id);
    "#,
    // 23: fast projections for dynamic port block & escalated model
    r#"
    ALTER TABLE goals ADD COLUMN port_base INTEGER;
    ALTER TABLE goals ADD COLUMN escalated_model TEXT;
    "#,
    // 24: an inbox item Tower closed before the event said so (review 23, record only: an older trace still read "Your
    // answer: Withdrawn: The run stopped"). Its words were Tower's alone: withdrawn, replaced by a newer one, timed out.
    // So it was meant; matched by words in any case, it also took answers a person wrote like them, which 25 gives back.
    // The one change made to events already written, with 25 (docs/06 §6.6.2): `source` and `auto`, never the words.
    r#"
    UPDATE events SET source = 'system', payload = json_set(payload, '$.auto', json('true'))
    WHERE kind = 'inbox_resolved' AND json_extract(payload, '$.auto') IS NULL
      AND (json_extract(payload, '$.response') LIKE 'Withdrawn: %'
        OR json_extract(payload, '$.response') LIKE '撤回：%'
        OR json_extract(payload, '$.response') IN ('Replaced by a newer one', '被更新的一项取代')
        OR json_extract(payload, '$.response') LIKE '(timed out: %'
        OR json_extract(payload, '$.response') LIKE '（已超时：%');
    "#,
    // 25: what 24 took from a person goes back (review 24, R24-P3-02). 24 told Tower's closings by their words alone,
    // and SQLite's LIKE ignores case, so an answer worded like one ("withdrawn: the PR, please redo it", "WITHDRAWN:
    // yes") became Tower's. The item's own row tells instead: Tower wrote a withdrawal's or a replacement's response
    // there in brackets ("(withdrawn: …)", "（撤回：…）") and the event's without, while a person's answer is the same in
    // both; a question that timed out said one sentence, word for word. A closing 24 could have marked that is neither
    // is a person's again, as it was written. Compared with `=` and `substr`, case and all.
    r#"
    UPDATE events SET source = 'human', payload = json_remove(payload, '$.auto')
    WHERE kind = 'inbox_resolved' AND json_extract(payload, '$.auto') = 1
      AND (json_extract(payload, '$.response') LIKE 'Withdrawn: %'
        OR json_extract(payload, '$.response') LIKE '撤回：%'
        OR json_extract(payload, '$.response') IN ('Replaced by a newer one', '被更新的一项取代')
        OR json_extract(payload, '$.response') LIKE '(timed out: %'
        OR json_extract(payload, '$.response') LIKE '（已超时：%')
      AND json_extract(payload, '$.response') NOT IN
        ('(timed out: the asker stopped waiting for an answer)', '（已超时：提问的一方不再等这个回答）')
      AND NOT EXISTS (
        SELECT 1 FROM inbox i WHERE i.id = json_extract(events.payload, '$.item_id') AND (
          i.response = '（' || json_extract(events.payload, '$.response') || '）'
          OR (substr(json_extract(events.payload, '$.response'), 1, 11) = 'Withdrawn: '
            AND i.response = '(withdrawn: ' || substr(json_extract(events.payload, '$.response'), 12) || ')')
          OR (json_extract(events.payload, '$.response') = 'Replaced by a newer one'
            AND i.response = '(replaced by a newer one)')));
    "#,
    // 26: evidence keeps the scope it was verified in (ADR-242, backend evolution WP3): the contract version a
    // verification judged (the goal's verified state is of that version), the command a result ran (for the record
    // only), whether a later verification or run has superseded a result, and the snapshot and contract version a
    // human check judged. Results, verified states and checks written before have none of these, so they count for
    // no contract and no snapshot: a goal verified by an older Tower is verified (and its human criteria checked)
    // again before accept.
    r#"
    ALTER TABLE goals ADD COLUMN verified_version INTEGER;
    ALTER TABLE criterion_results ADD COLUMN contract_version INTEGER;
    ALTER TABLE criterion_results ADD COLUMN command TEXT;
    ALTER TABLE criterion_results ADD COLUMN superseded INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE human_checks ADD COLUMN pin TEXT;
    ALTER TABLE human_checks ADD COLUMN contract_version INTEGER;
    "#,
    // 27: the goal's budget across its runs (F-039, backend evolution WP6a): the wall-clock time its runs took
    // together (from each run end's `ran_ms`; ends written before it count for nothing), and whether a run spent what
    // its engine could not price, which makes `cost_usd` a lower bound for good.
    r#"
    ALTER TABLE goals ADD COLUMN wall_ms INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE goals ADD COLUMN cost_unmeasured INTEGER NOT NULL DEFAULT 0;
    "#,
    // 28: evidence keeps what it was verified with besides the snapshot and the contract (F-092, an amendment to
    // ADR-242, backend evolution WP8): the key of a verification's inputs (the setup in effect, the held-out
    // patterns and the held-out tests' content) on each result and on the goal's verified state, and the digest of
    // the held-out tests' content as Tower last read it, per project. Results and verified states written before
    // have no key, so a goal verified by an older Tower and not yet accepted is verified again before accept.
    r#"
    ALTER TABLE goals ADD COLUMN verified_inputs TEXT;
    ALTER TABLE criterion_results ADD COLUMN inputs TEXT;
    ALTER TABLE projects ADD COLUMN held_out_digest TEXT;
    "#,
    // 29: agent observations keep the same scope as verifier results and human checks (ADR-242): the snapshot pin,
    // contract version, run number, and whether a newer run, human edit, rollback, contract amendment, or snapshot
    // has superseded them, and runs record their end_pin so later pins only bind matching observations. Rows written
    // before have none of these and stay stale even on historically accepted goals.
    r#"
    ALTER TABLE observations ADD COLUMN pin TEXT;
    ALTER TABLE observations ADD COLUMN contract_version INTEGER;
    ALTER TABLE observations ADD COLUMN run_no INTEGER;
    ALTER TABLE observations ADD COLUMN superseded INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE runs ADD COLUMN end_pin TEXT;
    "#,
];

/// The schema an existing database is at, when a migration will run on it (`None`: a new database, one that is up
/// to date, or one a newer Tower wrote, which `migrate` refuses).
pub(crate) fn pending(conn: &Connection) -> crate::Result<Option<usize>> {
    let current: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    Ok((current > 0 && current < MIGRATIONS.len()).then_some(current))
}

/// Brings the schema up to date. A database a newer Tower wrote (a schema
/// version this Tower does not know) is refused and left untouched: read
/// with an older schema in mind, it would be misread and then written over.
pub(crate) fn migrate(conn: &mut Connection) -> crate::Result<()> {
    let current: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    if current > MIGRATIONS.len() {
        return Err(crate::StoreError::NewerDatabase { found: current, known: MIGRATIONS.len() });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use tower_core::view::InboxKind;
    use tower_core::{EventKind, LifecycleState};

    use super::*;
    use crate::{Store, StoreError};

    /// A contract as the first Tower stored it (b8882b9): none of the fields
    /// added since.
    const V1_CONTRACT: &str = r#"{"version":1,"intent":"Fix the checkout","done_when":"","constraints":[],
        "criteria":[{"id":"C1","title":"tests pass","kind":{"type":"exec","command":"npm test","timeout_secs":600}},
                    {"id":"C2","title":"looks right","kind":{"type":"human"}}],
        "scope":{"include":[],"exclude":[],"readonly":[]},
        "budget":{"soft_usd":5.0,"hard_usd":8.0,"wall_minutes":90},
        "autonomy":"standard","max_rework":3,"setup":"","model":"","thinking":""}"#;

    /// A database the first Tower wrote: schema 1, one paused goal with a
    /// trace and an open Needs-You item.
    fn v1_database(path: &std::path::Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, root, base_branch, test_command, created_at)
             VALUES ('prj_1', 'web', '/r/web', 'main', 'npm test', 1000)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO goals (id, seq, project_id, title, state, pause_reason, mode, contract, run_no, created_at, updated_at)
             VALUES ('G-0001', 1, 'prj_1', 'Fix the checkout', 'paused', 'human', 'idle', ?1, 1, 1000, 2000)",
            [V1_CONTRACT],
        )
        .unwrap();
        let events = [
            ("goal_created", "human", r#"{"kind":"goal_created","title":"Fix the checkout"}"#.to_string()),
            ("contract_ratified", "human", format!(r#"{{"kind":"contract_ratified","contract":{V1_CONTRACT}}}"#)),
            ("state_changed", "system", r#"{"kind":"state_changed","from":"draft","to":"ready"}"#.to_string()),
            ("run_started", "system", r#"{"kind":"run_started","run_no":1,"purpose":"start"}"#.to_string()),
            ("steered", "human", r#"{"kind":"steered","text":"use Money"}"#.to_string()),
            (
                "state_changed",
                "human",
                r#"{"kind":"state_changed","from":"running","to":"paused","reason":"human"}"#.to_string(),
            ),
        ];
        for (i, (kind, source, payload)) in events.iter().enumerate() {
            conn.execute(
                "INSERT INTO events (goal_id, at, kind, source, payload) VALUES ('G-0001', ?1, ?2, ?3, ?4)",
                params![1000 + i as i64, kind, source, payload],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO inbox (id, goal_id, kind, title, body, options, allow_text, urgency, created_at)
             VALUES ('inb_1', 'G-0001', 'paused', 'Paused: you paused it', '', '[\"Continue\"]', 0, 2, 2000)",
            [],
        )
        .unwrap();
    }

    /// Runs the migrations up to `n` alone, as a Tower of that schema would have.
    fn migrate_to(conn: &mut Connection, n: usize) {
        let current = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
        for (i, sql) in MIGRATIONS.iter().enumerate().take(n).skip(current) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", (i + 1) as i64).unwrap();
        }
    }

    /// Review 23 (record only): an item Tower closed before its event said so read in an older trace as your answer.
    /// Review 24 (R24-P3-02): 24 gave Tower its closings by their words, in any case, and so took answers a person wrote
    /// worded like them; 25 gives them back, by the item's own row (Tower wrote a withdrawal's or a replacement's
    /// response there in brackets; a person's answer is the same in both). Review 24 (record 3): read now, Tower's
    /// closing says today's sentence, naming the item, in the language it was written in; the log keeps its words.
    #[test]
    fn an_older_trace_gives_tower_its_closings_and_a_person_their_answers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tower.db");
        v1_database(&path);
        let conn = Connection::open(&path).unwrap();
        // (the event's response, the item's, `auto` as written, Tower's sentence today; none for a person's answer)
        let t = |what: &str, why: &str| Some(format!("Tower closed “{what}”: {why}"));
        let z = |what: &str, why: &str| Some(format!("Tower 关闭了“{what}”：{why}"));
        let timed_en = "(timed out: the asker stopped waiting for an answer)";
        let timed_zh = "（已超时：提问的一方不再等这个回答）";
        let closings: Vec<(&str, &str, bool, Option<String>)> = vec![
            // An older Tower's, before `auto`: the item's response in brackets, or the one timed-out sentence.
            ("Withdrawn: The run stopped", "(withdrawn: The run stopped)", false, t("Q0?", "The run stopped")),
            ("撤回：运行已停止", "（撤回：运行已停止）", false, z("Q1?", "运行已停止")),
            ("Replaced by a newer one", "(replaced by a newer one)", false, t("Q2?", "A newer one replaced it")),
            ("被更新的一项取代", "（被更新的一项取代）", false, z("Q3?", "被更新的一项取代")),
            (timed_en, timed_en, false, t("Q4?", "It timed out; the asker stopped waiting for an answer")),
            (timed_zh, timed_zh, false, z("Q5?", "已超时，提问的一方不再等这个回答")),
            // fd9d3d4's, written with `auto`: 25 leaves them be.
            ("Withdrawn: Accepted", "(withdrawn: Accepted)", true, t("Q6?", "Accepted")),
            (timed_en, timed_en, true, t("Q7?", "It timed out; the asker stopped waiting for an answer")),
            // A person's answers: the same on the item, whatever the words, Tower's own included.
            ("订单号", "订单号", false, None),
            ("Withdrawn", "Withdrawn", false, None),
            ("withdrawn: the PR, please redo it", "withdrawn: the PR, please redo it", false, None),
            ("WITHDRAWN: yes", "WITHDRAWN: yes", false, None),
            ("(Timed Out: I was away)", "(Timed Out: I was away)", false, None),
            ("Withdrawn: I changed my mind", "Withdrawn: I changed my mind", false, None),
            ("撤回：不需要了", "撤回：不需要了", false, None),
            ("Replaced by a newer one", "Replaced by a newer one", false, None),
            (
                "(TIMED OUT: the asker stopped waiting for an answer)",
                "(TIMED OUT: the asker stopped waiting for an answer)",
                false,
                None,
            ),
        ];
        for (i, (said, kept, auto, _)) in closings.iter().enumerate() {
            conn.execute(
                "INSERT INTO inbox (id, goal_id, kind, title, body, options, allow_text, urgency, created_at, resolved_at, response)
                 VALUES (?1, 'G-0001', 'question', ?2, '', '[]', 1, 2, 2500, ?3, ?4)",
                params![format!("inb_q{i}"), format!("Q{i}?"), 3000 + i as i64, kept],
            )
            .unwrap();
            let mut payload =
                serde_json::json!({"kind": "inbox_resolved", "item_id": format!("inb_q{i}"), "response": said});
            if *auto {
                payload["auto"] = true.into();
            }
            conn.execute(
                "INSERT INTO events (goal_id, at, kind, source, payload) VALUES ('G-0001', ?1, 'inbox_resolved', ?2, ?3)",
                params![3000 + i as i64, if *auto { "system" } else { "human" }, payload.to_string()],
            )
            .unwrap();
        }
        // Up to 24 alone, words in any case are Tower's: the person's "WITHDRAWN: yes" was taken.
        let mut conn = conn;
        migrate_to(&mut conn, 24);
        let taken: String = conn
            .query_row(
                "SELECT source FROM events WHERE json_extract(payload, '$.response') = 'WITHDRAWN: yes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(taken, "system", "24 took it; 25 is what gives it back");
        drop(conn);

        let s = Store::open(&path).unwrap();
        let read: Vec<(String, bool, tower_core::event::Source)> = s
            .trace("G-0001", None, 100)
            .unwrap()
            .into_iter()
            .rev()
            .filter_map(|e| match e.event {
                EventKind::InboxResolved { response, auto, .. } => Some((response, auto, e.source)),
                _ => None,
            })
            .collect();
        use tower_core::event::Source::{Human, System};
        let expected: Vec<_> = closings
            .iter()
            .map(|(said, _, _, today)| match today {
                Some(today) => (today.clone(), true, System),
                None => (said.to_string(), false, Human),
            })
            .collect();
        assert_eq!(read, expected);
        // The log keeps what was written: only `source` and `auto` were ever changed.
        let kept: Vec<String> = s
            .conn
            .prepare(
                "SELECT json_extract(payload, '$.response') FROM events WHERE kind = 'inbox_resolved' ORDER BY seq",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(kept, closings.iter().map(|c| c.0.to_string()).collect::<Vec<_>>());
    }

    #[test]
    fn a_database_from_the_first_tower_opens_and_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tower.db");
        v1_database(&path);

        let s = Store::open(&path).unwrap();

        let all = s.summaries().unwrap();
        assert_eq!(all.len(), 1);
        let g = &all[0];
        assert_eq!((g.id.as_str(), g.state, g.needs_you), ("G-0001", LifecycleState::Paused, 1));
        assert_eq!((g.progress.machine, g.progress.human), (1, 1));
        let detail = s.detail("G-0001").unwrap();
        assert_eq!(detail.contract.intent, "Fix the checkout");
        assert_eq!(detail.criteria.len(), 2);
        let trace = s.trace("G-0001", None, 100).unwrap();
        assert_eq!(trace.len(), 6);
        assert!(trace.iter().any(|e| matches!(&e.event, EventKind::Steered { text, .. } if text == "use Money")));
        let inbox = s.open_inbox_items().unwrap();
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].kind, InboxKind::Paused);
        let version: usize = s.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
        assert_eq!(version, MIGRATIONS.len());
    }

    /// Migration 26 (ADR-242): a goal an older Tower (schema 25) verified and left ready to accept. Its result and
    /// verified state carry no contract version, so after the upgrade they count for no contract: the board shows
    /// nothing verified and the goal is not verified for its contract until it is verified again.
    #[test]
    fn a_goal_verified_before_contract_versions_is_verified_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tower.db");
        v1_database(&path);
        let mut conn = Connection::open(&path).unwrap();
        migrate_to(&mut conn, 25);
        conn.execute_batch(
            "UPDATE goals SET state = 'in_review', pause_reason = NULL, pin = 'p1', verified_pin = 'p1'
             WHERE id = 'G-0001';
             INSERT INTO criterion_results (goal_id, criterion, pin, passed, exit_code, duration_ms, output_tail, at)
             VALUES ('G-0001', 'C1', 'p1', 1, 0, 5, 'ok', 3000);
             INSERT INTO human_checks (goal_id, criterion, checked, at) VALUES ('G-0001', 'C2', 1, 3000);",
        )
        .unwrap();
        let before: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(before, 25);
        drop(conn);

        let s = Store::open(&path).unwrap();
        let version: usize = s.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
        assert_eq!(version, MIGRATIONS.len());
        let g = s.goal("G-0001").unwrap();
        assert_eq!(
            (g.state, g.verified_pin.as_deref(), g.verified_version),
            (LifecycleState::InReview, Some("p1"), None)
        );
        let summary = s.summary("G-0001").unwrap();
        assert_eq!(summary.progress.verified, 0);
        assert_eq!(summary.verified_pin, None, "not verified for its contract");
        assert_eq!(summary.progress.human_done, 0, "a check that kept no snapshot judged none of them");
        let d = s.detail("G-0001").unwrap();
        let v = d.criteria[0].verified.as_ref().expect("the result is still shown");
        assert!(v.passed && v.stale, "{v:?}");
        assert!(!d.criteria[1].human_checked);
    }

    /// Migration 26, the other side: a goal an older Tower verified and accepted (its seal, `Tower-Verified`, is
    /// written in your repository) is shown as it was accepted, not as unverified history. Nothing is backfilled;
    /// what is read is what that Tower recorded, and only while the goal stays accepted.
    #[test]
    fn a_goal_accepted_before_contract_versions_keeps_its_record() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tower.db");
        v1_database(&path);
        let mut conn = Connection::open(&path).unwrap();
        migrate_to(&mut conn, 25);
        conn.execute_batch(
            "UPDATE goals SET state = 'accepted', pause_reason = NULL, pin = 'p1', verified_pin = 'p1'
             WHERE id = 'G-0001';
             INSERT INTO criterion_results (goal_id, criterion, pin, passed, exit_code, duration_ms, output_tail, at)
             VALUES ('G-0001', 'C1', 'p1', 1, 0, 5, 'ok', 3000);
             INSERT INTO human_checks (goal_id, criterion, checked, at) VALUES ('G-0001', 'C2', 1, 3000);",
        )
        .unwrap();
        drop(conn);

        let s = Store::open(&path).unwrap();
        let summary = s.summary("G-0001").unwrap();
        assert_eq!(summary.verified_pin.as_deref(), Some("p1"), "accepted as verified");
        assert_eq!((summary.progress.verified, summary.progress.human_done), (1, 1));
        let d = s.detail("G-0001").unwrap();
        let v = d.criteria[0].verified.as_ref().expect("the result");
        assert!(v.passed && !v.stale, "{v:?}");
        assert!(d.criteria[1].human_checked);
    }

    /// Migration 28 (F-092): a goal an older Tower (schema 27) verified for its contract version and left ready to
    /// accept. Its result and verified state carry no key of the verification inputs, so after the upgrade they
    /// count for none: it is verified again before accept. One that Tower accepted keeps its record.
    #[test]
    fn a_goal_verified_before_verification_inputs_is_verified_again_unless_accepted() {
        for (state, kept) in [("in_review", false), ("accepted", true)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("tower.db");
            v1_database(&path);
            let mut conn = Connection::open(&path).unwrap();
            migrate_to(&mut conn, 27);
            conn.execute(
                "UPDATE goals SET state = ?1, pause_reason = NULL, pin = 'p1', verified_pin = 'p1', verified_version = 1
                 WHERE id = 'G-0001'",
                [state],
            )
            .unwrap();
            conn.execute_batch(
                "INSERT INTO criterion_results
                    (goal_id, criterion, pin, passed, exit_code, duration_ms, output_tail, at, contract_version)
                 VALUES ('G-0001', 'C1', 'p1', 1, 0, 5, 'ok', 3000, 1);",
            )
            .unwrap();
            drop(conn);

            let s = Store::open(&path).unwrap();
            let version: usize = s.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
            assert_eq!(version, MIGRATIONS.len());
            let g = s.goal("G-0001").unwrap();
            assert_eq!(
                (g.verified_pin.as_deref(), g.verified_version, g.verified_inputs.as_deref()),
                (Some("p1"), Some(1), None)
            );
            assert_eq!(g.verified_now().is_some(), kept, "{state}");
            let summary = s.summary("G-0001").unwrap();
            assert_eq!(summary.verified_pin.is_some(), kept, "{state}");
            assert_eq!(summary.progress.verified, u32::from(kept), "{state}");
            let v = s.detail("G-0001").unwrap().criteria[0].verified.clone().expect("the result is still shown");
            assert_eq!((v.passed, v.stale), (true, !kept), "{state}");
        }
    }

    /// Migration 29: upgrading a schema-28 database with pre-existing `observations` rows preserves event logs and
    /// treats legacy observations as stale, marking them `superseded = 1` on any new snapshot or contract amendment.
    #[test]
    fn legacy_observations_upgrade_cleanly_and_become_superseded_on_snapshot_or_amendment() {
        for trigger in ["pinned", "contract_ratified"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("tower.db");
            v1_database(&path);
            let mut conn = Connection::open(&path).unwrap();
            migrate_to(&mut conn, 28);
            conn.execute_batch(
                "UPDATE goals SET state = 'in_review', pause_reason = NULL, pin = 'p1' WHERE id = 'G-0001';
                 INSERT INTO observations (goal_id, criterion, passed, at) VALUES ('G-0001', 'C1', 1, 3000);",
            )
            .unwrap();
            let events_before: i64 = conn.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0)).unwrap();
            drop(conn);

            let mut s = Store::open(&path).unwrap();
            let version: usize = s.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
            assert_eq!(version, MIGRATIONS.len());
            assert_eq!(s.trace("G-0001", None, 100).unwrap().len() as i64, events_before, "event log preserved");
            assert_eq!(s.summary("G-0001").unwrap().progress.observed, 0, "legacy row has no contract version");
            assert!(s.detail("G-0001").unwrap().criteria[0].observed.is_none());

            match trigger {
                "pinned" => {
                    s.append("G-0001", EventKind::Pinned { pin: "p2".into(), files: 1, additions: 1, deletions: 0 })
                        .unwrap();
                }
                "contract_ratified" => {
                    let mut c = s.goal("G-0001").unwrap().contract;
                    c.version = 2;
                    s.append("G-0001", EventKind::ContractRatified { contract: c }).unwrap();
                }
                _ => unreachable!(),
            }

            let superseded: i64 = s
                .conn
                .query_row(
                    "SELECT superseded FROM observations WHERE goal_id = 'G-0001' AND criterion = 'C1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(superseded, 1, "legacy row marked superseded after {trigger}");
            assert_eq!(s.summary("G-0001").unwrap().progress.observed, 0, "{trigger}");
            assert!(s.detail("G-0001").unwrap().criteria[0].observed.is_none(), "{trigger}");
        }
    }

    /// Migration 29: a pre-migration accepted (or integrated) goal with `verified_pin` set and `verified_version`
    /// unset still treats legacy unscoped observations as stale in both summary progress and detail, including after
    /// reopening the database.
    #[test]
    fn pre_migration_accepted_goal_keeps_legacy_observations_stale_across_reopen() {
        for state in ["accepted", "integrated"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("tower.db");
            v1_database(&path);
            let mut conn = Connection::open(&path).unwrap();
            migrate_to(&mut conn, 28);
            conn.execute_batch(&format!(
                "UPDATE goals SET state = '{state}', pause_reason = NULL, pin = 'p1', verified_pin = 'p1',
                    verified_version = NULL WHERE id = 'G-0001';
                 INSERT INTO criterion_results (goal_id, criterion, pin, passed, exit_code, duration_ms, output_tail, at)
                    VALUES ('G-0001', 'C1', 'p1', 1, 0, 10, 'ok', 2500);
                 INSERT INTO observations (goal_id, criterion, passed, at) VALUES ('G-0001', 'C1', 1, 3000);"
            ))
            .unwrap();
            drop(conn);

            let s = Store::open(&path).unwrap();
            assert_eq!(s.summary("G-0001").unwrap().progress.verified, 1, "{state} keeps historical verified seal");
            assert_eq!(s.summary("G-0001").unwrap().progress.observed, 0, "{state} legacy observation stays stale");
            assert!(s.detail("G-0001").unwrap().criteria[0].observed.is_none(), "{state}");
            drop(s);

            let reopened = Store::open(&path).unwrap();
            assert_eq!(reopened.summary("G-0001").unwrap().progress.verified, 1, "{state} reopened verified");
            assert_eq!(reopened.summary("G-0001").unwrap().progress.observed, 0, "{state} reopened observed");
            assert!(reopened.detail("G-0001").unwrap().criteria[0].observed.is_none(), "{state} reopened detail");
        }
    }

    #[test]
    fn a_database_from_a_newer_tower_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tower.db");
        Store::open(&path).unwrap();
        let newer = MIGRATIONS.len() as i64 + 1;
        Connection::open(&path).unwrap().pragma_update(None, "user_version", newer).unwrap();

        let err = Store::open(&path).unwrap_err();

        assert!(matches!(err, StoreError::NewerDatabase { .. }), "{err:?}");
        let version: i64 = Connection::open(&path).unwrap().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, newer, "left as the newer Tower wrote it");
        assert!(!dir.path().join("db-backups").exists(), "a database that is not migrated is not copied");
    }

    /// F-037: a database of every schema this Tower has had opens, with a copy of it as it was taken first.
    #[test]
    fn every_older_schema_opens_after_a_copy_is_taken() {
        for n in 1..MIGRATIONS.len() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("tower.db");
            v1_database(&path);
            migrate_to(&mut Connection::open(&path).unwrap(), n);

            let s = Store::open(&path).unwrap_or_else(|e| panic!("schema {n}: {e}"));

            assert_eq!(s.summaries().unwrap().len(), 1, "schema {n}");
            let copy = Connection::open(dir.path().join(format!("db-backups/pre-migrate-v{n}.db"))).unwrap();
            let version: usize = copy.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
            assert_eq!(version, n);
        }
    }
}
