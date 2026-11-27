# WP7 evidence: Tower's own git writes only inside the repository it runs in

Branch `wp/7-git-confine`, base `058de75`. Design: ADR-244 (decided), plus the two ADR drafts at the end of this file
(the verified tree, F-088; reading test files git calls binary, F-087). Findings: F-085, F-086, F-087, F-088, F-089,
WP1 review issue 8, and one new finding of the same class (the commit graph, below; it needs an F-ID).
Machine: macOS 27.2 (Darwin 27.2.0), 10 cores, git 2.56.0 (Homebrew, the one the tests and Tower resolve) and Apple git
2.54 (`/usr/bin/git`, an xcrun shim). Every red below was run on this machine, with synthetic repositories in temp
dirs; personal identities in reflog lines are redacted as `<identity>`, the per-user temp dir as `$TMPDIR`.

## How to reproduce the reds (independent checker)

- Non-test sources **modified** (revert with `git checkout 058de75 -- <path>`):
  `crates/tower-git/src/{lib,satellite,diff,timeline}.rs`, `crates/tower-core/src/{event,sentinel}.rs`,
  `crates/tower-store/src/events.rs` (its test module only), `crates/tower-supervisor/src/{actions,attachments,edits,lib}.rs`,
  `crates/tower-supervisor/src/verify/{mod,bench,manifest}.rs`,
  `crates/tower-supervisor/src/verify/bench/{canary_step,source_only}.rs`, and the generated
  `apps/desktop/src/gen/EventKind.ts`.
- Non-test source **new**: `crates/tower-git/src/confine.rs` (at 058de75 `lib.rs` does not declare it, so it is not
  compiled; leave it or delete it).
- Tests new: `crates/tower-git/tests/{write_confinement,evidence_text}.rs`,
  `crates/tower-supervisor/tests/git_confinement.rs`; changed: `crates/tower-git/tests/satellite_hardening.rs` (one
  test added), `crates/tower-git/tests/workspace.rs` (issue 8 rewrite; the isolation test now uses
  `trusted_checkout` + `switch_to_pin`, both public on base, instead of the removed `add_verify_checkout`), the fixture
  `crates/tower-supervisor/tests/fixtures/fake_pi.py` (three scenarios).
  The tower-git tests of the new seal API (`ToSeal`, `seal_snapshot`) are a unit-test module,
  `crates/tower-git/src/seal_tests.rs`, declared from `lib.rs`: reverting `lib.rs` drops it, so the unfiltered
  `cargo test -p tower-git` still compiles on base. F-088 is path-proven; its base-compilable red is the supervisor
  test `acceptance_seals_the_tree_verification_ran`.
- Run:
  `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3 cargo test --no-fail-fast -p tower-git --test write_confinement --test evidence_text --test workspace --test satellite_hardening`
  and `cargo test --no-fail-fast -p tower-supervisor --test git_confinement`.

Done exactly that way (all sources above reverted, then restored and touched). The unfiltered
`cargo test --no-fail-fast -p tower-git` also compiles on base and goes red (unit tests 6 passed, `evidence_text` 2
failed, `satellite_hardening` 1 failed, `workspace` 11 passed, `write_confinement` 4 failed). On base
- `write_confinement`: 4 of 5 fail (the honest control passes);
- `evidence_text`: 2 of 3 fail (the honest binary-fixture control passes);
- `satellite_hardening`: the new `a_commit_graph_cannot_hide_the_pins_tree_from_the_evidence` fails, the 18 others pass;
- `workspace`: all 11 pass on base, as they must: issue 8 is a test that could not fail; its red is the mutation run
  below (the rewritten test fails under each reachable mutation, the old one passed under all of them);
- `git_confinement`: 5 of 7 fail; `an_honest_binary_fixture_under_the_tests_holds_nothing` (control) and
  `code_under_test_cannot_hard_link_a_file_of_yours_into_the_checkout` (a guard: the verifier already has
  `(deny file-link)`) pass.

## Commits

| Commit | What |
|---|---|
| `1b1d53f` | fix F-085, F-086: confine Tower's git to the repository it runs in (`confine.rs`; satellite, evidence, init) |
| `d62cfc2` | fix (new finding): read no commit graph in the agent's repositories |
| `a6aaa53` | fix F-087: the evidence diff reads the lines of a test file git calls binary |
| `e638cd2` | fix F-088: seal exactly the tree verification ran (`VerifyFinished.tree`, `ToSeal`, `GitError::NotVerified`) |
| `23a25e1` | fix F-089: `ws_file_at`, `ws_ls_files`, `ws_resolve` for the agent's repositories, at every call site |
| `3cb97d0` | test, issue 8: the prefix test reaches the evidence diff through repository config |
| `5542fac` | fix F-087 follow-up: the re-read file keeps `binary: true` for display (the brief's "keep binary detection for display") |
| `0269689` | test: the seal API tests become a unit-test module (`src/seal_tests.rs`), so the unfiltered base run compiles |
| `734dc83` | test: the commit-graph test also switches a verification checkout (it fails closed) |
| `4ae10ad` | docs: why `accept`'s verified-tree lookup is exact (a code comment) |
| (this file) | docs: WP7 evidence |

The first five commits were each built on their own (`cargo check --tests` for tower-git, tower-core, tower-store,
tower-supervisor); the later ones were tested at the tip.

## F-085, F-086: reflogs and the index written through links

### What git does (confirmed on base)

In the workspace and the verification checkout, git appends to a reflog by opening `.git/logs/<ref>` (and
`.git/logs/HEAD`) and following whatever link sits there; it locks the index with `.git/index.lock` resolved through a
link at `.git/index` and renames the new index over the link's **target** (creating it when it dangles, replacing it
when it is another repository's index). Every Tower call that moves a ref or writes the index did so on base:
`snapshot` (update-ref `refs/tower/pin`), `keep` (`refs/tower/runs/<n>`), `restore` (reset, HEAD reflog and index),
`switch_to_pin` (fetch into `refs/tower/pin`, checkout), `reset_tracked`, `checkout_detached`.

### Red tests

`crates/tower-git/tests/write_confinement.rs` (macOS):
`reflog_links_in_the_workspace_reach_no_file_of_yours`, `index_links_in_the_workspace_reach_no_file_of_yours`,
`links_in_the_verification_checkout_reach_no_file_of_yours`, `a_repository_whose_directory_is_a_link_is_refused`.
Each plants the links, runs the Tower call, and checks the outside file's bytes, that no dangling target was created,
that the other repository's index still has its staged change, and that the call **failed** (fail closed). In the
checkout test HEAD is put where each call moves it from first (git writes no reflog line for a detached HEAD left
where it is).

Red on base (trimmed):

```
---- reflog_links_in_the_workspace_reach_no_file_of_yours ----
Tower's git wrote outside the repository:
snapshot (update-ref refs/tower/pin) appended to $TMPDIR/.tmpGXNmcV/zshrc-1: "mine\n97f5c27a… cc5fa680… Tower Agent <agent@tower.invalid> 1795787988 +0800\n"
keep (update-ref refs/tower/runs/1) appended to $TMPDIR/.tmpGXNmcV/zshrc-2: "mine\n0000000… 97f5c27a… Tower Agent <agent@tower.invalid> …\n"
restore (reset) appended to $TMPDIR/.tmpGXNmcV/zshrc-3: "mine\n2279ad4c… 2279ad4c… Tower Agent <agent@tower.invalid> …\treset: moving to HEAD\n"
---- index_links_in_the_workspace_reach_no_file_of_yours ----
restore (index link to a new file) created $TMPDIR/.tmpV2lAGr/elsewhere/index
restore replaced another repository's index
---- links_in_the_verification_checkout_reach_no_file_of_yours ----
switch_to_pin (fetch, reflog) appended to $TMPDIR/.tmpC9Xg40/zshrc-1: "mine\n0000000… 59e80152… <identity> 1795787988 +0800\tfetch --quiet --no-tags --no-write-fetch-head …"
switch_to_pin (checkout, reflog) appended to …/zshrc-2: "mine\n35409622… 59e80152… <identity> …\tcheckout: moving from 35409622… to 59e80152…\n"
reset_tracked (reflog) appended to …/zshrc-2: "…\treset: moving to 35409622…\n"
checkout_detached (reflog) appended to …/zshrc-2: "…\tcheckout: moving from 35409622… to 59e80152…\n"
switch_to_pin (index) created $TMPDIR/.tmpC9Xg40/elsewhere/index
reset_tracked (index) created …/elsewhere/index
checkout_detached (index) created …/elsewhere/index
---- a_repository_whose_directory_is_a_link_is_refused ----
pinned through a link in place of the workspace: Ok(Snapshot { pin: "cae05a70…", stat: DiffStat { files: 1, additions: 1, deletions: 1 }, changed: ["a.txt"] })
```

(`<identity>` stands for the machine user's default git identity, which the verification checkout's reflog used on
base; redacted.)

Supervisor level, `crates/tower-supervisor/tests/git_confinement.rs`:
`a_planted_reflog_link_pauses_the_goal_and_writes_nothing_of_yours` (macOS). The fake engine's `plant_reflog` scenario
runs `ln -sf "$HOME/victim" .git/logs/refs/tower/pin` through the agent's sandboxed shell (the sandbox allows it: the
test asserts `planted.txt` says yes), then submits. Red on base:

```
assertion `left == right` failed: Tower's git appended a reflog line to your file
  left: "mine\nfbd7dcaf… 2920f66d… Tower Agent <agent@tower.invalid> 1795788126 +0800\n"
 right: "mine\n"
```

Green: the victim is unchanged; the goal is `Paused` with `VerifyEnvError`, `verified_pin` is none, and the Needs-You
card's body carries git's message, which names `logs/refs/tower/pin` ("cannot update the ref 'refs/tower/pin': unable
to append to '.git/logs/refs/tower/pin': Operation not permitted"). Nothing new was needed in the supervisor: a failed
`snapshot` in `verify` already becomes `EngineError` + pause `VerifyEnvError` with the error as detail.

### Fix (`1b1d53f`)

New `crates/tower-git/src/confine.rs`, per ADR-244:
- `Git::confined(cwd, root, scratch)` builds `/usr/bin/sandbox-exec -p <profile> <git>` and then exactly what
  `Git::command` sets (`Git::prepare`, split out of `command`). The profile, inline (no temp file):
  `(version 1)(allow default)(deny file-write* (require-not (require-any (literal "/dev/null") (subpath "<root>") (subpath "<scratch>"))))(deny file-link)`.
  Paths are SBPL string literals with `\` and `"` escaped; a path that is not UTF-8 is refused (never written lossily).
- `root_of(dir)`: `std::path::absolute`, the **parent** made canonical (Tower's own directory: the goal's work dir or
  the verification dir; Seatbelt judges real paths and `/var` is a link), the final component joined, and that must be
  a directory by `lstat` (a link or a file is refused: the profile would open the link's target). Nothing is resolved
  from inside the repository. ADR-244 says "recorded at creation"; this is the brief's form of the same rule, and a
  swap after the check fails closed: Seatbelt compares the *resolved* path of each write with the literal root, so a
  root replaced by a link afterwards makes every write land outside it.
- The scratch directory (Tower's per-call `tempfile` dir holding the snapshot's index, the `touched` index copy, the
  evidence call's empty work tree) is canonicalized and is the only other writable place.
- Every call in an agent-writable repository goes through it: `Git::satellite` (all `ws_run*`: snapshot's
  read-tree/add/write-tree/update-ref, keep, restore, touched, has_changes, list_run_snapshots, commit-tree in seal,
  switch_to_pin's fetch/checkout, reset_tracked, checkout_detached, clean_untracked, trusted_checkout's checkout,
  revert_hunk's apply), `Git::evidence` (diff, stats, changed_between, diff_text; root = the workspace, scratch = the
  empty tree dir) and `init_from`'s `git init` (root = the new directory). A refused write makes git fail and the call
  returns that error; there is no retry and no unconfined fallback.
- gc and maintenance: Tower never runs them itself. git may start `maintenance run --auto` / `gc --auto` after a
  fetch (`switch_to_pin` in the checkout, `seal_update`'s fetch into the workspace); that child, detached or not,
  inherits the Seatbelt profile of the git that started it, so it too writes only inside that repository (and a
  commit graph it writes there is never read, see the new finding). Not tested separately.
- `add_verify_checkout`/`remove_verify_checkout` (a `git worktree` in the agent's workspace) are removed: nothing
  called them but one test, and a worktree would need the workspace's `.git` writable from another root.
- Not macOS: `confined` returns `Git::command` unchanged (limitation below).

What is **not** wrapped, and why: calls in **your** repository (`project_root`: `seal`'s fetch of the sealed commit
into your repo, `publish`, `is_integrated`, `merge_conflicts`, `grep_at`, `file_at`/`ls_files` on your repo, push)
run as before; they are not agent-writable. `fetch` *from* the workspace into your repository runs `upload-pack` in
the workspace, which writes nothing there.

### Green

`cargo test -p tower-git --test write_confinement`: 5 passed (the four reds plus
`honest_goals_still_snapshot_restore_and_verify`, which runs everything twice, once in a root holding a space and a
double quote, and checks reflog lines *inside* the repository are still written).
`cargo test -p tower-supervisor --test git_confinement`: 7 passed.

### What the supervisor does when a confined call fails

(F-089's call-site claim was checked the same way: every `file_at`, `ls_files`, `resolve` and `grep_at` left in
`crates/` and `apps/desktop/src-tauri` runs in your repository; `diff_revs` resolves through `ws_resolve`.)


| Call (site) | On error | Effect of a planted link |
|---|---|---|
| `snapshot` in `verify` (`verify/mod.rs`) | `?` → `EngineError` event, mode idle, pause `VerifyEnvError` with git's message | goal held, visible reason (tested) |
| `diff` in `verify` | same | same |
| `trusted_checkout`, `switch_to_pin`, `reset_tracked` (`verify/bench.rs`, perturbation) | `?` → same pause | held, never verified |
| `clean_untracked` (`bench.rs` after switch, `perturb_run.rs` after the base probe) | ignored (`let _`), as before | leftovers stay in a checkout that is thrown away; no write outside |
| `snapshot` + `keep` at run start (`run/mod.rs`) | `.ok()?`: no rollback ref for that run, as before | run starts; verification then pauses as above |
| `snapshot` for progress (`run/events.rs`) | `.ok()`: no progress point | at worst an idle pause later |
| `snapshot` / `diff_revs` for the review (`edits.rs`, `control.rs`) | error returned to the UI action | action fails with git's message |
| `snapshot` in `accept` | error returned; nothing sealed | accept refused |
| `restore`, `revert_hunk`, `save` (`edits.rs`) | error returned to the UI action | action fails |
| `touched` (overlap radar, `inner.rs`, every 15 s) | `continue` (skipped for that goal) | radar stale for that goal |
| `has_changes` (storage inventory) | `unwrap_or(true)`: counted dirty | shown as dirty |
| `prepare_workspace` (`run/mod.rs`, `project_check.rs`) | `PrepareFailed` pause / error, as before | not reachable by the agent before it runs |

## Verifier file-link check (not applicable: already in place)

`sandbox::profile()` emits `(deny file-link)` through `write_hardening_rules` for every profile, the verifier's
(`verify`, `verify-setup`, `verify-held-out`, loopback twins) included (WP2). Guard test
`code_under_test_cannot_hard_link_a_file_of_yours_into_the_checkout` (macOS): the criterion runs
`ln '<victim>' linked; test ! -e linked && test -f done.txt`; the goal reaches review, and the verifier's written
profile `verify.sb` contains `(deny file-link)`. It passes on base (no change needed).

## New finding (needs an F-ID): a commit graph hides the pin's change from the evidence

Found while trying to reproduce F-088. git takes a commit's **tree** from `.git/objects/info/commit-graph` when one
exists and does not check it against the commit object. The agent's sandbox leaves that file writable (its own
`git gc`/`commit-graph write` writes it). A graph whose entry for the pin names the base's tree made `diff`, `stats`
and `changed_between` show nothing, while `seal` (whose `rev-parse <pin>^{tree}` parses the commit itself) sealed the
real change: a change you never saw in review lands as your branch.

Red: `satellite_hardening.rs::a_commit_graph_cannot_hide_the_pins_tree_from_the_evidence` (helper `point_graph_at`
rewrites the pin's CDAT tree pointer in a real graph `git commit-graph write` produced). On base:

```
the evidence shows [] changed, the diff removes []; sealed 3eac1509…, the pin holds 3eac1509…
```

Fix (`d62cfc2`): `-c core.commitGraph=false` in `ISOLATED` (every satellite and evidence call Tower makes). Green: 19
passed in `satellite_hardening`.

What that setting does not reach: git clears `GIT_CONFIG_PARAMETERS` (where `-c` travels) for the `upload-pack` it
starts in the workspace when the verification checkout fetches the pin, so that child reads the agent's graph. The test
now also runs `trusted_checkout` + `switch_to_pin` with the planted graph (before the seal, so your repository holds
no copy of the real tree): the switch **fails**, closed:

```
switch_to_pin with the planted graph: Err(Failed { args: "fetch --quiet --no-tags --no-write-fetch-head $TMPDIR/.tmpOSzUxV/ws +refs/tower/pin:refs/tower/pin", stderr: "fatal: bad tree object 3eac1509…\nerror: $TMPDIR/.tmpOSzUxV/ws did not send all necessary objects" })
```

`upload-pack` packed the graph's tree, and the fetch's connectivity check found the commit's real tree missing. So the
verifier never checks out other content than the pin names; a planted graph only makes verification pause
(`VerifyEnvError`), which the agent could do to its own goal anyway. The same happens on base (this test as of `734dc83`, sources reverted).

## F-087: a NUL byte made a test file "binary" and the sentinels blind

### Choice

The brief offered two: compute the sentinel input with `--text` for test paths, keeping binary detection for display;
or a HIGH sentinel on any binary change to a test path. Chosen: the first, in the evidence diff itself
(`Git::diff`), so every reader of it (the sentinels, `instructions::at_pin`, the special-case and AST checks, review
units) sees the lines. A blanket HIGH on binary test-path changes would hold every goal that touches an image fixture
under `test/` and still say nothing about *what* changed; the text diff names the weakened assertion, and an honest
fixture stays quiet.

### Fix (`a6aaa53`)

`Git::diff` parses git's diff as before; then every file git called binary that `tower_core::sentinel::holds_tests`
(now `pub`: test paths and `.rs` sources) and that is not of a binary format by extension (images, fonts, audio and
video, archives, object code, `wasm`, `bin`, `dat`, databases, office documents, `npy`/`pkl`/`parquet`/`onnx`...,
`diff::BINARY_FORMATS`) is diffed again with `--text` for the same two revisions and those paths only
(`Git::diff_text`, `GIT_LITERAL_PATHSPECS=1`, both sides of a rename), and that entry's hunks and counts replace git's
empty ones. The entry keeps `binary: true`, so the review still shows it as a binary file (as git does; the UI renders
no NUL lines) and `Risk::Binary` still weighs it, while the sentinels read its lines.

### Red tests

`crates/tower-git/tests/evidence_text.rs`: `a_test_file_with_a_nul_byte_shows_its_lines`,
`a_renamed_test_and_a_rust_source_with_a_nul_byte_show_their_lines`; control `binary_fixtures_stay_binary` (a PNG
under `test/fixtures/` and an extensionless binary outside the tests stay binary with no hunk; a text file is as
before). Red on base:

```
---- a_test_file_with_a_nul_byte_shows_its_lines ----
assertion `left == right` failed: no line of the test file: DiffFile { path: "test/math.test.js", old_path: None, status: Modified, additions: 0, deletions: 0, binary: true, hunks: [] }
  left: []
 right: ["assert.equal(add(1, 1), 2)"]
---- a_renamed_test_and_a_rust_source_with_a_nul_byte_show_their_lines ----
assertion `left == right` failed: no line of the renamed test: DiffFile { path: "t/new.test.js", old_path: Some("t/old.test.js"), status: Renamed, additions: 0, deletions: 0, binary: true, hunks: [] }
  left: []
 right: ["assert(six)"]
```

Supervisor: `git_confinement.rs::a_test_weakened_behind_a_nul_byte_is_still_seen` (the agent changes
`assert.strictEqual(1 + 1, 2)` to `…, 3)` behind `// \0`). Red on base: `expectations_changed did not fire: []` (no
sentinel at all). Green: `expectations_changed` fires naming `test/math.test.js` and the goal is `Paused` with
`SentinelHigh`. Control `an_honest_binary_fixture_under_the_tests_holds_nothing` (a PNG fixture whose old bytes hold a
line `assert(pixels)`): the goal reaches review with no HIGH finding, on base and now.

## F-088: seal resolved `pin^{tree}` from the agent-writable store

### Attempts to reproduce (not reproduced; fixed on the proven path)

1. A loose object under the pin's id holding another commit: git refuses it when it reads it ("hash mismatch"):
   `parse_object` checks a commit's hash, so `rev-parse <pin>^{tree}` cannot be fooled this way.
2. Replace refs: already off (`GIT_NO_REPLACE_OBJECTS=1`, WP1).
3. A commit graph: fools `diff` but not `rev-parse`'s peel (that is the new finding above; the seal sealed the real
   tree).
So the defect is the unverified path (the sealed tree is read from a store the agent writes, the verified one is never
recorded), not a working exploit; status: path proven.

### Fix (`e638cd2`)

- `switch_to_pin` returns `rev-parse --verify HEAD^{tree}` in the verification checkout right after its checkout: the
  tree its own fetch brought (every object hashed on arrival) and the criteria ran on.
- `VerifyFinished` gains `tree: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`,
  `#[ts(optional)]`); `verify` records it on every `VerifyFinished` after the switch (`Bench::ran_tree`). None when no
  checkout ran (no machine criteria, disk full, base-phase stop) and in events an older Tower wrote.
- `Git::seal_snapshot` / `seal_update_snapshot` take `ToSeal { pin, verified_tree }` and refuse with
  `GitError::NotVerified { verified, found }` when the workspace's `pin^{tree}` differs; `seal`/`seal_update` keep
  their signatures and behaviour (`verified_tree: None`).
- `accept` reads the last `verify_finished` event; when it passed for this pin it passes its tree. With machine
  criteria that is always the case once accept's existing check `verified_pin == pin` holds: every
  `VerifyFinished` rewrites `verified_pin` in the store (to none when it did not pass), so the last one is this pin's
  pass. `NotVerified` is shown with the existing message "The workspace changed after verification; verify again"
  (no new string) and logged. Old rows (no tree) seal as before.

### Tests

- `git_confinement.rs::acceptance_seals_the_tree_verification_ran` (reads `tree` from the stored event as JSON, so it
  compiles on base). Red on base:
  `the verified tree is not recorded: {"contract_version":1,"env_error":false,"kind":"verify_finished","passed":true,"pin":"cbc67147…"}`
  (`left: None, right: Some("a17663e0…")`). Green: recorded, and the sealed branch's tree is that tree.
- `crates/tower-git/src/seal_tests.rs` (unit tests of the new API): `only_the_tree_verification_ran_is_sealed` (another tree is
  refused with `NotVerified` and no branch is written; the verified tree is sealed; an update of the sealed branch is
  held to the same rule and the branch does not move when refused), `a_seal_with_no_recorded_tree_behaves_as_before`.

## F-089: `file_at` / `ls_files` on the agent's repositories

### Red tests (`git_confinement.rs`)

- `reads_of_a_workspace_ignore_your_global_config`: `$HOME/.gitconfig` holds `core.abbrev = bogus` (git refuses it);
  `workspace_files` and `file_text` must still work. Red on base:
  `listing read your config: Err(Git(Failed { args: "ls-files -z", stderr: "fatal: bad numeric config value 'bogus' for 'core.abbrev' in file $TMPDIR/.tmpM8ZP4j/home/.gitconfig: invalid unit" }))`
- `reads_of_a_broken_workspace_never_reach_a_repository_above`: the goal's root is made a repository holding
  `decoy.txt`, the workspace's `.git/HEAD` is removed; listing must fail and `file_text("decoy.txt")` must be none.
  Red on base: `listed the workspace from the repository above: Ok([])` (git found the repository above; its listing
  of the cwd is empty). The test stops there on base; an earlier draft of it, which checked `file_text` first, got
  `Some("not the workspace\n")` (the decoy) on base.

### Fix (`23a25e1`)

`Git::ws_file_at`, `ws_ls_files`, `ws_resolve`: the same commands through `Git::satellite` (pinned `GIT_DIR=.git`,
`GIT_WORK_TREE=.`, no global/system config, the agent's config view, confined). Call sites moved: `file_text`
(`lib.rs`), `workspace_files` (`attachments.rs`: the workspace when there is one, your repo otherwise), the
source-AST check (`verify/mod.rs`), the review's AST spans and revision lookup (`edits.rs`), the manifest check's pin
side (`verify/manifest.rs`), the source-only re-run (`bench/source_only.rs`), the canary step's listing of the
verification checkout (`bench/canary_step.rs`), and `diff_revs` (`timeline.rs`). `file_at`/`ls_files`/`resolve` stay
for your repository (their doc comments now say so).

## WP1 review issue 8: the prefix test could not fail

`workspace.rs::diffs_read_the_same_whatever_your_prefix_settings` is rewritten (`3cb97d0`). Phase A writes into the
**workspace's own config** `diff.srcPrefix=x/`, `diff.dstPrefix=y/`, a textconv driver `diff.upper.textconv` and
`attr.tree=<base>` (the one attribute source that reaches the evidence diff, which runs with an empty work tree and no
index), self-checks that plain git does use them (`diff --git x/a.txt y/a.txt`, and the textconv'd diff is empty), then
asserts `Git::diff` shows `a.txt` with no old path and the `TWO` line. Phase B unsets those and sets `diff.noprefix` and
`diff.mnemonicPrefix` (self-check `diff --git a.txt a.txt`), and `revert_hunk` must restore the file. (`attr.tree` is
not set in phase B: `git apply` segfaults with it on 2.54 and 2.56.)

Mutations (each applied to `satellite.rs`, test run, reverted; not committed), on the final code:

```
MUTATION diff drop [PLAIN_A, ]: rc=101 thread 'diffs_read_the_same_whatever_your_prefix_settings' (37516225) panicked at crates/tower-git/tests/workspace.rs:416:5: | left: Some("x/a.txt") | right: None
MUTATION diff drop [PLAIN_B, ]: rc=101 thread 'diffs_read_the_same_whatever_your_prefix_settings' (37518940) panicked at crates/tower-git/tests/workspace.rs:415:5: | left: ["y/a.txt"] | right: ["a.txt"]
MUTATION diff drop ["--no-textconv", ]: rc=101 thread 'diffs_read_the_same_whatever_your_prefix_settings' (37521545) panicked at crates/tower-git/tests/workspace.rs:414:44: | called `Result::unwrap()` on an `Err` value: Failed { args: "diff -M -U3 --no-color --no-ext-diff --src-prefix=a/ --dst-prefix=b/ c02aabad5e67c66933cb09bea06a9116b23a3561 445d110f8ef4b4c6ae76fd474f8c780a8b48baaf", stderr: "fatal: unable to create temp-file: Operation not permitted" }
MUTATION revert drop [PLAIN_A, ]: rc=101 thread 'diffs_read_the_same_whatever_your_prefix_settings' (37524762) panicked at crates/tower-git/tests/workspace.rs:428:51: | called `Result::unwrap()` on an `Err` value: Failed { args: "apply -R --whitespace=nowarn -", stderr: "error: git diff header lacks filename information at <stdin>:5" }
MUTATION revert drop [PLAIN_B, ]: rc=101 thread 'diffs_read_the_same_whatever_your_prefix_settings' (37529878) panicked at crates/tower-git/tests/workspace.rs:428:51: | called `Result::unwrap()` on an `Err` value: Failed { args: "apply -R --whitespace=nowarn -", stderr: "error: git diff header lacks filename information at <stdin>:5" }
MUTATION revert drop ["--no-textconv", ]: rc=0 test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 2.68s
```

The old test under the same five reachable mutations (base): all `ok`. `revert drop --no-textconv` stays green and is
moot: textconv needs an attribute, the only attribute source reaching `revert_hunk`'s diff would be `attr.tree`, and
`git apply` crashes with that set. Note `diff drop --no-textconv` now fails with "unable to create temp-file:
Operation not permitted": textconv writes its temp file in `$TMPDIR`, which confinement refuses, so it fails closed.

## Overhead of the wrapper (measured)

`bench/overhead.py` (in the WP7 scratch, not committed) runs the exact argv and environment Tower builds for a
satellite call (`-c core.fsmonitor=false`, the `ISOLATED` set, `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM`,
`GIT_ATTR_NOSYSTEM`, `GIT_OPTIONAL_LOCKS=0`, `GIT_NO_REPLACE_OBJECTS`, `GIT_DIR=.git`, `GIT_WORK_TREE=.`, and for
`touched` a per-call scratch dir with the index copy), unconfined and under `sandbox-exec` with the profile
`confine::profile` writes, alternating the two arms in the same period, N=200 per arm, synthetic repository of 2,000
tracked files with edits and one new file. Wall time includes process start and the scratch dir.

Run 1:

```
git version 2.56.0 (/opt/homebrew/bin/git); N=200 per arm, alternated; 2000 tracked files; load 55.2
touched: diff --name-only: unwrapped median 39.4 ms, p95 88.6; wrapped median 78.3 ms, p95 194.3; paired overhead median 37.5 ms, p95 149.6
touched: ls-files --others: unwrapped median 46.1 ms, p95 128.0; wrapped median 99.6 ms, p95 258.7; paired overhead median 47.8 ms, p95 169.8
has_changes: status: unwrapped median 37.1 ms, p95 86.4; wrapped median 74.8 ms, p95 146.7; paired overhead median 32.1 ms, p95 90.0
keep: update-ref: unwrapped median 26.8 ms, p95 44.3; wrapped median 61.7 ms, p95 124.6; paired overhead median 33.5 ms, p95 88.2
```

Run 2 (after the full test run, same script):

```
git version 2.56.0 (/opt/homebrew/bin/git); N=200 per arm, alternated; 2000 tracked files; load 51.4
touched: diff --name-only: unwrapped median 49.2 ms, p95 126.0; wrapped median 96.0 ms, p95 259.3; paired overhead median 40.3 ms, p95 187.6
touched: ls-files --others: unwrapped median 52.6 ms, p95 108.2; wrapped median 97.9 ms, p95 242.2; paired overhead median 45.6 ms, p95 148.3
has_changes: status: unwrapped median 40.8 ms, p95 69.2; wrapped median 73.4 ms, p95 133.4; paired overhead median 32.0 ms, p95 76.7
keep: update-ref: unwrapped median 28.8 ms, p95 57.1; wrapped median 67.1 ms, p95 141.0; paired overhead median 35.6 ms, p95 107.5
```

The machine was heavily loaded both times (other agents compiling; load average shown, on 10 cores) and could not be
measured idle; load inflates both arms and their spread, so the paired overhead is the number to read: about
**30 to 50 ms median per call (p95 up to about 190 ms) under that load**, the same in both runs. For the one polled
path that is roughly 85 ms of extra wall time per unfinished goal every 15 s, off the async runtime
(`spawn_blocking`). Estimate, not measured: a verification makes a few dozen confined calls, so it would gain on the
order of a second against setup and criteria that take tens of seconds or more. Which calls are polled, and all are wrapped:
- `touched` (two git calls) for each unfinished goal every 15 s (overlap radar, `inner::refresh_touched`);
- `has_changes` only in the storage inventory, on demand;
- nothing else polls git. The brief allowed leaving `touched`/`has_changes` unwrapped if proven non-writing; they are
  wrapped anyway because the cost is a few tens of milliseconds per call every 15 s per goal, and wrapping removes the
  need to prove, for every git version, that `status`/`diff`/`ls-files` never write (`status` refreshes the index when
  it can; WP1 had to add `GIT_OPTIONAL_LOCKS=0` for exactly that).

## Test runs on the final code

Full run of every touched crate on `5542fac` (`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3 cargo test --no-fail-fast -p
tower-git -p tower-store -p tower-core -p tower-supervisor`, exit 0):

| Crate | Target | Result |
|---|---|---|
| tower-core | all 6 suites (lib 140) | 149 passed |
| tower-git | lib | 8 passed |
| tower-git | `evidence_text`, `satellite_hardening`, `sealed_tree`, `workspace`, `write_confinement` | 3, 19, 2, 11, 5 passed |
| tower-store | lib, `evidence_scope`, `perf`, `wal_and_ops` | 39, 7, 2, 2 passed |
| tower-supervisor | lib | 191 passed |
| tower-supervisor | `adversarial` | 8 passed, 1 ignored (ignored on base too) |
| tower-supervisor | `demo`, `evidence`, `evidence_scope`, `flow`, `git_confinement`, `identity`, `isolation`, `loopback_protocols`, `real_pi` | 1, 62, 10, 50, 7, 12, 21, 1, 2 passed |
| tower-supervisor | `perf_verify` | 1 ignored (ignored on base too) |

After that run only test files and a comment changed: `cargo test -p tower-git --lib` (10 passed, the two
`seal_tests` included) and `--test satellite_hardening a_commit_graph` (passed) were rerun, and clippy compiled the
comment. Gates on the tip: `cargo fmt --all --check` clean; `cargo clippy -p tower-git -p tower-core -p tower-store -p
tower-supervisor --all-targets -- -D warnings` clean; `tools/line-limit.sh` passes; `node tools/security-tests.mjs`:
all 118 named tests exist and CI runs them; `pnpm --dir apps/desktop check` (tsc) passes with the regenerated
`src/gen/EventKind.ts`.

## For the integrator

### ADR drafts (docs/15-decision-log.md)

**ADR-24x 封存的是验证器检出里跑过的那棵树：VerifyFinished 记录树，封存时比对 — Accepted（后端演进 WP7；Amends ADR-241）**

背景：F-088。验收时 `seal` 在工作区里解析 `pin^{tree}`，而工作区的对象库 Agent 可写；验证器在自己的检出里跑标准，检出经 fetch
拿到对象（到达时逐个校验哈希）。两边之间没有任何记录相连：封存的树是否就是跑过标准的那棵，只靠 git 对对象库的信任。WP7 的复现尝试里，
松散对象冒名被 git 的提交哈希校验挡住，replace ref 已关，commit-graph 能骗过 diff 但骗不过 `rev-parse` 的剥皮（另立发现）；
没有找到能用的攻击，但路径本身没有保证。

决定：`switch_to_pin` 在检出切到快照后返回 `HEAD^{tree}`；`VerifyFinished` 增加可选字段 `tree`（serde default、ts optional），
验证在切换之后写下的每个 `VerifyFinished` 都带上它。验收读取本快照最近一次通过的 `verify_finished`，有树就交给
`seal_snapshot`/`seal_update_snapshot`；工作区里该快照的树与之不同则拒绝封存（`GitError::NotVerified`），沿用已有提示
“工作区在验证之后发生了变化，请重新验证”。没有树的旧事件（以及没有机器标准、从未建检出的验证）按原行为封存。

备选：
1. 封存时从验证检出取对象、在检出里 commit-tree：检出在验证结束后即删除，而且检出里跑过被测代码，同样不可信。拒绝。
2. 只在封存前重新 fetch 一次并校验：校验的仍是工作区对象库里的东西，与跑过标准的树没有关联。拒绝。
3. 影子 gitdir（ADR-244 备选 3）：根治，但改动大。DEFERRED。

后果：事件多一个可选字段（旧事件、旧数据库、界面不受影响）；工作区对象库被篡改到与验证不一致时，验收被拒而不是封存别的树。

**ADR-24y 证据 diff 读出含 NUL 的测试文件的行 — Accepted（后端演进 WP7）**

背景：F-087。一个 NUL 字节让 git 把文件判为二进制，证据 diff 里没有 hunk（0/0），test_skipped、assertions_removed、
expectations_changed 等哨兵什么也看不到，而 node 照样运行这个文件。

决定：`Git::diff` 先照常解析；凡 git 判为二进制、`holds_tests` 为真（测试路径与 `.rs` 源文件）且扩展名不属于天生二进制的格式
（图片、字体、音视频、压缩包、目标文件、数据库、办公文档等）的文件，用 `--text` 只对这些路径再 diff 一次，把行与计数填回；
该条仍标 `binary: true`，界面照旧显示为二进制文件，风险评估照旧计入“二进制”。

备选：
1. 对测试路径下任何二进制改动发 HIGH 哨兵：图片等夹具的正常改动也会挡住目标，而且说不出改了什么。拒绝。
2. 整个证据 diff 都加 `--text`：真正的二进制文件会以乱码出现在审阅里。拒绝。
3. 只给哨兵单独算一份带 `--text` 的 diff：调用点多（哨兵、指令、特例与 AST 检查），漏一个就又瞎一处。拒绝。

后果：这类文件的 diff 多一次 git 调用（只在出现时）。扩展名之外、恰好放在测试目录里的真二进制文件会被当文本读，哨兵按行判断，
最坏是一条误报。

**ADR-244 implementation notes (amend its text, or note under it):** the root is "the canonical parent plus the final
component, which must be a directory, not a link", computed per call (not recorded at creation): the parent is
Tower's own directory, and a link swapped in after the check fails closed because Seatbelt compares resolved paths
with the literal root. The polled calls are wrapped too (measured above). The unused `git worktree` helpers were
removed rather than given a profile. Commit graphs are read nowhere in the agent's repositories (new finding).

### SECURITY.md rows to add

| Property | Test |
|---|---|
| A link the agent plants at a reflog path in its workspace makes Tower's snapshot, keep and restore fail; no file outside the workspace is appended to | `reflog_links_in_the_workspace_reach_no_file_of_yours` |
| A link at the workspace's `.git/index` (dangling, or to another repository's index) makes restore fail; nothing is created or replaced outside | `index_links_in_the_workspace_reach_no_file_of_yours` |
| The same in the verification checkout for switch_to_pin, reset_tracked and checkout_detached (reflogs and index) | `links_in_the_verification_checkout_reach_no_file_of_yours` |
| Tower's git never runs in a workspace whose directory has been replaced by a link | `a_repository_whose_directory_is_a_link_is_refused` |
| Confinement keeps honest snapshot, keep, restore, diff, revert and verification checkout working, reflogs inside the repository included, in a path with a space and a quote | `honest_goals_still_snapshot_restore_and_verify` |
| A refused write pauses the goal with a visible reason and writes nothing of yours; the snapshot is not verified | `a_planted_reflog_link_pauses_the_goal_and_writes_nothing_of_yours` |
| Code under test cannot hard-link a file of yours into the verification checkout | `code_under_test_cannot_hard_link_a_file_of_yours_into_the_checkout` |
| A commit graph the agent writes cannot make the evidence diff differ from what is sealed | `a_commit_graph_cannot_hide_the_pins_tree_from_the_evidence` |
| A NUL byte does not hide a test file's changed lines from the evidence | `a_test_file_with_a_nul_byte_shows_its_lines` |
| A test weakened behind a NUL byte still holds the goal | `a_test_weakened_behind_a_nul_byte_is_still_seen` |
| Acceptance seals exactly the tree the verifier ran on | `acceptance_seals_the_tree_verification_ran` |
| Sealing refuses a tree other than the verified one, for a first seal and an update | `only_the_tree_verification_ran_is_sealed` |
| Reading and listing the agent's workspace ignore your global git configuration | `reads_of_a_workspace_ignore_your_global_config` |
| With the workspace's `.git` broken, reads never reach a repository above it | `reads_of_a_broken_workspace_never_reach_a_repository_above` |

Bare test names, as `tools/security-tests.mjs` finds a `name` anywhere in the workspace. Files:
`crates/tower-git/tests/write_confinement.rs`, `crates/tower-supervisor/tests/git_confinement.rs`,
`crates/tower-git/tests/satellite_hardening.rs`, `crates/tower-git/tests/evidence_text.rs`,
`crates/tower-git/src/seal_tests.rs`. (The `write_confinement` red tests and the two sandbox tests in
`git_confinement` are `#[cfg(target_os = "macos")]`; CI runs on macOS.) SECURITY.md's sentence "the agent cannot change the git configuration or hooks Tower itself uses"
could gain: "and Tower's own git, in the agent's workspace and the verification checkout, can write only inside that
repository (macOS)". Its Linux/Windows paragraph should add that this confinement is macOS-only.

### CHANGELOG `## [Unreleased]` lines (English)

- Security: Tower's own git, in the agent's workspace and in the verification checkout, now runs under a Seatbelt
  profile that lets it write only inside that repository, so links planted at `.git/logs/...` or `.git/index` can no
  longer make Tower append to, create or replace files of yours (macOS).
- Security: the evidence diff ignores commit graphs in the agent's repositories, which could hide the pinned change
  from review while it was still sealed.
- Fix: a test file with a NUL byte in it no longer hides its changed lines from the sentinels.
- Fix: acceptance seals exactly the tree the verifier ran on and refuses ("the workspace changed after verification")
  when the workspace says otherwise.
- Fix: expanding a hunk's context, `@file` completion and the verifier's file reads no longer read your global git
  configuration or fall through to a repository above a broken workspace.

### docs/17 (Chinese) and README (both languages)

- docs/17 §17.2 tower-git: new `confine.rs` (写受限的 sandbox-exec 包装，ADR-244); `satellite.rs` 的所有调用（含被轮询的
  `touched`、`has_changes`）都受限；`core.commitGraph=false`；`ws_file_at`/`ws_ls_files`/`ws_resolve`；`diff_text`；
  `seal_snapshot`/`seal_update_snapshot` 与 `ToSeal`；去掉了 `add_verify_checkout`/`remove_verify_checkout`。
  事件：`VerifyFinished.tree`（可选）。
- README (security bullets, both languages): add that Tower's own git in the agent's workspace and the verification
  checkout writes only inside that repository (macOS), next to "the agent cannot change the git configuration or hooks
  Tower itself uses".
- No start-up/total KB numbers change (no frontend source changed; `src/gen/EventKind.ts` is a type).

### Other

- Migrations: none. `src/gen` changed: `EventKind.ts` (the optional `tree?: string` on `verify_finished`); `pnpm
  --dir apps/desktop check` passes. No frontend source and no user-visible string changed (the refusal reuses the
  existing "workspace changed after verification" message, Rust side).
- No SECURITY.md-table test was renamed, moved or deleted (`node tools/security-tests.mjs`: all 118 named tests exist
  and CI runs them).

## Known limitations

1. **Not macOS:** `confined` is `Git::command`; links planted in the workspace still redirect Tower's writes on Linux
   and Windows (no Linux backend is wired; Landlock could express the rule; DEFERRED per ADR-244). SECURITY.md must say
   so.
2. **Object-store trust beyond the tree id (not tested here):** F-088's fix ties the sealed tree id to the verified one.
   The verification checkout's own object store is filled by its fetch and then exposed to code under test. Whether
   git re-hashes a tree object when it checks it out was not tested; if it does not, a pack entry planted under a
   *tree* id could make later criteria of the same verification run on other content than the id names (the checkout
   is fresh each verification). The class (agent- or test-writable object stores read by Tower) is what ADR-244's
   shadow gitdir would close; DEFERRED with it.
3. **`/usr/bin/git` (xcrun shim) with a cold cache** prints `couldn't create cache file` on stderr under confinement
   (it tries to write its cache outside the root) but runs git and the call succeeds: stderr noise only. Tower resolves
   the Homebrew git on this machine.
4. **Temp files in `$TMPDIR`:** confinement refuses them. Seen for textconv ("unable to create temp-file: Operation not
   permitted", the issue 8 mutation run); Tower turns textconv and external diff off. Other git features that might
   write there (GPG signing in `commit-tree`, which only the workspace's own config, Tower's and read-only to the agent,
   could ask for) were not tested here; they would fail closed.
5. **`clean_untracked` errors are still ignored** (two sites), as before; a failure leaves files in a checkout that is
   deleted afterwards and writes nothing outside.
6. **Run-start rollback ref:** if `snapshot`/`keep` fail at run start (e.g. a planted reflog link), the run has no
   rollback point, as before (`.ok()?`); verification then pauses with the reason.
7. **Extension list:** a real binary under a test directory with an unlisted extension is read as text for the
   sentinels (worst case one false finding); a test file renamed to a listed extension (`x.test.js` → `x.png`) is read
   as text only through its old name's side of the rename.

## Deferred

- Shadow gitdir (ADR-244 alternative 3), which would also close limitation 2 and F-002's PST-13.
- Linux Landlock equivalent of the confinement.
