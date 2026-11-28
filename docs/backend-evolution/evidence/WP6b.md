# WP6b — Merge-queue re-verify, one Tower per data folder, a copy before migrating, phone actions that finish

Branch `wp/6b-store-infra`, base `058de75`. Findings F-031 (DOM-07, RT-12, PST-04, DOC-04, RT-13), F-036 (PST-08),
F-037 (PST-09, CRIT-db-corruption), F-038 (RT-01, DOC-03). Design: ADR-245 (text below; recorded as ADR-245 in
`docs/15-decision-log.md`). One more defect was found while testing F-031 and fixed: a cancel sent while no command runs was lost
(tower-verify, section "Found along the way"; the integrator registers it).

## Commits

| Commit | Subject |
|---|---|
| `fd3e648` | fix: copy the database before migrating it and refuse a damaged one (F-037, with its red tests) |
| `88d8d5b` | test: red tests for the data-folder lock, phone actions and merge-queue re-verify |
| `807985d` | fix: one Tower per data folder, held by an OS lock for the life of the process (F-036) |
| `7bc213a` | test: expect_err in the data-folder test, as clippy asks |
| `5c6ee6e` | fix: a phone action runs to its end; the 15 s limit only bounds the reply (F-038) |
| `44b4dc1` | fix: a pause or an abandon drops the verification queued behind the one it cancels (RT-13) |
| `beac5ae` | fix: the merge queue verifies accepted work again and settles every entry it retests (F-031) |
| `084edc1` | docs: WP6b evidence for F-031, F-036, F-037 and F-038 |
| `29ba0a0` | fix: a cancel sent while no command runs is kept, so it stops the verification (found along the way) |
| `b10126c` | test: a re-verification a quit cut short still judges accepted work (F-031) |
| `bac1e7e` | fix: any verification that takes a queued goal out of acceptance takes it out of the queue (F-031) |
| `db63737` | test: the phone test waits for the retried run to be counted, not only for Running (F-038) |

This file was updated in a last `docs:` commit after the review round. No migration was added. No ts-exported event or view type
changed (`apps/desktop/src/gen` is unchanged). No frontend file changed. `Transition` (not ts-exported) gains
`AcceptanceCarried`. The phone endpoints `/api/answer` and `/api/pause` can now answer 202 (see F-038).

## How red was checked

All new tests use public APIs only (`Store::open`, `Supervisor::start`, `Paths`, the remote server over HTTP, the
merge-queue and lifecycle methods, `tower_verify::{run, Cancel}`) and the existing fake engine scenarios (`hold`,
`pass`). They compile against the base sources. Checker procedure (results below):

```sh
cd /Volumes/Remi/Tower/tower-wp6b
# The 12 changed non-test sources. Leave out crates/tower-store/src/backup.rs: it is new, so git would refuse the
# whole checkout for it; with the base lib.rs it is not declared, so it is not compiled.
git checkout 058de75 -- crates/tower-core/src/lifecycle.rs crates/tower-store/src/lib.rs \
  crates/tower-store/src/schema.rs crates/tower-supervisor/src/control.rs crates/tower-supervisor/src/inner.rs \
  crates/tower-supervisor/src/lib.rs crates/tower-supervisor/src/merge_queue.rs crates/tower-supervisor/src/paths.rs \
  crates/tower-supervisor/src/recovery.rs crates/tower-supervisor/src/remote.rs crates/tower-supervisor/src/verify/mod.rs \
  crates/tower-verify/src/lib.rs
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
cargo test -p tower-store --test backup
cargo test -p tower-supervisor --test infra
cargo test -p tower-verify --test cancel
git checkout HEAD -- <same files>
```

Result with base sources (run at the end, at `db63737`, all 12 files reverted at once):

```
cargo test -p tower-verify --test cancel
test a_cancel_sent_while_no_command_runs_is_kept ... FAILED
test a_cancel_while_a_command_runs_stops_it ... ok                 (control)
test a_cancel_after_a_command_ended_stops_the_next_one ... FAILED
    left: Exited(0)  right: Cancelled
test result: FAILED. 1 passed; 2 failed

cargo test -p tower-store --test backup
test a_migration_without_a_backup_does_not_run ... FAILED
test a_backup_is_taken_before_migrating ... FAILED
test an_up_to_date_database_opens_without_a_copy ... ok          (control)
test only_the_newest_copies_are_kept ... FAILED
test a_damaged_database_is_refused_and_left_unwritten ... FAILED
test result: FAILED. 1 passed; 4 failed

cargo test -p tower-supervisor --test infra
test a_goal_sent_back_leaves_the_queue_at_the_next_check ... FAILED
test a_queue_entry_a_quit_left_retesting_is_checked_again_at_start ... FAILED
    left: Some(Retesting)  right: Some(Ready)
test a_pause_drops_the_verification_queued_behind_the_one_it_cancels ... FAILED
    left: (Verifying, None)  right: (Paused, Some(Human))
test a_phone_answer_that_outlasts_its_reply_is_carried_out ... FAILED
test a_queued_goal_that_fails_again_is_paused_with_the_reason ... FAILED
test a_queued_goal_verified_again_is_ready_to_merge ... FAILED
test a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing ... FAILED
test a_tower_that_died_leaves_the_data_folder_free ... FAILED
test a_verification_asked_for_while_another_runs_runs_after_it ... ok   (control)
test the_data_folder_is_free_again_once_tower_has_quit ... ok     (control)
test a_queued_goal_whose_work_changed_goes_back_to_review ... FAILED
test a_re_verification_a_quit_cut_short_still_judges_accepted_work ... FAILED
test result: FAILED. 2 passed; 10 failed; finished in 173.77s
```

The unit tests added inside non-test source files (`lifecycle::tests::accepted_work_verified_again_comes_back_accepted_or_goes_to_review`,
`schema::tests::every_older_schema_opens_after_a_copy_is_taken`, `backup::tests::only_towers_own_copies_are_pruned`) are
reverted with their files, so they are not part of the red check; they guard the new code.

## F-037 — no copy before migrating, no integrity check (PST-09, CRIT-db-corruption)

**Red tests** (`crates/tower-store/tests/backup.rs`, fixture `tests/fixtures/schema_v1.sql` = `MIGRATIONS[0]`
frozen, so the test keeps describing a schema-1 database after later migrations change):

- `a_backup_is_taken_before_migrating`: a schema-1 database with one goal and three events; after `Store::open`,
  `db-backups/pre-migrate-v1.db` exists, is schema 1, has all 3 events, mode `0600` in a `0700` folder.
- `a_migration_without_a_backup_does_not_run`: `db-backups` is a file, so no copy can be made; `Store::open` must fail
  with a "backup" error and the database must stay at schema 1 with its 3 events.
- `only_the_newest_copies_are_kept`: four older copies (v20..v23) plus `notes.txt`; after the migration exactly the new
  copy and the two newest older ones remain, and `notes.txt` is untouched.
- `a_damaged_database_is_refused_and_left_unwritten`: 400 events of ~900 bytes, closed (WAL folded in); 64 bytes at the
  start of three late pages are overwritten with `0x55`; `Store::open` must fail with "damaged", the file bytes must be
  unchanged and no copy is made.
- Control: `an_up_to_date_database_opens_without_a_copy` (passes on base and after).
- Unit tests in `schema.rs`: the existing newer-database test now also asserts that no `db-backups` folder is made;
  new `every_older_schema_opens_after_a_copy_is_taken` opens a database at every schema 1..N-1 and checks the copy's
  `user_version`. `backup::tests::only_towers_own_copies_are_pruned` checks the name filter.

**Red output on base** (`cargo test -p tower-store --test backup`):

```
test a_migration_without_a_backup_does_not_run ... FAILED
test a_backup_is_taken_before_migrating ... FAILED
test an_up_to_date_database_opens_without_a_copy ... ok
test a_damaged_database_is_refused_and_left_unwritten ... FAILED
test only_the_newest_copies_are_kept ... FAILED
---- a_migration_without_a_backup_does_not_run ----
panicked at crates/tower-store/tests/backup.rs:107:32: no copy, no migration: Store { .. }
---- a_backup_is_taken_before_migrating ----
panicked at crates/tower-store/tests/backup.rs:88:5: a copy of the database as it was: []
---- a_damaged_database_is_refused_and_left_unwritten ----
panicked at crates/tower-store/tests/backup.rs:212:32: a damaged database is refused: Store { .. }
---- only_the_newest_copies_are_kept ----
  left: ["notes.txt", "pre-migrate-v20.db", "pre-migrate-v21.db", "pre-migrate-v22.db", "pre-migrate-v23.db"]
 right: ["notes.txt", "pre-migrate-v1.db", "pre-migrate-v22.db", "pre-migrate-v23.db"]
test result: FAILED. 1 passed; 4 failed
```

On base the damaged database opened and was written to (the next append goes into a log SQLite cannot read whole).

**Fix** (`crates/tower-store/src/backup.rs`, new; `lib.rs` `Store::open`; `schema.rs` `pending`):

- `Store::open` sets a 5 s busy timeout, then runs `PRAGMA quick_check(5)` before anything is written. Any result other
  than a single `ok`, or a `SQLITE_CORRUPT`/`SQLITE_NOTADB` failure while checking, is `StoreError::Damaged { path,
  detail }`: "the database … is damaged (…): Tower does not write to it. Quit Tower and restore a copy (db-backups next
  to it holds the copies taken before updates)". Nothing is written, no copy is taken.
- `schema::pending` says whether a migration will run (0 < `user_version` < number of migrations; a new database and
  one from a newer Tower are excluded). Only then `backup::before_migrating` runs: `db-backups/` (mode 0700) next to
  the database, `VACUUM INTO 'pre-migrate-v<N>.db.partial'`, chmod 0600, fsync, rename to `pre-migrate-v<N>.db`, fsync
  the folder. A leftover `.partial` from a crash is removed first. Any failure is `StoreError::Backup { dir, detail }`
  and the migration does not run (fail closed).
- Bounded: the newest 3 copies by modification time are kept (the one just written always among them); only files
  named `pre-migrate-v<digits>.db` are ever removed.
- `quick_check` rather than `integrity_check`: it reads every page of every table and index and checks the b-tree
  structure, without the index-to-table cross-check that makes `integrity_check` several times slower. It does not
  check `UNIQUE` constraints or that index entries match their rows.

**Green**: `cargo test -p tower-store --test backup` 5 passed; `cargo test -p tower-store` (whole crate, including
`schema::tests` and `backup::tests`) passed; see "Green runs".

**Measurement** (synthetic, 200 000 events of ~1 KB, 210 MB file, SQLite 3.51.2 via Python on this machine under the
load of six other compiling agents): `PRAGMA quick_check(5)` 0.61 s; `VACUUM INTO` 3.98 s. The check runs at every
start; the copy only when a migration is pending (once per schema upgrade).

## F-036 — no data-folder lock (PST-08)

**Red tests** (`crates/tower-supervisor/tests/infra.rs`):

- `a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing`: the first supervisor runs a goal (fake
  engine `hold`) and has a directory under `verify/<id>/` that a verification would be using; a second
  `Supervisor::start` on the same data folder must fail with "Another Tower", and afterwards the first goal is still
  Running with the same `run_no`, no "interrupted" note was recorded, and the checkout directory still exists.
- `a_tower_that_died_leaves_the_data_folder_free`: a child process (python3) takes `flock` on `tower.lock` and
  prints `locked`; `Supervisor::start` must be refused while it lives, and succeed once it was killed (OS releases the
  lock on death). The child is killed by a drop guard however the test ends.
- Control: `the_data_folder_is_free_again_once_tower_has_quit` (start, run, shutdown, start again, run again).

**Red output on base**:

```
---- a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing ----
panicked at crates/tower-supervisor/tests/infra.rs:160:28:
the second Tower must not start on a data folder in use
---- a_tower_that_died_leaves_the_data_folder_free ----
panicked at crates/tower-supervisor/tests/infra.rs:226:5:
refused while another process holds the folder
test the_data_folder_is_free_again_once_tower_has_quit ... ok
```

**Fix** (`paths.rs` `Paths::lock_file`/`Paths::lock`; `lib.rs` `Supervisor::start`/`shutdown`, `Error::InUse`;
`inner.rs` `data_lock`):

- `Supervisor::start` takes an exclusive `flock` (Rust std `File::try_lock`) on `<data folder>/tower.lock` (created
  0600) right after `paths.ensure()`, before the extension install, the leftover-process sweep, recovery or anything
  else that touches the folder. If another process holds it: `Error::InUse(root)`, "Another Tower is already using the
  data folder …: quit it first, or start this one with TOWER_HOME set to another folder".
- (Changed in review round 1, see below.) The locked file stays open for the life of the process, in a per-process
  registry (`paths::DataLock`): `shutdown` does not free the folder for another process, since what it is winding
  down may still write, and a Tower started later in the same process takes it over. `Supervisor::start` waits up to
  5 s for a folder another process holds (an update's restart) before refusing. A crash, a forced quit or a normal
  exit frees it because the kernel releases `flock` when the process ends. The descriptor is close-on-exec (std default), so agents, verifications and helpers
  Tower starts do not inherit it and cannot keep the folder locked after Tower dies.
- What the second process shows: the desktop app calls `Supervisor::start` inside Tauri's `setup`, whose error ends
  the existing start-up failure path (`.expect("failed to build Tower")`, the process exits with the message on
  stderr). No new UI string and no dialog were added.

**Green**: the three tests above pass (see "Green runs").

## F-038 — phone actions dropped by the 15 s timeout (RT-01, DOC-03)

**Red test** (`crates/tower-supervisor/tests/infra.rs`): `a_phone_answer_that_outlasts_its_reply_is_carried_out`.
The project's base branch is first set to a branch that does not exist, so the goal's start pauses with a
`PrepareFailed` card. Then the base branch is fixed and the setup command set to `sleep 20`; the card is answered
"retry" through the phone server (`POST /api/answer` on 127.0.0.1 with the token, `remote_local_network` on). The
reply must be 2xx and the retried start must reach a run (`run_no >= 1`).

**Red output on base** (the goal stays paused with its card closed, mode `Starting`, nothing under way):

```
---- a_phone_answer_that_outlasts_its_reply_is_carried_out ----
panicked at crates/tower-supervisor/tests/infra.rs:112:5:
goal never reached the expected state: GoalSummary {
    id: "G-0001", state: Paused, pause_reason: Some(PrepareFailed), mode: Starting, ..., run_no: 0, ...
```

**Fix** (`remote.rs` `carry_out`, `acted`): `/api/answer` and `/api/pause` spawn the action as its own task and wait
up to 15 s on the `JoinHandle` (a timeout on `&mut task` does not cancel it). Done in time: 200 `{"ok":true}` or the
action's error as before. Still running: 202 `{"ok":true,"pending":true}`; the page's `api()` treats any 2xx as
accepted, so the page is unchanged. When the late action ends, the phone pages are told again (SSE), and an error it
ends with is logged and reaches the desk as an error toast on the goal (the message is the action's own error text).
The two old 504 strings ("处理请求超时", "暂停请求超时") are no longer used and were removed.

**Green**: the test passes; the existing remote tests (`cargo test -p tower-supervisor --lib remote::`, 4) and the
flow phone tests pass (see "Green runs").

## F-031 — the merge queue's "verify again" never runs (DOM-07, RT-12, PST-04, DOC-04, RT-13)

**Red tests** (`crates/tower-supervisor/tests/infra.rs`; helper `accepted_and_queued` runs a goal to review with the
fake engine, accepts it and enqueues it, then `reverify_merge_queue_entry`):

- `a_queued_goal_verified_again_is_ready_to_merge`: the goal comes back Accepted, the entry is `ready`, the criteria
  ran again (one more `verify_started`, last `VerifyFinished { passed: true }`), no `engine_error`, the verified count
  is unchanged and nothing is in the inbox.
- `a_queued_goal_whose_work_changed_goes_back_to_review`: a file is added to the workspace before "verify again"; the
  goal must go to InReview (for a human to look at the change) and leave the queue, without an `engine_error`.
- `a_queued_goal_that_fails_again_is_paused_with_the_reason`: the file the criterion tests is removed; the goal must
  pause (`VerifyFailedLimit`), not be reworked by the agent (`run_no` unchanged), leave the queue, and its card must
  name the failing criterion (`C1`); no `engine_error`.
- `a_queue_entry_a_quit_left_retesting_is_checked_again_at_start`: an entry left `retesting` in the database by a quit
  is settled at the next start (`ready`, goal still Accepted; since review round 1 it also requires the
  re-verification to have run again). Added with the fix; shown red by putting the base
  `recovery.rs` back alone: `left: Some(Retesting)`, `right: Some(Ready)`.
- `a_goal_sent_back_leaves_the_queue_at_the_next_check`: a queued goal sent back (`request_changes`) that reaches
  review again is dropped from the queue by the next `check_merge_queue`.
- `a_re_verification_a_quit_cut_short_still_judges_accepted_work` (review round): quit while "verify again" runs
  (criterion `sleep 5; test -f done.txt`), remove `done.txt`, start again; the resumed verification must still judge
  accepted work: Paused (`VerifyFailedLimit`), `run_no` unchanged, out of the queue. With the read-back of
  `of_accepted_work` disabled (`Verifying => false`) it fails with `left: (Running, None)` (automatic rework). Before
  the lost-cancel fix below it passed for the wrong reason: the verification the quit had cancelled was not really
  cancelled and settled the goal itself.
- RT-13: `a_pause_drops_the_verification_queued_behind_the_one_it_cancels`: criterion `sleep 6; test -f done.txt`;
  while the first verification runs, "verify again" queues a second; a pause must leave the goal Paused (Human) and no
  `verify_started` may follow. Control: `a_verification_asked_for_while_another_runs_runs_after_it` (without a pause,
  the queued one still runs and the goal is verified).

**Red output on base** (`cargo test -p tower-supervisor --test infra`, 8 tests at commit `88d8d5b`):

```
---- a_queued_goal_verified_again_is_ready_to_merge ----
panicked at crates/tower-supervisor/tests/infra.rs:319:5:
still retesting: Some(MergeQueueEntry { goal_id: "G-0001", ..., status: Retesting, ... })
  trace: EngineError { message: "Verification could not finish: transition VerifyStarted is not allowed from Accepted" }
         EngineError { message: "Tower internal error: transition Pause { reason: VerifyEnvError } is not allowed from Accepted" }
---- a_queued_goal_whose_work_changed_goes_back_to_review ----   (same: still retesting, same two engine errors)
---- a_queued_goal_that_fails_again_is_paused_with_the_reason ---- (same: still retesting, same two engine errors)
---- a_pause_drops_the_verification_queued_behind_the_one_it_cancels ----
panicked at crates/tower-supervisor/tests/infra.rs:408:5:
  [... BaselineResult { criterion: "C1", ... }, ModeChanged { mode: Verifying }, Pinned { ... },
   StateChanged { from: Paused, to: Verifying }, VerifyStarted { ... }]
  left: (Verifying, None)
 right: (Paused, Some(Human))
test result: FAILED. 1 passed; 7 failed   (the 7 include the F-036 and F-038 tests above)
```

**Fix** (design in ADR-245 below):

- `tower_core::lifecycle`: new edges `Accepted --VerifyStarted--> Verifying` and
  `Verifying --AcceptanceCarried--> Accepted` (new `Transition::AcceptanceCarried`). Unit test
  `accepted_work_verified_again_comes_back_accepted_or_goes_to_review` also asserts that `AcceptanceCarried` is refused
  from every other state and that `Accept` is still refused from Verifying.
- `verify/mod.rs` (replaced in review round 1 by `Store::accepted_work`, see there): `of_accepted_work` says whether
  this verification judges accepted work (state Accepted, or
  Verifying entered from Accepted according to the last `state_changed` event, so it survives a restart). The accepted
  snapshot is `verified_pin` when `verified_version` equals the current contract version (ADR-242). Outcomes:
  - passed on the very accepted snapshot (same pin, same contract version) → `AcceptanceCarried` → Accepted, no review
    card;
  - passed on anything else (the work changed) → `VerifyPassed` → InReview with the usual review card;
  - failed → never handed back to the agent automatically (`can_rework` is false for accepted work); pauses with
    `VerifyFailedLimit` and the existing verify-failed card that lists the failing criteria;
  - environment error, sentinel hit, cancel: as for any goal (pause with its reason);
  - could not begin at all (the error happens before `VerifyStarted`): the goal stays Accepted (it has no pause), and
    the error is recorded (`EngineError`) and shown as an error toast with the existing "Verification could not
    finish: …" text, instead of a second refused transition.
- `merge_queue.rs`:
  - `after_verification` runs at the end of every verification task (passed, failed, cancelled or unable to start).
    Goal in review or paused → its entry, whatever its status, leaves the queue (the only path found that verifies a
    queued goal is "verify again" itself, so for other statuses this is a guard, commit `bac1e7e`); goal Accepted (or
    Integrated/Archived) and the entry `retesting` → a fresh `git merge-tree` check sets `ready`/`conflict`/`merged`,
    and if that check fails the entry goes back to `queued` (never left `retesting`); still Verifying (another
    verification began) → left to that one.
  - `check` (behind `check_merge_queue`): an entry whose goal is no longer Accepted (and not Integrated/Archived or
    being verified) is removed; one being verified keeps `retesting`.
  - `reverify_merge_queue_entry` refuses a goal that is not Accepted, with the existing message "现在不能重新验证" /
    "This goal cannot be verified again right now" (already used by `goal_contract.rs`).
- `recovery.rs`: at start-up, after verifications are respawned, entries still `retesting` are settled by
  `after_verification` (an entry whose goal is Verifying is settled by its respawned verification). Changed in review
  round 1: an entry whose goal is still Accepted gets the re-verification you asked for again.
- RT-13 (`verify::cancel`, `control.rs`, `lib.rs::stop_verification`): pause, abandon and stopping a verification now
  remove the `verify_again` request queued behind the cancelled one, so a paused goal is not verified (and moved to
  review) after the pause.

**Green**: all infra tests pass (12); `cargo test -p tower-core` (lifecycle), `cargo test -p tower-supervisor --lib
verify::` (44) and the flow tests pass (see "Green runs").

## Found along the way — a cancel sent while no command runs was lost (tower-verify)

Not in the WP's finding list; found while testing F-031's restart path. The integrator should register it (suggested
title: "verification cancel lost between commands"; related to RT-13 and F-031).

`tower_verify::Cancel::cancel` called `watch::Sender::send(true)`. Tokio's `send` fails, and does not store the value,
when no receiver exists, and the only receiver is the one `run` subscribes while a command runs. So a pause, an
abandon, a quit or `stop_verification` that came while the verification was checking out, pinning, or between two
commands was lost: `is_cancelled()` stayed false, the next command ran, and the verification went on to record its
result and try its transition on a goal that had left it (for a paused goal that transition is refused and ends as an
engine error; in a quit during "verify again", the cut-off verification settled the goal itself). A cancel between
`run`'s own `is_cancelled` check and its `subscribe` was lost the same way.

**Red tests** (`crates/tower-verify/tests/cancel.rs`): `a_cancel_sent_while_no_command_runs_is_kept`,
`a_cancel_after_a_command_ended_stops_the_next_one`; control `a_cancel_while_a_command_runs_stops_it` (also checks
that a signal never cancelled runs its commands).

**Red output on base** (`cargo test -p tower-verify --test cancel`; `crates/tower-verify/src/lib.rs` was unchanged from
base when it ran):

```
test a_cancel_sent_while_no_command_runs_is_kept ... FAILED
test a_cancel_while_a_command_runs_stops_it ... ok
test a_cancel_after_a_command_ended_stops_the_next_one ... FAILED
panicked at crates/tower-verify/tests/cancel.rs:19:5:   (assert!(cancel.is_cancelled()))
panicked at crates/tower-verify/tests/cancel.rs:36:5:
  left: Exited(0)      (`sleep 10` ran to its end)
 right: Cancelled
test result: FAILED. 1 passed; 2 failed; finished in 10.06s
```

**Fix** (`crates/tower-verify/src/lib.rs`): `cancel` uses `send_replace(true)`, which always stores the value; `run`
checks the current value (`borrow_and_update`) before waiting for a change, so a cancel from before the command
started stops it at once. A cancel during a command behaves as before; a channel whose sender is gone still counts as
cancelled, as before.

**Green**: `cargo test -p tower-verify --test cancel` 3 passed; the tower-verify and tower-supervisor suites (see
"Green runs").

## ADR-245 合并队列的“重新验证”对已验收的工作重新运行验收标准：通过且快照与合同版本未变则验收延续，否则交回评审或暂停并移出队列 — Accepted（后端演进 WP6b；实现 `docs/03` I2 的验收延续）

背景：合并队列里的 Goal 都处于 `accepted`。“重新验证”把条目标为 `retesting` 后启动验证，但生命周期没有
`accepted → verifying` 这条边：验证在第一次状态转换时失败，错误路径又试图把已验收的 Goal 暂停（同样被拒），记录里
多出两条引擎错误和一个“内部错误”提示，条目永远停在 `retesting`（F-031，审计 DOM-07/RT-12/PST-04/DOC-04）。
`docs/03` 的状态表和 I2 已经写了这条路（`accepted → verifying`，通过且其余不变时“验收延续”回到 `accepted`，否则停在
`in_review`），但实现从未有过。另外，暂停只取消正在运行的验证，排在它后面的“再验证一次”请求仍会在暂停之后启动，
把暂停中的 Goal 送进评审（RT-13）。

决定：
- 生命周期增加两条边：`accepted --VerifyStarted--> verifying`，`verifying --AcceptanceCarried--> accepted`。
  `AcceptanceCarried` 只由“对已验收工作的验证”使用；`accept` 仍然只能由人从 `in_review` 做出。
- 一次验证是否在判断已验收的工作，从事件日志读出（`Store::accepted_work`，不新增字段）：人最近一次验收
  （`in_review → accepted`）之后，Agent 没有再拿到这份工作，即没有新的运行开始，Goal 也没有回到 `running`。所以不论
  这次验证由谁发起（合并队列的“重新验证”，暂停卡片上的“重新验证”“继续”“联网安装”，退出后重启时接着验证），也不论
  中间是否经过暂停，都按已验收的工作判断；人把工作交回 Agent（要求修改、再返工一次、在其他暂停上“继续”）之后才不再是。
- 验收延续的判据：本次验证通过，且快照 pin 与合同版本都等于人验收时所依据的那次验证（事件日志里验收之前最后一次
  `VerifyFinished`）的 pin 与合同版本，而不取 `verified_pin`（重新验证自己会改写它，崩溃在记录与转换之间时会把变化后的
  快照当成已验收的）；通过之后、转回 `accepted` 之前再读一次记录，合同在验证期间没有被修订、这次通过的 pin 对现行合同
  仍是已验证的（`verified_pin`/`verified_version`，ADR-242），才延续；且没有任何让普通验证暂停的条件（哨兵、环境问题）。这比 I2 的“已批准单元
  contentHash 不变且无新增 hunk”更严：整个快照不变才延续；任何变化都交给人看。快照与验收时相同，所以封存分支已经
  指向同一快照，不需要重写分支。
- 其余去向：通过但工作变了 → `in_review`（普通评审卡片）；失败 → 暂停（`verify_failed_limit`，卡片列出失败的标准），
  **不**自动返工：已验收的工作由人决定是否交回 Agent；环境问题、哨兵 → 与任何 Goal 相同的暂停；验证根本没能开始 →
  Goal 留在 `accepted`，记录引擎错误并给出错误提示，不再尝试一次被拒绝的转换。
- 队列只放已验收的工作：每次验证结束时按 Goal 的去向结算它的条目：进入评审或暂停 → 不论条目是什么状态都移出队列，
  再次验收后由人重新加入（排在队尾：没有记录它曾在队列中的位置，不自动恢复）；回到 `accepted` 的 `retesting` 条目 →
  立即用 `git merge-tree` 重新判断（`ready`/`conflict`），判断失败则回到 `queued`。队列检查移除已离开 `accepted` 的
  条目，不改动正在重新验证的条目（Goal 在 `verifying`，或仍在 `accepted` 但已登记了这次验证）；对非 `accepted` 的 Goal
  拒绝“重新验证”；启动时，上次退出留下的 `retesting` 条目若 Goal 仍是 `accepted`，就重新运行人要求的那次验证（结束时
  结算条目），否则按 Goal 的去向结算。`ready` 仍然只是 git 对能否干净合并的判断，不是验证结论。
- 暂停、放弃、停止验证同时丢弃排在后面的“再验证一次”请求（RT-13）；Tower 退出时同样丢弃（下次启动时再验证需要
  验证的 Goal）；取消信号一经发出就保留，不论当时有没有命令在运行
  （否则在两条命令之间到达的暂停或退出会丢失，被取消的验证照样记下结论）。
- 一次验证是否在判断已验收的工作，在 Tower 重启后从事件日志读回，所以退出时被打断的“重新验证”在下次启动时仍按本 ADR
  的规则收尾。

备选：
- 不改变 Goal 状态的“旁路验证”（Goal 一直是 `accepted`，结论只写在队列条目上）。落选：结论要能阻止合并并说明原因，
  就必须有新的条目状态和界面文案（UI 预算不允许），而且会出现“已验收、但最近一次验证失败”的 Goal，验收不再表示
  “人看过并且验证在这个快照上通过”；`docs/03` 也已经把这条路定义为状态变化。
- 重新验证后一律回到 `in_review`，由人再验收一次。落选：快照和合同都没变时，再要人点一次验收只是重复劳动，
  也与 I2 的验收延续相悖；同一快照上的通过没有新信息需要人看。
- 失败时按普通规则自动返工。落选：人已经验收的工作被 Agent 自动改动，等于绕过了人的决定；改为暂停并列出失败的
  标准，由人选择交回、修订或放弃。
- 由 Goal 当前状态判断是否在验证已验收的工作（`accepted`，或从 `accepted` 进入的 `verifying`）。落选：重新验证一旦因
  环境问题暂停，人从卡片再验证一次时 Goal 已是 `paused`，失败就按普通规则自动返工（评审第一轮发现）；“是否交回过 Agent”
  只能从验收之后的记录得出。

后果：
- 重新验证失败的已验收 Goal 不会被合并，它离开队列并以暂停卡片说明哪些标准失败。卡片沿用 `verify_failed_limit` 的
  文案（“没有剩余的返工次数”一类措辞对这种情况不完全贴切；新增原因需要界面文案，留待以后）。
- 快照有任何变化（包括与已批准单元无关的文件）都回到评审；比 I2 的按单元判据更保守，人可能多看一次。
- 重新验证只针对 Goal 自己的快照，不验证“base 最新提交 + 队列前序条目 + 本条目”的合并结果；base 前进时也不会自动
  重新验证。这两点留待合并队列的后续工作。
- 在重新验证期间暂停再继续，按现有“继续”语义会启动 Agent（不是回到 `accepted`）；这是人把工作交回 Agent，之后的
  验证按普通规则。重新验证因环境问题暂停后，从卡片“重新验证”“继续”“联网安装”再验证，仍按已验收的工作判断：通过且
  快照、合同未变则回到 `accepted`（但它已离开队列，需要人重新加入），失败则暂停，不自动返工。
- 已在队列中的 Goal 被交回、暂停或回到评审时离开队列，再次验收后要由人重新加入，排在队尾。基线（058de75）里这样的条目
  留在队列中，并且可能在 Goal 未验收时被判为 `ready`；现在不再出现，但条目的位置不保留。
- 验收前被人放行过的哨兵命中，在重新验证时会再次命中并暂停（放行不随验收延续）；Goal 因此离开验收与队列，由人再决定。

## Green runs

`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`, with six other agents compiling on the machine (load average 40 to 124).

Run 1, HEAD `beac5ae`: `cargo test -p tower-core -p tower-store -p tower-supervisor`. Every binary passed. Run 2,
HEAD `bac1e7e` (after the cancel fix): `cargo test --no-fail-fast -p tower-verify -p tower-supervisor`. Then `infra` and
the redact tests again (see below).

| Crate | Binary | Run 1 (`beac5ae`) | Run 2 (`bac1e7e`) |
|---|---|---|---|
| tower-core | unit | 141 passed | (not touched since) |
| tower-core | cargo_test_settings, piped_criteria, sentinel_corpus, test_files_by_convention | 2, 1, 4, 2 passed | |
| tower-store | unit | 41 passed | (not touched since) |
| tower-store | backup (new) | 5 passed | |
| tower-store | evidence_scope, perf, wal_and_ops | 7, 2, 2 passed | |
| tower-verify | unit | | 14 passed, 2 failed: the redact timing tests (F-027), see below |
| tower-verify | cancel (new) | | 3 passed |
| tower-supervisor | unit | 191 passed | 191 passed |
| tower-supervisor | adversarial | 8 passed, 1 ignored (pre-existing `#[ignore]`) | same |
| tower-supervisor | demo, evidence, evidence_scope, flow, identity | 1, 62, 10, 50, 12 passed | same |
| tower-supervisor | infra (new) | 11 passed | 11 passed, 1 failed (phone test race, below) |
| tower-supervisor | isolation, loopback_protocols, real_pi | 21, 1, 2 passed | same |
| tower-supervisor | perf_verify | 0 passed, 1 ignored (pre-existing) | same |

- **Phone test race** (run 2): `a_phone_answer_that_outlasts_its_reply_is_carried_out` waited for the goal to leave
  its pause and then asserted `run_no >= 1`. Under load it read the goal between the `Running` transition and the
  `RunStarted` write (state Running, run 0). This was the test's own race, not the product: the start went on to its
  end. Commit `db63737` waits for both. `cargo test -p tower-supervisor --test infra` at `db63737`: 12 passed. On base
  sources it still fails at the same wait (checker run above).
- **Redact timing tests** (`redact::tests::unclosed_private_keys_are_read_in_one_pass`,
  `a_url_full_of_ats_is_read_in_one_pass`, 2 s wall-clock limits in a debug build, finding F-027). `redact.rs` is
  unchanged from base (`git diff 058de75 -- crates/tower-verify/src/redact.rs` is empty) and the cancel change does not
  reach it. Rerun alone: `a_url_full_of_ats…` passed (1.76 s). `unclosed_private_keys…` took 6.03 s, 3.77 s and 2.51 s
  as the load average fell from 124 to 43. At load average ~30 it passed alone three times in a row (1.83 s, 1.45 s, 1.52 s). In a whole `cargo test -p tower-verify` run at the same load (three test threads, next to the other redact timing tests) it failed once more, and the other 15 lib tests passed. This is F-027's timing flake, not this branch.
- `apps/desktop/src/gen` is unchanged after both runs (`git status` clean).
- Also run: the e2e fixture dump (`make_demo_repo.sh`, then `seed_demo` and `dump_views` as two processes on one
  `TOWER_HOME`, as `tools/e2e.sh` does) printed "4 goals → … (premises hold)". The lock does not get in the way of the
  sequential seed-then-dump.

## Gates

- `cargo fmt --all --check`: clean.
- `cargo clippy -p tower-core -p tower-store -p tower-verify -p tower-supervisor --all-targets -- -D warnings`: no issues.
- `tools/line-limit.sh`: passes (largest touched file `verify/mod.rs`; `merge_queue.rs` 156 lines; `backup.rs` 105).
- `node tools/security-tests.mjs`: "all 118 tests SECURITY.md names exist and CI runs them" (current table); with the
  three rows below appended to a temporary copy: "all 129 tests SECURITY.md names exist and CI runs them".
- No ts-rs type changed, so `pnpm --dir apps/desktop check` was not needed; no frontend file changed.

## SECURITY.md rows to add

| Property | Test |
|---|---|
| One Tower per data folder: a second process on a folder in use is refused before it touches anything (it does not stop the first one's agents, remove its checkouts or recover its goals), a Tower that has quit keeps the folder until its process ends, and a Tower that died leaves the folder free | infra (`tests/infra.rs`) `a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing`, `a_tower_that_has_quit_keeps_its_folder_until_its_process_ends`, `a_tower_that_died_leaves_the_data_folder_free` |
| The event log is never migrated without a copy and never written when damaged: a copy is taken before any pending migration (no copy, no migration), and a database `quick_check` finds damaged is refused and left as it was | store (`crates/tower-store/tests/backup.rs`) `a_backup_is_taken_before_migrating`, `a_migration_without_a_backup_does_not_run`, `a_damaged_database_is_refused_and_left_unwritten` |
| Accepted work verified again is merged only if it passes again: a failure pauses it with the failing criteria and takes it out of the merge queue, changed work (or a contract amended meanwhile) goes back to review, and until you hand it back it is never given to the agent on Tower's own, also when verified again from the card of a pause | infra (`tests/infra.rs`) `a_queued_goal_that_fails_again_is_paused_with_the_reason`, `a_queued_goal_whose_work_changed_goes_back_to_review`, `a_queued_goal_verified_again_is_ready_to_merge`, `accepted_work_verified_again_from_a_pause_is_never_reworked_on_towers_own`, `an_amendment_while_accepted_work_is_verified_again_sends_it_to_review` |

The third row is a human-control property; the integrator may keep it in docs/17 only. Checked with a temporary copy
of SECURITY.md with exactly these rows appended (see "Review round 1", gates): all names found. Row 3 was reworded in
review round 1: as first proposed it claimed "never handed back to the agent on Tower's own", which did not hold for a
re-verification verified again from a pause card until `4d42fef`.

## CHANGELOG `[Unreleased]` lines

Under `### Fixed`:

- "Verify again" in the merge queue now works: the criteria run again on the accepted work; if they pass on the very
  snapshot you accepted (and the contract was not amended meanwhile) the goal stays accepted and the queue says whether
  it merges cleanly; if the work changed it goes back to review, and if a criterion fails it is paused with the
  failing criteria and leaves the queue. Accepted work is never handed to the agent on Tower's own, also when it is
  verified again from a pause card. The goal no longer gets an internal error, its queue entry is settled when the
  verification ends (the Operations list shows the new status once reopened), and a "verify again" that quitting
  interrupted runs at the next start.
- Pausing or abandoning a goal while a second verification was waiting behind the running one no longer lets that
  second verification start after the pause.
- A pause, an abandon or quitting Tower now always stops a running verification; one that came between two commands
  (during the checkout, or between two criteria) used to be missed, and the verification went on to record a result.
  Quitting also no longer lets a verification that was waiting behind another one start.
- A pause or an answer sent from the phone that takes longer than 15 seconds now finishes: the phone hears that it is
  under way instead of a timeout, and the goal is no longer left half-paused or half-started.

Under `### Changed`:

- A goal in the merge queue that is sent back, paused or goes back to review leaves the queue (it used to stay, and
  could show as ready to merge while it was not accepted); add it again once you accept it again.

Under `### Added` (or `### Changed`):

- Only one Tower can use a data folder at a time; a second one (for example a development build beside the installed
  app) stops at start-up with a message instead of interfering with the first one's goals. A Tower that is still
  closing keeps the folder until it has exited, and one started meanwhile (an update's restart) waits a few seconds
  for it.
- Before an update migrates the database, Tower keeps a copy in `db-backups` next to it (the last three are kept), and
  it refuses to open a damaged database instead of writing to it.

## What docs/17 and README must say differently

- **docs/17 code map** (`crates/tower-store` line): add "打开时 `quick_check`、迁移前 `VACUUM INTO` 备份到
  `db-backups/`（`backup.rs`）". `crates/tower-supervisor`: the merge queue's "重新验证" and `paths.rs` 的数据目录锁.
- **docs/17, after the paragraph on quitting (line 67)**: "同一个数据目录同一时间只能由一个 Tower 使用：启动时对
  `tower.lock` 取操作系统的排他锁（`flock`），一直持有到进程结束（包括崩溃、强制结束），由系统释放；退出（shutdown）
  之后、进程结束之前仍然占用，因为收尾中的工作还可能写入；启动时若目录被另一个正在结束的进程占用，最多等 5 秒；第二个
  Tower 在碰任何东西之前就以错误退出。退出时被打断的验证，排在它们后面的验证请求不会再启动。数据库每次打开先做 `PRAGMA quick_check`，发现损坏就拒绝打开、不写入；有待执行的迁移时先把数据库
  复制到 `db-backups/pre-migrate-v<N>.db`（只保留最新三份），复制失败就不迁移。"
- **docs/17, the merge-queue mention (line 100 note) or a new line in §17.3**: "合并队列的“重新验证”对已验收的工作重新
  运行验收标准：在验收时的同一快照、同一合同版本上通过（且验证期间合同未被修订），验收延续、条目按 git 判断为可合并或
  冲突；工作有变化则回到评审；失败则暂停并列出失败的标准，不自动返工；后两种情况都移出队列，再次验收后由人重新加入。
  人把工作交回 Agent 之前，任何一次验证（包括从暂停卡片再验证、重启后接着验证）都按已验收的工作判断。退出时被打断的
  “重新验证”在下次启动时重新运行（ADR-245）。"
- **docs/17, the phone page line (line 35)**: "手机上的操作作为独立任务执行到底；回复最多等 15 秒，超时则回答“已受理、
  进行中”（202），操作结束后页面会收到更新，失败会在桌面上提示。"
- **README / README.zh-CN**: if the features list mentions the merge queue or the phone page, the sentences above in
  short form; otherwise add to the data/privacy section: "Tower keeps a copy of its database before each update that
  migrates it (`db-backups/`, last three) and refuses to open a damaged one; only one Tower can use a data folder at a
  time (`TOWER_HOME` picks another)." / "数据库升级迁移前 Tower 会先复制一份（`db-backups/`，保留最新三份），损坏的数据库
  不会被打开；同一数据目录同一时间只能运行一个 Tower（用 `TOWER_HOME` 指定另一个目录）。"
- **docs/03 I2 / §3.2 `accepted` row**: the implemented carry-over criterion is "same snapshot pin and contract version"
  (stricter than the per-unit contentHash criterion written there), and failure on accepted work never reworks
  automatically. The integrator may note this under ADR-245 rather than edit docs/03.

## Known limitations

- The second Tower's refusal and the damaged/backup errors use the existing start-up failure path: the process exits
  with the error text on stderr (Tauri `setup` error), with no dialog. The texts are English only (Rust `thiserror`
  messages, not `tr!`), because a dialog or localized text would add UI strings.
- `quick_check` adds start-up time proportional to the database size (0.61 s for a 210 MB synthetic database here; a
  typical database is far smaller). It does not check `UNIQUE` constraints or index-to-row agreement
  (`integrity_check` does, at several times the cost).
- Copies are taken only before migrations; the daily or periodic backup (`docs/06` §6.6.3) is not implemented. A copy
  of a database that is already logically wrong (but structurally sound) is still taken.
- The lock covers Tower processes using the same data folder. Tools that open `tower.db` directly (sqlite3 CLI) are
  not stopped by it; `flock` is advisory.
- "Verify again" verifies the goal's own snapshot, not the merge result on the current base with the queue entries
  before it, and moving the base does not re-verify automatically (deferred, see below).
- A failure on accepted work pauses with `VerifyFailedLimit`, so the card reads "Verification failed, no reworks
  left" with the note "C1 failed after 0 reworks": the failing criteria are right, the wording about reworks is not
  exact for accepted work (a new pause reason would need UI strings).
- A pause during a re-verification followed by "continue" starts the agent (existing resume semantics), it does not
  return the goal to Accepted: that hands the work back to the agent, and later verifications are ordinary ones. A
  re-verification paused for an environment problem and verified again from its card is still judged as accepted
  work; if it passes unchanged the goal returns to Accepted but is no longer in the queue (add it again).
- A queued goal that leaves acceptance (sent back, paused, back in review) leaves the queue and loses its place; it is
  added again by hand, at the back. On 058de75 such an entry stayed and could be called ready while not accepted.
  Keeping the place would need a record that the goal was queued (a new table column or event), left for later.
- The Operations panel fetches the queue when it opens and after its own actions, so after "verify again" it shows
  `retesting` until it is reopened (unchanged frontend; the goal's own view is refreshed through `emit_goal_now`).
  The stored entry is settled; only the open list is stale. Refreshing it on goal updates is a frontend change left
  for a WP that may touch the UI budget.
- A sentinel hit you overrode before accepting is found again by "verify again" and pauses the goal (`SentinelHigh`):
  the override is not carried over with the acceptance, so the goal leaves acceptance and the queue, and you decide
  again.
- `after_verification` removes the entry of a queued goal that any verification leaves out of acceptance. The only
  path found that verifies a queued goal is "verify again" (`retry_verify` refuses Accepted goals; resume and card
  answers act on paused goals), so the non-`retesting` branch has no test; it is a guard.
- A phone action still running after its reply is not limited in number by `MAX_CONCURRENT_REQUESTS` (the request task
  ends; the action task goes on). Each is a real pause or answer the human sent, so this is bounded by what the phone
  page can send.
- A phone action (or a desk command) still running when Tower quits runs on until the process exits, and the data
  folder stays held while it may write. If it starts a verification or an agent run after the quit (an answer that
  lands in that moment), that is not stopped by this WP; the process exit cuts it off and the next start recovers it
  as it recovers a crash (the same held for a desk command in flight at quit before this WP). A global "quit" flag that
  refuses every later start was tried and dropped: an answer arriving in that moment would close its card and then do
  nothing, leaving the goal paused without a card.
- Within one process, a Tower started after another has quit takes the folder over at once (tests, a restart in
  place); the app never does this, as it keeps its one Tower until the process ends. A Tower started while another
  in the same process has not quit is refused after the 5 s wait, as one in another process is.

## Deferred

- Verifying the combined tree (base tip + queue prefix + entry) and re-verifying on base moves: needs the merge-queue
  replay of `docs/03` I2 (M2) and is a feature, not this fix.
- A dedicated pause reason (and card text) for "accepted work failed re-verification": needs UI strings; the UI JS
  budget has 175 bytes left.
- A dialog for "another Tower is using this folder" / "the database is damaged": needs UI strings or a native dialog
  path in the desktop crate.
- Periodic backups (`docs/06` §6.6.3).

## For the integrator

- **ADR number**: the text above uses ADR-245. If another WP of this batch takes 245, renumber here and in the code
  comments that cite it: `crates/tower-core/src/lifecycle.rs` (`AcceptanceCarried` doc),
  `crates/tower-supervisor/src/verify/mod.rs` (`passed` doc and the comment in `verify`),
  `crates/tower-supervisor/src/merge_queue.rs` (module doc), `crates/tower-store/src/events.rs` (`accepted_work` doc)
  and `crates/tower-supervisor/tests/infra.rs` (one test doc).
- **No migration** added. If another WP appends a migration, nothing here changes: `schema::pending` uses
  `MIGRATIONS.len()`, and `every_older_schema_opens_after_a_copy_is_taken` covers the new one automatically.
- **Public API additions** (all additive): `tower_supervisor::Error::InUse(PathBuf)`; `Paths::lock_file`,
  `Paths::lock` (returns `Option<paths::DataLock>`, with `DataLock::quit`); `tower_store::StoreError::{Damaged,
  Backup}`; `tower_store::AcceptedWork` and `Store::accepted_work`; `tower_core::lifecycle::Transition::AcceptanceCarried`
  (not ts-exported). Crate-internal: `schema::pending`, the `backup` module. No ts-rs type
  changed; `apps/desktop/src/gen` is unchanged after `cargo test`; no frontend file changed; UI JS budget untouched.
- **Strings**: no `tr!` string added. Reused: "现在不能重新验证" / "This goal cannot be verified again right now"
  (`goal_contract.rs`), "验证没能完成：{e}" / "Verification could not finish: {e}" (now also as a toast). Removed: the two
  504 timeout strings in `remote.rs`. New English-only error texts: `Error::InUse`, `StoreError::Damaged`,
  `StoreError::Backup`.
- **Phone protocol**: `/api/answer` and `/api/pause` can now answer 202 `{"ok":true,"pending":true}`; they no longer
  answer 504. `remote.html` already treats 2xx as success; nothing else calls these endpoints.
- **New defect to register**: the lost cancel in `tower_verify::Cancel` (section "Found along the way"), fixed here
  in `crates/tower-verify/src/lib.rs` with `crates/tower-verify/tests/cancel.rs`.
- **Merge with other WPs**: `verify/mod.rs` (start's error arm, `verify` outcome arms), `control.rs` (pause/abandon),
  `merge_queue.rs`, `recovery.rs` and `tower-verify/src/lib.rs` (`Cancel`, `run`'s cancel arm) were touched. If another WP changes how verification failures pause or rework,
  keep `!reverify` in `can_rework` and the `passed()` helper for both pass paths.
- **SECURITY.md**: three rows above; `node tools/security-tests.mjs` passes on this branch with the current table (no
  test it names was renamed, moved or removed).
- **Test time**: `tests/infra.rs` (20 tests) takes about 1.5 minutes with three test threads (real git, fake engine, a
  20 s setup in the phone test, 20 s criteria that a pause or a quit cuts short, quit-and-restart tests, and two 5 s
  waits of a refused second Tower); `tower-verify/tests/cancel.rs` about 1 s.
- **`Store::open` and `quick_check`**: `Store::open` is called once per start (`Supervisor::start`); the read pool
  opens its connections with `ReadStore::open`, which does not check, so the check runs once per start.

## Review round 1

An independent review (round 1) returned "fail" with one major and six minor issues, plus two lists. Each was checked
against the code before acting. Red runs are on `ac9c4e9` (the branch before this round) with the new tests of
`a79d6db`: `cargo test -p tower-supervisor --test infra`, "11 passed; 9 failed" (output trimmed below). Fix commits:
`4d42fef`, `730b99e`, `5fa66e5`, `3685b35`; this evidence in the docs commit after them.

### Issue 1 (major): accepted work was auto-reworked once a re-verification paused — valid, fixed

Checked in the code: `of_accepted_work` returned true only for `Accepted` or for `Verifying` entered from `Accepted`;
after a re-verification paused (`VerifyEnvError`, `DependenciesChanged`), the card's "verify again" (`spawn_asked`),
"continue" (`resume` spawns a verification for `VerifyEnvError`) and "install with the network" all verify a `Paused`
goal, so `reverify` was false and `can_rework` held. Every other way out of a pause starts a run
(`OneMoreRework`, `SentinelRework`, `TellFailingNames`, `ShowHeldOutFailure`, `RealTestFailure` → resume, resume of
any other reason): those hand the work back. `OverrideSentinel` moves to review without a run.

- Red test: `accepted_work_verified_again_from_a_pause_is_never_reworked_on_towers_own` (infra). The project's setup is
  set to `exit 3`, "verify again" in the queue pauses the goal (`VerifyEnvError`); setup is restored, `done.txt` is
  removed, the card is answered with its first option ("verify again"); waits for one more `verify_finished`.
  ```
  ---- accepted_work_verified_again_from_a_pause_is_never_reworked_on_towers_own ----
  panicked at crates/tower-supervisor/tests/infra.rs:550:5:
    left: (Running, None)
   right: (Paused, Some(VerifyFailedLimit))
    trace: StateChanged { from: Verifying, to: Paused, reason: Some(VerifyEnvError) } ...
           StateChanged { from: Paused, to: Verifying } ... StateChanged { from: Verifying, to: Running,
           note: "Automatic rework" }
  ```
- Control: `work_sent_back_after_acceptance_is_reworked_as_before` (accepted, `later.txt` makes the criterion fail,
  request changes): the rework Tower starts on its own still happens (`run_no >= runs + 2`); ok before and after.
- Fix (`4d42fef`): `Store::accepted_work` (tower-store `events.rs`) reads from the log what you accepted and have not
  handed back: the latest `state_changed in_review → accepted`, and no `run_started` and no `state_changed → running`
  after it. `verify` uses it for `reverify` (so `can_rework` is false for every verification of accepted work, from a
  pause or after a restart too). Unit test `events::tests::accepted_work_is_what_your_acceptance_rested_on_until_you_hand_it_back`.
- SECURITY row 3 is reworded and now names this test (it could not be added as first worded).

### Issue 2 (minor): the carried acceptance was decided from `verified_pin` at the start — valid, fixed (both cases)

Case 1 (amendment while it runs) and case 2 (crash between the `VerifyFinished` record and the transition) both hold
on the code: `carried` was computed before the run from `rec.verified_pin`, and `passed()` did not look again.

- Red tests (infra):
  - `an_amendment_while_accepted_work_is_verified_again_sends_it_to_review`: criterion `sleep 5; test -f done.txt`,
    "verify again", the contract is amended (criterion title) while Verifying.
  - `a_re_verification_cut_off_after_its_record_does_not_carry_changed_work`: `later.txt` changes the work, "verify
    again", quit while Verifying, then (Tower down) the store gets the `VerifyFinished { pin: P2, passed: true }` the
    crash would have left, then start again.
  ```
  ---- an_amendment_while_accepted_work_is_verified_again_sends_it_to_review ----
  panicked at crates/tower-supervisor/tests/infra.rs:594:5:
    left: Accepted
   right: InReview
  ---- a_re_verification_cut_off_after_its_record_does_not_carry_changed_work ----
  panicked at crates/tower-supervisor/tests/infra.rs:628:5:
    left: Accepted
   right: InReview
  ```
- Control: `a_queued_goal_verified_again_is_ready_to_merge` (the carry still happens on the accepted snapshot).
- Fix (`4d42fef`): the accepted pin and contract version come from the verification the latest acceptance rested on
  (`AcceptedWork`, the last `verify_finished` before that accept), never from `verified_pin`; `passed()` re-reads the
  record and carries only if the contract version, `verified_version` and `verified_pin` still match what passed.

### Issue 3 (minor): a verification queued behind a preflight could start after quit — valid, fixed

Checked: `shutdown` drained and cancelled `verifications` but kept `verify_again`; the preflight task called
`run_again_if_asked` without looking at its cancel. With the agent's run over (`finish_submitted` removes the run
before `verify::spawn`), `shutdown` does not pause the goal, so nothing cleared the queued request.

- Red test: `a_verification_queued_behind_a_preflight_does_not_start_after_quit` (criterion `sleep 20; test -f
  done.txt`; waits for Claimed, asserts the run ended, quits). It asserts its precondition: no `baseline_result` and
  no `pinned` before the quit (the preflight was still running; the agent's verification waited behind it); it then
  waits for the preflight's `baseline_result` however it ends, plus 5 s (as first committed it waited a fixed 10 s;
  changed in `3b0a67c`, see "Base check" below). The red below is from the first form on `ac9c4e9`; the current form
  fails at the same assert there and on `058de75` (below).
  ```
  ---- a_verification_queued_behind_a_preflight_does_not_start_after_quit ----
  panicked at crates/tower-supervisor/tests/infra.rs:653:5:
  nothing verified it after the quit: [
      BaselineResult { criterion: "C1", command: "sleep 20; test -f done.txt", passed: false, error: Some(could_not_run) },
      ModeChanged { mode: Verifying },
      Pinned { pin: "7401c08…", files: 1, additions: 1, deletions: 0 },
      StateChanged { from: Claimed, to: Verifying },
      VerifyStarted { pin: "7401c08…", contract_version: Some(1) },
  ]
  ```
- Control: `a_verification_asked_for_while_another_runs_runs_after_it` (without a quit, the queued one still runs).
- Fix (`730b99e`): `shutdown` clears `verify_again` and cancels the running verifications under the `verifications`
  lock that every start takes (nothing can be queued in between); the preflight starts what waited behind it only
  when it was not cancelled, as `start` already did. A global quit flag refusing every later start was tried and
  dropped (see "Known limitations": it turns an answer given in the moment of quitting into a closed card with nothing
  done).

### Issue 4 (minor): a quit-cut "verify again" was settled by git alone; a queue check overwrote retesting — valid, fixed

- Red tests (infra):
  - `a_queue_entry_a_quit_left_retesting_is_checked_again_at_start` now asserts more than before: after the restart it
    waits for the entry to settle and requires one more `verify_started` (the re-verification you asked for ran), then
    Ready and Accepted. Before, it asserted Ready right after start, which merge-tree alone satisfied.
  - `a_queue_check_while_a_goal_is_verified_again_leaves_it_retesting`: `check_merge_queue` right after "verify
    again" returns.
  ```
  ---- a_queue_entry_a_quit_left_retesting_is_checked_again_at_start ----
  panicked at crates/tower-supervisor/tests/infra.rs:459:5:
    left: 1
   right: 2
  ---- a_queue_check_while_a_goal_is_verified_again_leaves_it_retesting ----
  panicked at crates/tower-supervisor/tests/infra.rs:674:5:
    left: Some(Ready)
   right: Some(Retesting)
  ```
- Fix (`5fa66e5`): at start-up a `retesting` entry whose goal is still Accepted gets its re-verification again
  (`spawn_asked`; its end settles the entry); otherwise `after_verification` settles it as before. `check()` leaves an
  Accepted goal's `retesting` entry untouched while a verification is registered for it (as for a goal in Verifying);
  `after_verification` runs after the verification is forgotten, so its own check settles the entry.

### Issue 5 (minor): the ADR said a goal that left the queue is re-enqueued on re-acceptance — valid, text corrected

No code re-enqueues (`accept()` has none; `enqueue_merge` is only the Operations button). Building it would need a
record that the goal was queued and where. The ADR bullet now says the human adds it again after accepting it again
(at the back), the behaviour change against `058de75` (where such an entry stayed and could be called ready while not
accepted) is in "后果", "Known limitations" and a new `### Changed` CHANGELOG line.

### Issue 6 (minor): the RT-13 test did not assert its precondition — valid, test fixed

`a_pause_drops_the_verification_queued_behind_the_one_it_cancels` now uses a 20 s criterion and asserts that no
`baseline_result` and no `pinned` came before the pause (the preflight was still running, and yours and the agent's
verification waited behind it); a missed precondition now fails the test instead of passing it. It then waits for the
preflight to end, however it ends, plus 5 s, and asserts the goal is still paused by you with no `verify_started`.
Passes on `ac9c4e9` (the RT-13 fix is `44b4dc1`) and after this round; fails on `058de75` at the behaviour assert
(see "Base check" below).

As first committed in this round (`a79d6db`) the precondition was "the preflight's `baseline_result` came within the
fixed 10 s wait". The base check showed that with `058de75`'s sources it failed on that precondition, not on what the
test is about: there a stop sent before the criterion's command starts is lost (fixed in `29ba0a0`), so the preflight
runs its 20 s out. `3b0a67c` asserts the precondition as the case needs it and waits for the preflight's end instead.

### Issue 7 (minor): `shutdown` freed the data folder while the process could still write — valid, fixed

Checked: `shutdown` dropped the lock file at its end, while cancelled verifications, `after_verification` and phone
actions continued by `carry_out` may still write, and Tauri's `restart` from a command thread runs `ExitRequested`
(our `shutdown`), then spawns the new process before `exit(0)`.

Not done as the reviewer's first option (keep the lock until `Inner` drops): the lock belongs to the open file, so
an in-process restart (tests, e.g. `flow.rs` `a_goal_that_cannot_continue_after_a_restart_raises_a_card`) would be
refused while any task still holds `Arc<Inner>` (dialog timers and the project check can hold it for minutes).

- Red tests (infra):
  - `a_tower_that_has_quit_keeps_its_folder_until_its_process_ends`: after `shutdown`, a python3 probe in another
    process tries `flock(LOCK_EX|LOCK_NB)` on `tower.lock`.
  - `a_tower_started_while_the_last_one_ends_waits_for_it` (honest use, the update restart): a python3 process holds
    the lock and exits after 1.5 s; `Supervisor::start` must succeed. It is red on `ac9c4e9` only (the lock without a
    wait); on `058de75`, which has no lock at all, it passes: it is the control for the new wait, not a regression test
    of F-036.
  ```
  ---- a_tower_that_has_quit_keeps_its_folder_until_its_process_ends ----
  panicked at crates/tower-supervisor/tests/infra.rs:695:5:
  taken while this process lives
  ---- a_tower_started_while_the_last_one_ends_waits_for_it ----
  panicked at crates/tower-supervisor/tests/infra.rs:720:5:
  Some(InUse("/private/var/folders/…/T/.tmp1N6o9U/tower"))
  ```
- Fix (`3685b35`): `Paths::lock` keeps the locked file open in a per-process registry (`paths::DataLock`) for the
  life of the process; `shutdown` calls `DataLock::quit`, which only lets a Tower started later in the same process
  take the folder over (the same open file, no close and reopen). Another process gets it when this process ends
  (kernel). `Supervisor::start` waits up to 5 s (`FOLDER_WAIT`) for a folder held elsewhere before `Error::InUse`.
  Controls: `the_data_folder_is_free_again_once_tower_has_quit` (in-process restart), `a_tower_that_died_leaves_the_data_folder_free`,
  `a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing` (now refused after the 5 s wait).
- Seen on the way: in the red run on `ac9c4e9`, `the_data_folder_is_free_again_once_tower_has_quit` failed once with
  `InUse` on its in-process restart (it passed in every earlier run). Most likely a child forked by another test
  thread (std falls back to fork + exec when the child's `PATH` differs) held a copy of the just-closed descriptor until
  its exec; not confirmed. The takeover no longer closes and reopens the file, and the start waits.

### "Findings not actually fixed"

- F-031 partly fixed: agreed (issue 1); fixed in `4d42fef`.
- RT-13 partly fixed (quit): agreed (issue 3); fixed in `730b99e`.

### "Tests that would not fail without the fix"

- The four controls (`the_data_folder_is_free_again_once_tower_has_quit`,
  `a_verification_asked_for_while_another_runs_runs_after_it`, `an_up_to_date_database_opens_without_a_copy`,
  `a_cancel_while_a_command_runs_stops_it`): not a defect. The method asks for an honest-use control beside each fix;
  they are labelled controls in this file and were never offered as red tests.
- `a_pause_drops_the_verification_queued_behind_the_one_it_cancels`: valid; the precondition is now asserted
  (issue 6).

### Green and gates after this round

- `cargo fmt --all --check`: clean. `cargo clippy -p tower-store -p tower-supervisor --all-targets -- -D warnings`: no
  issues (tower-core and tower-verify are unchanged in this round). `tools/line-limit.sh`: passes (`verify/mod.rs` 777
  non-test lines, `lib.rs` 730, `paths.rs` 204, `events.rs` 565).
- `node tools/security-tests.mjs`: 118 on the branch's own table; on a temporary copy (scratch folder, links to
  `crates`, `apps`, `extensions`, `.github`) with the three rows above appended after the table's last row: "all 132
  tests SECURITY.md names exist and CI runs them" (14 names in the three rows).
- `cargo test -p tower-supervisor --test infra` on the first version of these fixes (with the global quit flag,
  before it was dropped): 20 passed in 85 s. `cargo test -p tower-store --lib events::`: 9 passed (with the new unit test).
- Final run at `3685b35` (the fixes as committed), `cargo test --no-fail-fast -p tower-store -p tower-supervisor`
  (19 min 22 s wall, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`, other agents building): every binary `ok`, no failure.

  ```
  tower-store      lib 42 passed; backup 5; evidence_scope 7; perf 2; wal_and_ops 2
  tower-supervisor lib 191 passed; adversarial 8 (1 ignored, as on base); demo 1; evidence 62; evidence_scope 10;
                   flow 50; identity 12; infra 20 (103.70 s); isolation 21; loopback_protocols 1;
                   perf_verify 0 (1 ignored, as on base); real_pi 2
  ```

- Who holds `tower.lock` while an engine runs (asked because the lock is now held for the whole life of the process): a
  throwaway test (never committed, deleted after the run) started a `hold` goal, waited for Running, listed every
  descendant of the test process and ran `lsof` on the lock file and on each child. Only the Tower process has it open;
  the engine (`fake_pi.py --mode rpc`), `caffeinate` and the helper commands do not (the file is opened with
  close-on-exec, std's default):

  ```
  COMMAND     PID  USER   FD   TYPE ... NAME
  zz_lsof_p 87778 <user>    9w   REG ... /private/var/folders/.../.tmpNQXmdj/tower/tower.lock
  PS 88055 87778 88055 python3 .../tests/fixtures/fake_pi.py --mode rpc --session-dir ...
  PS 88072 87778 87511 /usr/bin/caffeinate -i -w 87778
  CHILD 88055 holds tower.lock: false
  CHILD 88072 holds tower.lock: false
  ```

  So an agent left running after Tower ends (it is killed at quit; a crash leaves it to the next start's recovery) does
  not keep the folder taken, and SECURITY row 1 holds as worded.

### Base check: the round's tests with the non-test sources of `058de75`

What the independent checker runs: `git checkout 058de75 -- <the 13 non-test sources this branch modifies>` (the new
`backup.rs` is left in place, unused by the old `lib.rs`), `cargo test -p tower-supervisor --test infra`, then
`git checkout HEAD -- <those files>`.

- At `cf41d80` (tests as first committed): "4 passed; 16 failed". Passed: the controls
  `a_verification_asked_for_while_another_runs_runs_after_it`, `the_data_folder_is_free_again_once_tower_has_quit`,
  `work_sent_back_after_acceptance_is_reworked_as_before`, and `a_tower_started_while_the_last_one_ends_waits_for_it`
  (the base has no lock, so nothing to wait for; it is red on `ac9c4e9` only, as recorded above). Failed where each
  test's subject is missing on the base:

  ```
  a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing  infra.rs:160 the second Tower must not start on a data folder in use
  a_tower_that_died_leaves_the_data_folder_free                          infra.rs:226 refused while another process holds the folder
  a_tower_that_has_quit_keeps_its_folder_until_its_process_ends          infra.rs:695 taken while this process lives
  a_queued_goal_verified_again_is_ready_to_merge                         infra.rs:321 still retesting (F-031: the re-verify never runs)
  a_queued_goal_that_fails_again_is_paused_with_the_reason               infra.rs:321 still retesting
  a_queued_goal_whose_work_changed_goes_back_to_review                   infra.rs:321 still retesting
  a_queue_entry_a_quit_left_retesting_is_checked_again_at_start          infra.rs:321 still retesting
  accepted_work_verified_again_from_a_pause_is_never_reworked_on_towers_own  infra.rs:321 still retesting
  a_goal_sent_back_leaves_the_queue_at_the_next_check                    infra.rs:507 the entry is still in the queue
  a_queue_check_while_a_goal_is_verified_again_leaves_it_retesting       infra.rs:674 left: Some(Ready) right: Some(Retesting)
  a_re_verification_a_quit_cut_short_still_judges_accepted_work          infra.rs:112 goal never reached the expected state
  a_re_verification_cut_off_after_its_record_does_not_carry_changed_work infra.rs:112 goal never reached the expected state
  an_amendment_while_accepted_work_is_verified_again_sends_it_to_review  infra.rs:112 goal never reached the expected state
  a_phone_answer_that_outlasts_its_reply_is_carried_out                  infra.rs:112 goal never reached the expected state (F-038)
  a_pause_drops_the_verification_queued_behind_the_one_it_cancels        infra.rs:413 the preflight ran until the pause
  a_verification_queued_behind_a_preflight_does_not_start_after_quit     infra.rs:651 the preflight ran until the quit
  ```

  The tests about accepted work fail on the base at F-031 itself (a re-verification of accepted work cannot run
  there), before reaching what this round fixed; their round-specific red is the `ac9c4e9` run above. The last two
  failed on their precondition (the base loses a stop sent before the criterion's command starts, `29ba0a0`), which
  `3b0a67c` changes.
- At `3b0a67c`, the two reworked tests and their control, on `058de75`'s sources and on `ac9c4e9`'s:

  ```
  058de75: a_pause_drops_the_verification_queued_behind_the_one_it_cancels ... FAILED
             infra.rs:426  left: (Verifying, None)  right: (Paused, Some(Human))
             after the pause: BaselineResult ModeChanged Pinned StateChanged(Paused -> Verifying) VerifyStarted
           a_verification_queued_behind_a_preflight_does_not_start_after_quit ... FAILED
             infra.rs:661 nothing verified it after the quit:
             BaselineResult ModeChanged Pinned StateChanged(Claimed -> Verifying) VerifyStarted
           a_verification_asked_for_while_another_runs_runs_after_it ... ok
           test result: FAILED. 1 passed; 2 failed
  ac9c4e9: a_pause_drops_the_verification_queued_behind_the_one_it_cancels ... ok   (RT-13 fixed in 44b4dc1)
           a_verification_queued_behind_a_preflight_does_not_start_after_quit ... FAILED
             infra.rs:661 nothing verified it after the quit
           a_verification_asked_for_while_another_runs_runs_after_it ... ok
  HEAD:    cargo test -p tower-supervisor --test infra: test result: ok. 20 passed; 0 failed (109.88 s)
  ```
- `9d90135` (after `3b0a67c`): both tests read the events before calling `pause()` / `shutdown()`, not after; the stop
  cancels the preflight, whose cut-off result can be written before those calls return, which would have failed the
  precondition on fixed code under load. Rerun at `9d90135`: on HEAD "3 passed" (14.36 s); on `058de75`'s sources
  "1 passed; 2 failed" at the same asserts as above (`infra.rs:426` left `(Verifying, None)` right
  `(Paused, Some(Human))`; `infra.rs:661` "nothing verified it after the quit"). Only `tests/infra.rs` and this file
  changed after the full two-crate run at `3685b35`; the whole infra suite passed at `3b0a67c` (20 passed).

## Review round 2

This record was copied on 2026-11-28 from the review's output file (`batch2-result.json`, kept outside the
repository), after the final review's first round found no record of this review in the repository (FR-05 in
`../FINAL_REVIEW.md`). The reviewer's full text, with the commits of the fix stage it followed, is in
`batch2-review2.json`, entry `WP6b`. What follows summarises it; where a line says what happened later, that comes
from the repository at `2acbf06`, not from the review.

**Verdict:** pass, with four minor issues and nothing under "findings not actually fixed".

**What it reviewed.** The review output keeps the stages in order (review, fix, review2, fix2, red). Round 2 ran
after the fix stage, whose last commit, `3277313`, is the branch head that `cb826a9` merged (its second parent).
`fix2` is empty, so nothing was committed on the branch after round 2. The review names no commit after `3685b35`.
The lines of this file it quotes (461–462, and 819 for "all 132 tests") read so from `48e3a6a` on; at `cf41d80` the
"all 132" line is 809. So it read this file after `3b0a67c`. That it also had `9d90135` (tests only) and `3277313`
(this file) in front of it rests on the order of the stages alone.

**Round-1 fixes it checked again:** it reran round 1's red tests on `ac9c4e9`'s sources with HEAD's `tests/infra.rs`
in a scratch copy. From-pause, amendment, crash-window, preflight-quit, queue-check, quit-left-retesting,
keeps-folder and the wait test failed there; the control `work_sent_back_after_acceptance_is_reworked_as_before`
passed. HEAD's infra suite passed 20/20. This covers round 1's issues on F-031 (issues 1–6; RT-13 is one of F-031's
aliases) and on F-036 (issue 7). Not rerun: clippy; the flow, evidence and evidence_scope suites (no non-test source
changed after `3685b35`); the `058de75` red of the RT-13 pause test, which rests on the fixer's run and on reading.

**Issues, and what happened to them**

1. `passed()` re-reads the goal and then fires `AcceptanceCarried` in a separate store call, so an amendment can
   still land between the two (`4d42fef` narrowed round 1's issue 2 but did not close it). Not fixed: at `2acbf06`
   `passed()` in `verify/mod.rs` still checks and transitions in two steps. Recorded in F-031's 处置 and in
   ROADMAP.md "后续" 3.
2. When "verify again" errors before `VerifyStarted`, the goal stays Accepted with a toast, and `after_verification`
   calls `check()`, which sets a Retesting entry Ready on git's word alone. Not fixed (`merge_queue.rs`,
   `after_verification`). It is F-031's remainder; F-031 is `IMPLEMENTED（部分）` for it since the final review (FR-21).
3. A later Tower in the same process takes over a quit Tower's data folder at once, without waiting for the quit
   one's work to wind down: one writer holds across processes, not within one. No code change; docs/17 §17.6 says
   that a Tower started in the same process after another quits takes the folder over at once (tests, an in-process
   restart) and that the app does not do this, which is the reviewer's first suggestion.
4. The "Gates" line of this file (462) still says the three rows give 129 tests; after round 1's rewording they name
   14 tests and the total is 132 (line 819). Left as written.

**Findings not actually fixed:** none.

**Tests that would not fail without the fix:** the controls the fixer kept are controls by design;
`a_tower_started_while_the_last_one_ends_waits_for_it` is red on `ac9c4e9` but would pass on `058de75`, which has no
lock, so it is a control for the new wait, not a red against the base;
`a_pause_drops_the_verification_queued_behind_the_one_it_cancels` passes on `ac9c4e9` because RT-13 was fixed in
`44b4dc1`, and its `058de75` red was not rerun; `a_queue_check_while_a_goal_is_verified_again_leaves_it_retesting`
failed on `ac9c4e9` only by timing and is deterministic on HEAD.

**Weakened tests:** none.

The reviewer also checked that `db-backups/` and `tower.lock` are outside what the agent's sandbox may read, and that
migration 26 sets no `verified_version` for goals that existed before it, so reading `contract_version` out of
`verify_finished` regresses nothing.
