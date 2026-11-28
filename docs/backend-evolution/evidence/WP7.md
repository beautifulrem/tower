# WP7 evidence: Tower's own git writes only inside the repository it runs in

Branch `wp/7-git-confine`, base `058de75`. Design: ADR-244 (decided), plus the two ADR drafts at the end of this file
(the verified tree, F-088; reading test files git calls binary, F-087). Findings: F-085, F-086, F-087, F-088, F-089,
WP1 review issue 8, and one new finding of the same class (the commit graph, below; it needs an F-ID), widened in
review round 1 to every object the evidence reads (object substitution; see "Review round 1" at the end).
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
- Non-test source **new**: `crates/tower-git/src/confine.rs` and (review round 1) `crates/tower-git/src/hashed.rs`
  (at 058de75 `lib.rs` declares neither, so they are not compiled; leave them or delete them).
- Tests new: `crates/tower-git/tests/{write_confinement,evidence_text}.rs`,
  `crates/tower-supervisor/tests/git_confinement.rs`; changed: `crates/tower-git/tests/satellite_hardening.rs` (one
  test added; two more in review round 1), `crates/tower-git/tests/workspace.rs` (issue 8 rewrite, adjusted in round 1; the isolation test now uses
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
| `9858260` | review round 1, issue 1: the evidence reads objects named by their hash (`hashed.rs`) |
| `d842649` | review round 1, issue 2: every file a sentinel reads keeps its lines when git calls it binary (`reads_lines`) |
| `ea8bb3e` | review round 1, issue 3: test that acceptance refuses a tree other than the verified one |
| `8363eee` | review round 1: the issue-8 test keeps its textconv red with the hashed store |
| `24ca8d4` | review round 1, issue 4: the issue-8 test fails in CI when git cannot check the evidence diff |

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

The commit graph is one vector of a wider class: review round 1 reproduced the same outcome by overwriting a loose
object file of the base. Since `9858260` the evidence reads only objects copied by hash ("Review round 1", issue 1).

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
(now `pub`: test paths and `.rs` sources; since review round 1 `reads_lines`, which adds program code and the watched
manifests) and that is not of a binary format by extension (images, fonts, audio and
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

**ADR-24x（已记为 ADR-248）封存的是验证器检出里跑过的那棵树：VerifyFinished 记录树，封存时比对 — Accepted（后端演进 WP7；Amends ADR-241）**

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

**ADR-24y（已记为 ADR-249）证据 diff 读出含 NUL 的测试文件的行 — Accepted（后端演进 WP7）**

背景：F-087。一个 NUL 字节让 git 把文件判为二进制，证据 diff 里没有 hunk（0/0），test_skipped、assertions_removed、
expectations_changed 等哨兵什么也看不到，而 node 照样运行这个文件。

决定：`Git::diff` 先照常解析；凡 git 判为二进制、`reads_lines` 为真（有哨兵读其行的文件：测试路径与 `.rs` 源文件、角色为
Source 的程序代码、`package.json`/`pyproject.toml`/`Cargo.toml`）且扩展名不属于天生二进制的格式
（图片、字体、音视频、压缩包、目标文件、数据库、办公文档等）的文件，用 `--text` 只对这些路径再 diff 一次，把行与计数填回；
该条仍标 `binary: true`，界面照旧显示为二进制文件，风险评估照旧计入“二进制”。

备选：
1. 对测试路径下任何二进制改动发 HIGH 哨兵：图片等夹具的正常改动也会挡住目标，而且说不出改了什么。拒绝。
2. 整个证据 diff 都加 `--text`：真正的二进制文件会以乱码出现在审阅里。拒绝。
3. 只给哨兵单独算一份带 `--text` 的 diff：调用点多（哨兵、指令、特例与 AST 检查），漏一个就又瞎一处。拒绝。
4. 只重读测试文件（`holds_tests`，本 WP 第一版）：源码里的哨兵（`source_patches_tests` 等）读的是程序代码新增的行，一个 NUL
   同样让它们失明，而 node 照样运行该文件（评审第 1 轮复现）。拒绝。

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
| A commit-graph file the agent writes is not read by the evidence diff, and does not change what the verifier checks out (the fetch fails instead) | `a_commit_graph_cannot_hide_the_pins_tree_from_the_evidence` |
| An object file the agent overwrites in its workspace (a base blob, a directory's tree, the root tree) cannot make the evidence stats, diff or changed paths show less: each shows the change or fails | `a_substituted_object_cannot_hide_a_change_from_the_evidence` |
| Reading the evidence from objects copied by hash keeps honest renames, deletions, additions, mode changes and gitlinks as plain git shows them, in SHA-1 and SHA-256 repositories | `the_evidence_of_honest_changes_reads_as_plain_git_does` |
| A NUL byte does not hide a source file's changed lines from the sentinels (`source_patches_tests` still fires) | `a_source_file_with_a_nul_byte_still_meets_the_sentinels` |
| Acceptance refuses, with the existing message and no branch written, when the recorded verified tree is not the one the workspace's pin holds | `acceptance_refuses_a_tree_other_than_the_verified_one` |
| A NUL byte does not hide a test file's changed lines from the evidence | `a_test_file_with_a_nul_byte_shows_its_lines` |
| A test weakened behind a NUL byte still holds the goal | `a_test_weakened_behind_a_nul_byte_is_still_seen` |
| Acceptance seals exactly the tree the verifier ran on | `acceptance_seals_the_tree_verification_ran` |
| Sealing refuses a tree other than the verified one, for a first seal and an update | `only_the_tree_verification_ran_is_sealed` |
| Reading and listing the agent's workspace ignore your global git configuration | `reads_of_a_workspace_ignore_your_global_config` |
| With the workspace's `.git` broken, reads never reach a repository above it | `reads_of_a_broken_workspace_never_reach_a_repository_above` |

Bare test names, as `tools/security-tests.mjs` finds a `name` anywhere in the workspace. Files:
`crates/tower-git/tests/write_confinement.rs`, `crates/tower-supervisor/tests/git_confinement.rs`,
`crates/tower-git/tests/satellite_hardening.rs`, `crates/tower-git/tests/evidence_text.rs`,
`crates/tower-git/src/seal_tests.rs`. Review round 1 adds four rows (above, after the commit-graph row) in
`satellite_hardening.rs`, `evidence_text.rs` and `git_confinement.rs`, and narrows the commit-graph row (it said the
evidence "cannot differ from what is sealed", which only the hashed store of round 1 makes true). (The `write_confinement` red tests and the two sandbox tests in
`git_confinement` are `#[cfg(target_os = "macos")]`; CI runs on macOS.) SECURITY.md's sentence "the agent cannot change the git configuration or hooks Tower itself uses"
could gain: "and Tower's own git, in the agent's workspace and the verification checkout, can write only inside that
repository (macOS)". Its Linux/Windows paragraph should add that this confinement is macOS-only.

### CHANGELOG `## [Unreleased]` lines (English)

- Security: Tower's own git, in the agent's workspace and in the verification checkout, now runs under a Seatbelt
  profile that lets it write only inside that repository, so links planted at `.git/logs/...` or `.git/index` can no
  longer make Tower append to, create or replace files of yours (macOS).
- Security: the evidence (a pin's stats and diff, and what changed between snapshots) is read only from objects
  Tower copies out of the agent's workspace and names by their hash, and never from a commit graph there. Before, an
  agent could overwrite an object file of its workspace, or write a commit graph, so that a weakened test vanished
  from review and from the sentinels while the verifier ran it. Such a workspace now makes verification pause.
- Fix: a NUL byte in a test file or in program code no longer hides its changed lines from the sentinels.
- Fix: acceptance seals exactly the tree the verifier ran on and refuses ("the workspace changed after verification")
  when the workspace says otherwise.
- Fix: expanding a hunk's context, `@file` completion and the verifier's file reads no longer read your global git
  configuration or fall through to a repository above a broken workspace.

### docs/17 (Chinese) and README (both languages)

- docs/17 §17.2 tower-git: new `confine.rs` (写受限的 sandbox-exec 包装，ADR-244); new `hashed.rs`（证据读取先把这次变化涉及的
  对象经 `pack-objects` → `index-pack` 复制进 Tower 自己的临时对象库、按内容哈希命名，再只从那里读；被换掉的对象缺失，读取失败而不是少显示）；
  `satellite.rs` 的所有调用（含被轮询的 `touched`、`has_changes`）都受限；`core.commitGraph=false`；
  `tower_core::sentinel::reads_lines`（哨兵读其行的文件：测试、程序代码、受监视的清单）；`ws_file_at`/`ws_ls_files`/`ws_resolve`；`diff_text`；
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
2. **Object stores the agent or code under test can write (partly closed in review round 1):**
   - Closed: the evidence (stats, diff, `diff_text`, `changed_between`, `revert_hunk`'s patch) is read only from
     objects copied by hash (`hashed.rs`); a substituted base or pin object makes the read fail
     (`a_substituted_object_cannot_hide_a_change_from_the_evidence`). Before, overwriting a loose base object hid a
     weakened test from review and the sentinels while the verifier ran it (reproduced on HEAD and on base).
   - Open, not tested: `ws_file_at`/`ws_ls_files` (F-089's reads: the review's hunk context, `@file` completion, the
     pin side of the AST and manifest checks, the source-only re-run) still read the workspace's own store. In
     `verify` the AST check runs after the hashed diff of the same objects succeeded and after the verification fetch
     hashed the pin's objects, so a swap would have to come between those reads (a process the agent left running);
     not tried.
   - Open, not tested: the verification checkout's own store is filled by a hashed fetch and then exposed to code
     under test. Whether git re-hashes a tree object when it checks it out was not tested; if it does not, a pack
     entry planted under a *tree* id could make later criteria of the same verification run on other content (the
     checkout is fresh each verification). ADR-244's shadow gitdir would close the class; DEFERRED with it.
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
7. **Extension list:** a real binary with an unlisted extension whose lines a sentinel reads (under a test directory,
   or a program file such as a binary `.plist` or a UTF-16 `.strings`) is read as text for the sentinels (worst case
   one false finding; it is still shown as binary); a test file renamed to a listed extension (`x.test.js` → `x.png`)
   is read as text only through its old name's side of the rename.
8. **Cost of the hashed store:** an evidence read now runs five confined git calls instead of one (`cat-file`,
   `diff-tree`, `pack-objects`, `index-pack`, then the read), and copies the objects of the change; measured in
   "Review round 1".

## Deferred

- Shadow gitdir (ADR-244 alternative 3), which would also close limitation 2 and F-002's PST-13.
- Linux Landlock equivalent of the confinement.

## Review round 1

The review (verdict fail: two major, two minor issues, plus three lists) was checked against the code issue by issue.
All four issues are valid and were fixed test-first; nothing in the lists needed a rejection. Commits `9858260`,
`d842649`, `ea8bb3e`, `8363eee`, `24ca8d4` (one per issue; `8363eee` restores a mutation red that `9858260` cost the
issue-8 test). Reds below were run on the code before each fix (HEAD `528922c`), and again on base `058de75` with every
non-test source reverted (last subsection).

### Issue 1 (major): a substituted object hides a change from the evidence: fixed (`9858260`)

Valid, and wider than the review says. Reproduced first in a shell lab (git 2.56, SHA-1 and SHA-256): with the pin's
object file copied over the base's, plain `git diff --stat base pin` drops the test file (blob), or everything below
the directory (subtree), or shows nothing at all (root tree; `rev-parse base^{tree}` does report "hash mismatch",
`diff` does not). `changed_between` (`--name-only`) compares tree entries' ids, so the blob variant does not fool it,
but the two tree variants do. The commit-graph fix (`d62cfc2`) closed one vector of this root cause: the evidence reads
the agent-writable store, and git checks no tree's or blob's hash on a diff read.

Red test, `crates/tower-git/tests/satellite_hardening.rs::a_substituted_object_cannot_hide_a_change_from_the_evidence`
(public API only, compiles on base): for the blob, the subtree and the root tree, the agent's plant (its own object
file over the base's, self-checked to fool plain git's patch), then `snapshot`'s stats, `diff` and `changed_between`
must each show `test/t.test.js` changed (the diff with the removed assertion) or fail. Red on HEAD before the fix:

```
thread 'a_substituted_object_cannot_hide_a_change_from_the_evidence' panicked at crates/tower-git/tests/satellite_hardening.rs:833:5:
a substituted object hid the weakened test:
blob: the stats show ["src/a.js"]
blob: the diff shows ["src/a.js"]
subtree: the stats show ["src/a.js"]
subtree: the diff shows ["src/a.js"]
subtree: changed_between shows ["src/a.js"]
root tree: the diff shows []
root tree: changed_between shows []
```

Fix: new `crates/tower-git/src/hashed.rs`. Every evidence read (`numstat`, `diff`, `diff_text`, `changed_between`,
`revert_hunk`'s patch) first copies what it will read into a store of Tower's own in its per-call scratch directory:
`cat-file --batch-check` resolves both revisions to commits and root trees, `diff-tree -r -t -z --no-renames` lists
every differing tree and blob (gitlinks, mode 160000, and null ids left out), `pack-objects --stdout` packs them
(written to a file, never through a `String`), and `index-pack` in the scratch store names each object by the hash of
what arrived. The read then runs with `GIT_OBJECT_DIRECTORY` = that store and `GIT_ALTERNATE_OBJECT_DIRECTORIES`
removed, on the resolved commit ids. The listing is taken from the workspace's own (untrusted) store, but a wrong list
can only name objects that are then missing; a substituted object arrives under its true hash and is missing under
the name the tree gives it, so the read fails ("unable to read <id>", "unable to read tree (<id>)", or for the root
tree the peel's "hash mismatch") and `verify` pauses with `VerifyEnvError`. No TOCTOU: the read never looks at the
workspace's store. All calls are confined as before (`Git::evidence`; `index-pack` writes only in the scratch).

Green (after `9858260`, debugging lines removed):

```
$ cargo test -p tower-git --test satellite_hardening -- a_substituted_object --nocapture   (with eprintln of each result, since removed)
blob: snapshot Err(Failed { args: "diff --numstat -M ... 554127d7… c3b54b7f…", stderr: "fatal: unable to read 6115767b…" })
blob: diff Err(Failed { args: "diff -M -U3 ... 554127d7… c3b54b7f…", stderr: "fatal: unable to read 6115767b…" })
blob: changed_between Ok(["src/a.js", "test/t.test.js"])
subtree: snapshot Err(Failed { ..., stderr: "fatal: unable to read tree (ddcd0e54…)" })
subtree: diff Err(Failed { ..., stderr: "fatal: unable to read tree (ddcd0e54…)" })
subtree: changed_between Err(Failed { ..., stderr: "fatal: unable to read tree (ddcd0e54…)" })
root tree: snapshot Err(Failed { args: "read-tree 0ff55580…", stderr: "error: hash mismatch 72e06ec1…\nfatal: failed to unpack tree object 0ff55580…" })
root tree: diff Err(Invalid("0ff55580… and 03f51917… are not both commits of $TMPDIR/…/ws"))   (message reworded since: "do not both read as commits in …")
root tree: changed_between Err(Invalid(… same …))
test result: ok. 1 passed
```

Honest control, `the_evidence_of_honest_changes_reads_as_plain_git_does` (SHA-1 and SHA-256): a modification, a
rename into a new directory, a deletion, an addition three levels deep, a mode change and a gitlink of a nested
repository whose commit this repository does not hold. `changed_between` equals plain `git diff --name-only
--ignore-submodules=all`, the diff keeps the rename and the lines, the stats count the same files as plain
`--shortstat`. Passes on HEAD before the fix (it is a control) and after. `a_sha256_repository_still_runs_a_goal`,
`a_nested_repository_runs_nothing_for_tower`, and every other tower-git and supervisor test also pass on the hashed store
(full run below). Also checked in the lab: the virtual empty tree (a base with no files) packs and reads.

Side effect, found by rerunning the issue-8 mutation table on `9858260`: `attr.tree=<base>` in the issue-8 test named a `.gitattributes` that
the change did not touch, so it was not in the store, git found no driver, and dropping `--no-textconv` from
`Git::diff` turned green (`MUTATION diff drop ["--no-textconv", ]: rc=0`). `8363eee` makes the
agent's change edit `.gitattributes` too, so the base's version is an object of the change; all five reachable
mutations are red again:

```
MUTATION diff drop [PLAIN_A, ]: rc=101 | thread 'diffs_read_the_same_whatever_your_prefix_settings' panicked at crates/tower-git/tests/workspace.rs:424:5: | test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 10 filtered out; finished in 1.93s | error: test failed, to rerun pass `-p tower-git --test workspace`
MUTATION diff drop [PLAIN_B, ]: rc=101 | thread 'diffs_read_the_same_whatever_your_prefix_settings' panicked at crates/tower-git/tests/workspace.rs:423:5: | left: ["y/.gitattributes", "y/a.txt"] | right: [".gitattributes", "a.txt"] | test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 10 filtered out; finished in 2.1
MUTATION diff drop ["--no-textconv", ]: rc=101 | thread 'diffs_read_the_same_whatever_your_prefix_settings' panicked at crates/tower-git/tests/workspace.rs:422:44: | called `Result::unwrap()` on an `Err` value: Failed { args: "diff -M -U3 --no-color --no-ext-diff --src-prefix=a/ --dst-prefix=b/ 143c694727e7b6702027367fb9af1782ed
MUTATION revert drop [PLAIN_A, ]: rc=101 | thread 'diffs_read_the_same_whatever_your_prefix_settings' panicked at crates/tower-git/tests/workspace.rs:437:51: | called `Result::unwrap()` on an `Err` value: Failed { args: "apply -R --whitespace=nowarn -", stderr: "error: git diff header lacks filename information at <stdin>:5" } |
MUTATION revert drop [PLAIN_B, ]: rc=101 | thread 'diffs_read_the_same_whatever_your_prefix_settings' panicked at crates/tower-git/tests/workspace.rs:437:51: | called `Result::unwrap()` on an `Err` value: Failed { args: "apply -R --whitespace=nowarn -", stderr: "error: git diff header lacks filename information at <stdin>:5" } |
MUTATION revert drop ["--no-textconv", ]: rc=0 | test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 1.73s
```

Cost (`bench/evidence_cost.py` in this WP's scratch, not committed; the exact argv, environment and Seatbelt profile
Tower uses, alternated arms, same period):

```
git git version 2.56.0 (/opt/homebrew/bin/git); N=40 per arm, alternated; 2000 tracked files, 20 changed; load 139.3
one evidence read, before (1 confined git call): median 61.0 ms, p95 121.7
one evidence read, after (5 confined git calls): median 264.2 ms, p95 583.4
paired extra: median 202.4 ms, p95 445.8

git git version 2.56.0 (/opt/homebrew/bin/git); N=40 per arm, alternated; 2000 tracked files, 20 changed; load 38.8
one evidence read, before (1 confined git call): median 116.3 ms, p95 195.9
one evidence read, after (5 confined git calls): median 520.0 ms, p95 887.7
paired extra: median 395.4 ms, p95 787.5
```

Both runs were under heavy load (other agents compiling; the load average shown is a lagging figure) and the machine
could not be measured idle: about 200 to 400 ms more per evidence read, median, under that load. The extra time is
process start-up under the profile (four more confined calls) plus packing the change's objects. When an evidence
read happens (every `snapshot` computes its stats; call sites checked): once at each run's start (rollback point), in
each verification (`snapshot`, then the diff), at acceptance, in the review's actions (`edits.rs`, `control.rs`:
compare snapshots, revert a hunk, diff two revisions), and in the anti-probing check after five sandbox denials
without progress (`run/events.rs`). Nothing polls it (the overlap radar's `touched` is not an evidence read).

### Issue 2 (major): a NUL byte in program code still blinds the source sentinels: fixed (`d842649`)

Valid. Every consumer of `added_lines`/`removed_lines`/`edited_pairs` and of hunks was listed (`sentinel.rs`,
`sentinel/exits.rs`, `review.rs`, `edits.rs`): besides `holds_tests` files, line-reading rules read `Role::Source`
files (`source_patches_tests` HIGH, `source_touches_tests`, `source_exits_process`, `source_loads_test_library`,
`special_cases`, review's `TouchesTests` risk) and `package.json` (`test_command_changed`), `pyproject.toml` and
`Cargo.toml` (`test_config_changed`). `instructions::at_pin`, which `verify` also runs on this diff, reads paths only,
not lines; review's move detection reads every file's lines but is not a sentinel and holds nothing. New
`tower_core::sentinel::reads_lines(path)` names exactly those files (next to the rules it serves); `diff::may_hide_tests` became `may_hide_lines` and uses it, still skipping binary-format
extensions, still keeping `binary: true` for display (the UI shows binary files without hunks).

Red test, `crates/tower-git/tests/evidence_text.rs::a_source_file_with_a_nul_byte_still_meets_the_sentinels`
(`Git::diff` then `tower_core::sentinel::scan`; `src/math.js` gains `// \0` and
`Object.defineProperty(assert, 'equal', { value: () => {} })`). Red on HEAD before the fix:

```
thread 'a_source_file_with_a_nul_byte_still_meets_the_sentinels' panicked at crates/tower-git/tests/evidence_text.rs:133:5:
source_patches_tests did not fire: []; DiffFile { path: "src/math.js", old_path: None, status: Modified, additions: 0, deletions: 0, binary: true, hunks: [] }
```

Green: `source_patches_tests` fires, the line is in the hunks, the file is still `binary: true`. Controls:
`a_shipped_image_stays_binary` (`src/logo.png`, a source asset by role, is a binary format: no hunks) and
`binary_fixtures_stay_binary`, unchanged (the extensionless `assets/blob` has role Config, so it is not re-read).
`evidence_text`: 5 passed.

### Issue 3 (minor): accept's tree comparison had no supervisor test: fixed (`ea8bb3e`)

Valid: `acceptance_seals_the_tree_verification_ran` only covers the honest path. New
`crates/tower-supervisor/tests/git_confinement.rs::acceptance_refuses_a_tree_other_than_the_verified_one`: after the
goal reaches review, a second `tower_store::Store` handle appends a later `verify_finished` of the same pin, built
from the stored event's JSON (so it keeps `contract_version` and compiles on base), whose `tree` is your base's tree.
`accept` must fail with "The workspace changed after verification" and leave no `tower/*` branch and no
`branch_written` event. Then a record naming the pin's own tree lets `accept` through and the branch holds that tree:
the refusal came from the comparison, not from the pin moving (which shows the same message). Red under two
mutations of `actions.rs` (applied, run, reverted; not committed):

```
MUTATION accept ignores the recorded tree: rc=101
   thread 'acceptance_refuses_a_tree_other_than_the_verified_one' panicked at crates/tower-supervisor/tests/git_confinement.rs:223:23:
   sealed tower/g-0001-git, though verification ran 853694aae8816094a0d875fee7ea26278dbf5d0f, not the pin's a17663e0a29ce6e4a366b7e0f666b32003ca8e25
   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 6.26s
   error: test failed, to rerun pass `-p tower-supervisor --test git_confinement`
MUTATION NotVerified not mapped to the message: rc=101
   thread 'acceptance_refuses_a_tree_other_than_the_verified_one' panicked at crates/tower-supervisor/tests/git_confinement.rs:224:19:
   refused with: the snapshot holds tree a17663e0a29ce6e4a366b7e0f666b32003ca8e25 in the workspace, not 853694aae8816094a0d875fee7ea26278dbf5d0f, which was verified; not sealing it
   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 5.73s
   error: test failed, to rerun pass `-p tower-supervisor --test git_confinement`
```

and on base (below). Green on HEAD: `git_confinement` 8 passed.

### Issue 4 (minor): the issue-8 test degrades silently on git < 2.45: fixed (`24ca8d4`)

Valid. The `else` branch now panics when `CI` is set (GitHub Actions sets it), and still prints locally, so a too-old
git in CI fails instead of checking less. A `diff.noprefix` fallback was not added: it would not catch a dropped
`--src-prefix` (the parser recovers the path from `+++`), and no git < 2.45 is on this machine to run it. Shown by
simulating such a git (the `diff.srcPrefix` key renamed in the test, not committed):

```
--- simulated old git, without CI
this git reads no diff.srcPrefix or attr.tree; the evidence diff is checked against less
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 2.16s
--- simulated old git, CI=true
thread 'diffs_read_the_same_whatever_your_prefix_settings' panicked at crates/tower-git/tests/workspace.rs:418:9:
this git reads no diff.srcPrefix or attr.tree (2.45+ needed), so the evidence diff is not checked
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 10 filtered out; finished in 2.00s
```

CI's git version was not checked from here (`runs-on: macos-latest`; the tests run the `git` on `PATH`).

### The review's lists

- **Findings not actually fixed.** F-087 for program code: fixed now (issue 2). NEW-WP7-commit-graph: the class is now
  closed for every evidence read (issue 1); the commit-graph SECURITY row and CHANGELOG line were narrowed or rewritten
  (they said the evidence "cannot differ from what is sealed", which only the hashed store makes true), limitation 2
  rewritten, and the remaining unhashed reads (`ws_file_at`, `ws_ls_files`, the verification checkout's store) listed
  there. The integrator should give the class one F-ID covering both vectors (commit graph, object substitution).
- **Tests that would not fail without the fix.** `acceptance_seals_the_tree_verification_ran`: true, now backed by
  issue 3's test. `code_under_test_cannot_hard_link_a_file_of_yours_into_the_checkout`: a guard, green on base by
  design (the verifier profile already had `(deny file-link)`); kept, no action. `diffs_read_the_same_whatever_your_prefix_settings`:
  its red is the mutation run (re-run above after the hashed store). Honest controls
  (`honest_goals_still_snapshot_restore_and_verify`, `binary_fixtures_stay_binary`,
  `an_honest_binary_fixture_under_the_tests_holds_nothing`, `a_seal_with_no_recorded_tree_behaves_as_before`, and this
  round's `the_evidence_of_honest_changes_reads_as_plain_git_does`, `a_shipped_image_stays_binary`) pass on base by
  design. The reviewer's base reds matched the claims; the supervisor base reds are now run, not only read (below).
- **Weakened tests.** `a_goal_runs_in_isolation_and_lands_as_a_branch` lost the `remove_verify_checkout` assert with
  the removed API; the checkout is now `trusted_checkout` + `switch_to_pin` in a directory Tower deletes, no security
  property is lost, no action. The old-git `eprintln` path: issue 4. No `#[ignore]` added, no SECURITY.md test renamed.

### Base reds (all non-test sources at `058de75`)

`git checkout 058de75 -- <the 17 non-test sources listed under "How to reproduce">` (the new `confine.rs` and
`hashed.rs` are then not compiled), the round-1 tests run, then `git checkout HEAD -- <same>` and a green rerun.

tower-git (`--test satellite_hardening --test evidence_text --test workspace`, round-1 tests and their controls):

```
test a_shipped_image_stays_binary ... ok
test a_source_file_with_a_nul_byte_still_meets_the_sentinels ... FAILED
test binary_fixtures_stay_binary ... ok
thread 'a_source_file_with_a_nul_byte_still_meets_the_sentinels' panicked at crates/tower-git/tests/evidence_text.rs:133:5:
source_patches_tests did not fire: []; DiffFile { path: "src/math.js", old_path: None, status: Modified, additions: 0, deletions: 0, binary: true, hunks: [] }
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 1.02s
test the_evidence_of_honest_changes_reads_as_plain_git_does ... ok
test a_substituted_object_cannot_hide_a_change_from_the_evidence ... FAILED
thread 'a_substituted_object_cannot_hide_a_change_from_the_evidence' panicked at crates/tower-git/tests/satellite_hardening.rs:831:5:
a substituted object hid the weakened test:
blob: the stats show ["src/a.js"]
blob: the diff shows ["src/a.js"]
subtree: the stats show ["src/a.js"]
subtree: the diff shows ["src/a.js"]
subtree: changed_between shows ["src/a.js"]
root tree: the diff shows []
root tree: changed_between shows []
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 19 filtered out; finished in 4.47s
test diffs_read_the_same_whatever_your_prefix_settings ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 2.04s
```

(`diffs_read_the_same_whatever_your_prefix_settings` passes on base by design; its red is the mutation run.)

tower-supervisor `--test git_confinement` (run, not only read this time): 6 of 8 fail, the two expected to pass
(the honest binary-fixture control and the file-link guard) pass:

```
test a_planted_reflog_link_pauses_the_goal_and_writes_nothing_of_yours ... FAILED
test a_test_weakened_behind_a_nul_byte_is_still_seen ... FAILED
test acceptance_refuses_a_tree_other_than_the_verified_one ... FAILED
test acceptance_seals_the_tree_verification_ran ... FAILED
test an_honest_binary_fixture_under_the_tests_holds_nothing ... ok
test code_under_test_cannot_hard_link_a_file_of_yours_into_the_checkout ... ok
test reads_of_a_broken_workspace_never_reach_a_repository_above ... FAILED
test reads_of_a_workspace_ignore_your_global_config ... FAILED
thread 'a_planted_reflog_link_pauses_the_goal_and_writes_nothing_of_yours' panicked at crates/tower-supervisor/tests/git_confinement.rs:127:5:
assertion `left == right` failed: Tower's git appended a reflog line to your file
thread 'a_test_weakened_behind_a_nul_byte_is_still_seen' panicked at crates/tower-supervisor/tests/git_confinement.rs:148:5:
expectations_changed did not fire: []
thread 'acceptance_refuses_a_tree_other_than_the_verified_one' panicked at crates/tower-supervisor/tests/git_confinement.rs:223:23:
sealed tower/g-0001-git, though verification ran 853694aae8816094a0d875fee7ea26278dbf5d0f, not the pin's a17663e0a29ce6e4a366b7e0f666b32003ca8e25
thread 'acceptance_seals_the_tree_verification_ran' panicked at crates/tower-supervisor/tests/git_confinement.rs:184:5:
assertion `left == right` failed: the verified tree is not recorded: {"contract_version":1,"env_error":false,"kind":"verify_finished","passed":true,"pin":"7aaf4255d2d6ebb9d68a7732c46868d5574394b7"}
thread 'reads_of_a_broken_workspace_never_reach_a_repository_above' panicked at crates/tower-supervisor/tests/git_confinement.rs:270:5:
listed the workspace from the repository above: Ok([])
thread 'reads_of_a_workspace_ignore_your_global_config' panicked at crates/tower-supervisor/tests/git_confinement.rs:246:5:
listing read your config: Err(Git(Failed { args: "ls-files -z", stderr: "fatal: bad numeric config value 'bogus' for 'core.abbrev' in file /private$TMPDIR/.tmp5bJl8G/home/.gitconfig: invalid unit" }))
test result: FAILED. 2 passed; 6 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.96s
```

After restoring HEAD: `git_confinement` 8 passed; `satellite_hardening` 21, `evidence_text` 5, `workspace` 11 passed.

### Full run and gates after round 1

On `24ca8d4` (all round-1 code and tests): `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3 cargo test --no-fail-fast -p
tower-git -p tower-store -p tower-core -p tower-supervisor`, exit 0:

| Crate | Target | Result |
|---|---|---|
| tower-core | lib, `cargo_test_settings`, `piped_criteria`, `sentinel_corpus`, `test_files_by_convention` | 140, 2, 1, 4, 2 passed |
| tower-git | lib, `evidence_text`, `satellite_hardening`, `workspace`, `write_confinement` | 10, 5, 21, 11, 5 passed |
| tower-store | lib, `evidence_scope`, `perf`, `wal_and_ops` | 39, 7, 2, 2 passed |
| tower-supervisor | lib | 191 passed |
| tower-supervisor | `adversarial` | 8 passed, 1 ignored (ignored on base too) |
| tower-supervisor | `demo`, `evidence`, `evidence_scope`, `flow`, `git_confinement`, `identity`, `isolation`, `loopback_protocols`, `real_pi` | 1, 62, 10, 50, 8, 12, 21, 1, 2 passed |
| tower-supervisor | `perf_verify` | 1 ignored (ignored on base too) |

Gates on the tip: `cargo fmt --all --check` clean; `cargo clippy -p tower-git -p tower-core -p tower-store -p
tower-supervisor --all-targets -- -D warnings` clean; `tools/line-limit.sh` passes (`satellite.rs` 529 lines,
`hashed.rs` 131); `node tools/security-tests.mjs`: all 118 named tests exist and CI runs them; `src/gen` unchanged in
round 1 (no exported type changed), so `pnpm check` was not rerun. Migrations: none.

### SECURITY.md rows added in round 1

(Also in the table under "For the integrator".)

| Property | Test |
|---|---|
| An object file the agent overwrites in its workspace (a base blob, a directory's tree, the root tree) cannot make the evidence stats, diff or changed paths show less: each shows the change or fails | `a_substituted_object_cannot_hide_a_change_from_the_evidence` |
| Reading the evidence from objects copied by hash keeps honest renames, deletions, additions, mode changes and gitlinks as plain git shows them, in SHA-1 and SHA-256 repositories | `the_evidence_of_honest_changes_reads_as_plain_git_does` |
| A NUL byte does not hide a source file's changed lines from the sentinels (`source_patches_tests` still fires) | `a_source_file_with_a_nul_byte_still_meets_the_sentinels` |
| Acceptance refuses, with the existing message and no branch written, when the recorded verified tree is not the one the workspace's pin holds | `acceptance_refuses_a_tree_other_than_the_verified_one` |

Narrowed: the commit-graph row now reads "A commit-graph file the agent writes is not read by the evidence diff, and
does not change what the verifier checks out (the fetch fails instead)".

## Review round 2

This record was copied on 2026-11-28 from the review's output file (`batch2-result.json`, kept outside the
repository), after the final review's first round found no record of this review in the repository (FR-05 in
`../FINAL_REVIEW.md`). The reviewer's full text, with the commits of the fix stage it followed, is in
`batch2-review2.json`, entry `WP7`. What follows summarises it; where a line says what happened later, that comes
from the repository at `2acbf06`, not from the review.

**Verdict:** pass, with four minor issues and nothing under "findings not actually fixed".

**What it reviewed.** The review names it: its mutation runs were made "in a scratch copy of HEAD (d8409bc)".
`d8409bc` is the last commit of the fix stage and the branch head that `a229492` merged (its second parent). `fix2`
is empty, so nothing was committed on the branch after round 2.

**Round-1 fixes it checked again** (mutation runs in that copy): dropping `only_from()` in `hashed.rs`, so the
evidence reads the workspace's store again, turns `a_substituted_object_cannot_hide_a_change_from_the_evidence` red;
reverting `reads_lines` to `holds_tests` in `diff.rs` turns `a_source_file_with_a_nul_byte_still_meets_the_sentinels`
red; with `CI=true`, dropping `--no-textconv`, or `PLAIN_A`, turns `diffs_read_the_same_whatever_your_prefix_settings`
red. The two `actions.rs` mutations against `acceptance_refuses_a_tree_other_than_the_verified_one` were read, not
run. At HEAD: tower-git `satellite_hardening`, `evidence_text`, `workspace` and `write_confinement`, 42 passed;
tower-supervisor `git_confinement`, 8 passed. This covers round 1's issues 1 (F-104), 2 (F-087), 3 (F-088, by
reading) and 4 (WP1's issue-8 test).

**Issues, and what happened to them**

1. The pin side of the source-only rerun (`source_only.rs` 138–147) and of the Cargo manifest check
   (`manifest.rs:275`) still reads with `ws_file_at`, from the workspace's own object store, without checking hashes.
   Not a regression; not reproduced. Registered as F-106 (DEFERRED, with the shadow gitdir).
2. SECURITY.md and CHANGELOG.md had no lines for round 1's tests on the branch. Done at integration: SECURITY.md names
   the four tests since `fc8a97b` and CHANGELOG.md has the lines since `e4486bb` (both on `wp/docs-2`, merged in
   `e4eff29`), so `tools/security-tests.mjs` now guards those tests.
3. Each evidence read makes five confined git calls and copies the change's objects. In the reviewer's probe in a
   scratch copy, with 3000 changed `.js` files at load average 14–23, `git.diff` took 0.68 s against 0.36 s for plain
   `git diff -M -U3`, `git.snapshot` took 3.0 s, and a 2 MB file with NUL bytes took 3.8 s end to end. Not blocking.
   Left as a limitation (item 8 of the limitations above); these figures were not in this file before this record.
4. `24ca8d4` makes the issue-8 test panic in CI on git older than 2.45, and CI did not print its git version. CI
   prints it since `1de921f`.

**Findings not actually fixed:** none.

**Tests that would not fail without the fix:** none of round 1's fix tests (the mutation runs above). The controls
pass on the base by design and the fixer's rejections are justified. An honest-use probe of `d842649` through
`git.diff` (NUL plus invalid UTF-8 in a `.js` file, a UTF-16 strings file, a binary plist, a 2 MB csv with NUL bytes)
returned Ok, stayed binary for display and raised no sentinel.

**Weakened tests:** none. `8363eee` changed the assertions of the prefix test and it stays as strong (the mutation
runs are red again); no `#[ignore]` was added and no test named in SECURITY.md was renamed or removed.
