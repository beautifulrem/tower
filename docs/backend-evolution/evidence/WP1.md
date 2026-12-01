# WP1 evidence: Tower's own git stops trusting agent-writable repository state

Branch `wp/1-git`, base `41f6658`. Design: ADR-241. Findings: F-001 to F-006 (and F-079, which the integrator
handles in SECURITY.md). Machine: macOS, git 2.56.0 (Homebrew, the one the tests resolve) and Apple git 2.54.0
(`/usr/bin/git`, checked by hand for the sha fetch). Apple git 2.39 was not available and is **untested**. No option
used is newer than 2.29 (`--no-write-fetch-head`); `GIT_CONFIG_GLOBAL` is 2.32, protocol v2 2.18,
`merge-tree --write-tree` (already used) 2.38.

## How to reproduce the reds (independent checker)

- Non-test sources **modified** (revert with `git checkout 41f6658 -- <path>`): `crates/tower-git/src/lib.rs`,
  `crates/tower-git/Cargo.toml`, `crates/tower-git/src/diff.rs` (review round),
  `crates/tower-supervisor/src/verify/bench.rs` (review round, one line).
- Non-test sources **new** (delete; at 41f6658 `lib.rs` does not declare the module, so it is simply not compiled):
  `crates/tower-git/src/satellite.rs`.
- Tests: `crates/tower-git/tests/satellite_hardening.rs` (new, 18 tests), `crates/tower-git/tests/workspace.rs` (one
  test rewritten, see F-002), `crates/tower-supervisor/tests/evidence.rs` (one new flow test, review round).
- Run: `CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3 cargo test -p tower-git --no-fail-fast` and
  `cargo test -p tower-supervisor --test evidence held_out_names_leave_no_trace_in_the_verification_checkout`.

Done here exactly that way after the review round (all four sources reverted, `satellite.rs` moved away): of the 18
`satellite_hardening` tests, 15 fail on base. Three pass on base by design, because they guard regressions the WP1
design would otherwise introduce (each is red on the WP1 commit that introduced the regression, see below):
`local_files_only_your_global_excludes_ignore_stay_out_of_the_pin` (F-003), `a_shallow_repository_still_runs_a_goal`
(F-005) and `a_sha256_repository_still_runs_a_goal` (review round). The new flow test
`held_out_names_leave_no_trace_in_the_verification_checkout` also passes on base (it guards a regression of `932f970`)
and fails on `256f27d`. All 11 existing `workspace.rs` tests pass on base and on HEAD.

Supervisor source: one line in `verify/bench.rs` (review round, issue 1). No ts-rs type changed (`src/gen`
untouched), no frontend file, no user-visible string.

## Commits

| Commit | What |
|---|---|
| `c760e29` | test: the ten red regression tests (all fail on 41f6658) |
| `1be4ecf` | refactor: move workspace-side git from `lib.rs` (775 lines) into `satellite.rs`, verbatim |
| `3c4613a` | fix F-002 (replace refs): `GIT_NO_REPLACE_OBJECTS=1` on every Tower git |
| `08a1af0` | fix F-001: agent's config view for git in agent-writable directories |
| `f23e911` | fix F-002 (attributes): evidence diffs read no agent-writable attributes; refuse non-empty `.git/info/attributes` |
| `932f970` | fix: copied local files stay out of snapshots (guard for the excludes change), with its test |
| `32044f9` | fix F-003: snapshot index seeded with `read-tree <base>` |
| `17886d7` | fix F-004: per-call index in a Tower-owned temp dir; empty-tree refusal; ref-lock wait |
| `05c5787` | fix F-005: workspaces and verification checkouts hold only the base history |
| `c551649` | fix F-006: integration compares the goal's whole change |
| `a8657b6` | fix (extra, same class): no `FETCH_HEAD` written into agent-writable repositories, with its red test |
| `7ca8040` | docs: this file (first version) |
| `b85be91` | test: a shallow clone of your repository still runs a goal (fails after `05c5787`, passes on 41f6658) |
| `e204316` | fix: `--update-shallow` on the base fetch (regression of `05c5787`) |
| `256f27d` | docs: this file (second version) |
| `6a01d70` | test: red tests for the review's issues 1, 2 and 4; FETCH_HEAD test renamed |
| `4ecf48c` | fix (review 1): held-out copies write no `.git/info/exclude` line |
| `51db92b` | fix (review 2): `diff::parse` unquotes before stripping `a/` `b/`; `core.quotePath=false` |
| `189c745` | fix (review 4a): workspace and verification checkout in your repository's object format |
| `1b16862` | fix (review 4b): a failed preparation removes the directory it made |
| `a4c1a3c` | test: polling writes no index through a planted link (found probing review 3) |
| `e0f17c8` | fix: `GIT_OPTIONAL_LOCKS=0`; `touched` reads a copy of the agent's index |

Each fix commit is separately revertible; after each one only the tests of later findings stayed red (checked at
every step with `cargo test -p tower-git --no-fail-fast`).

## F-001 (SEC-01 + CRIT-LFS): nested-repo filter and your global LFS filter run by Tower's unsandboxed git

- Red tests (`crates/tower-git/tests/satellite_hardening.rs`): `a_nested_repository_runs_nothing_for_tower`,
  `filters_in_your_global_config_never_run_on_the_agents_files` (synthetic `$HOME/.gitconfig` with
  `filter.lfs.clean/smudge` that touch a marker; agent writes `.gitattributes` `t.js filter=lfs` and `.lfsconfig`).
- Red on 41f6658:
  ```
  a_nested_repository_runs_nothing_for_tower: Tower's git ran the nested repository's filter outside the sandbox
    left: ["touched (the background refresh) ran nested-clean", "has_changes (the dirty check) ran nested-clean"]
  filters_in_your_global_config_never_run_on_the_agents_files: Tower's git ran your LFS filter on the agent's files outside the sandbox
    left: ["touched (the background refresh) ran lfs-clean", "snapshot ran lfs-clean",
           "switch_to_pin (the verification checkout) ran lfs-smudge"]
  ```
- Fix (`08a1af0`, `satellite.rs` `isolated()`/`satellite()`): every git Tower runs in a workspace or verification
  checkout gets `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_ATTR_NOSYSTEM=1`,
  `-c core.hooksPath=/dev/null -c core.attributesFile=/dev/null -c core.excludesFile=/dev/null
  -c diff.ignoreSubmodules=all -c submodule.recurse=false -c status.submoduleSummary=false`, and the polled
  `diff`/`status` add `--ignore-submodules=all` (the review round adds `-c core.quotePath=false` and
  `GIT_OPTIONAL_LOCKS=0`, see "Review round"). This matches the agent's own sandboxed git
  (`crates/tower-supervisor/src/caches.rs` `env`: `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`), plus the
  two `/dev/null` files because git reads `~/.config/git/{ignore,attributes}` with no configuration naming them.
  With no global or system config there is no filter driver to run, LFS included. Calls in your own repository
  (resolve, identity, publish/seal fetch, merge-tree, is_integrated) keep your configuration.
- Green: both tests pass on HEAD.

## F-002 (SEC-02, PST-01, PST-13): replace refs and attributes make the evidence differ from the verified tree

Status: **partial**. The reproduced paths (SEC-02 replace refs, PST-01 sealed tree, the attributes paths) are fixed
and tested. PST-13's own attack is not: Tower's evidence refs (`refs/tower/pin`, `runs/<n>`, `saved/<ts>`) and their
objects still live in the agent-writable satellite, so the agent can prune a saved rollback or repoint a run ref.
ADR-241 leaves that to the Tower-owned shadow gitdir as a follow-up; see limitations 6 and 9.

- Red tests: `a_replace_ref_cannot_hide_an_edit_from_the_evidence`, `a_replace_ref_cannot_change_the_sealed_tree`,
  `info_attributes_refuse_the_pin`, `no_attributes_hide_hunks_from_the_evidence`.
- Red on 41f6658:
  ```
  a_replace_ref_cannot_hide_an_edit_from_the_evidence: the pin's stats hide t.js: ["src.js"]
  a_replace_ref_cannot_change_the_sealed_tree: the review diff removes [] from t.js; acceptance sealed tree
    a9eb714cc71dd31406da507c0b9a639311766501, the verifier ran 73f71e0df68f43daab7b16e965d8a1318e06d23b
  info_attributes_refuse_the_pin: pinned under the agent's hidden attributes: Ok(Snapshot { pin: "1f6a…",
    stat: DiffStat { files: 1, additions: 0, deletions: 0 }, changed: ["t.js"] })
  no_attributes_hide_hunks_from_the_evidence: the stats count no removed line: DiffStat { files: 3, additions: 0, deletions: 0 }
  ```
- In-tree `.gitattributes` question from the brief: **yes**, an agent-written `t.js -diff` in the working tree hides
  the hunk from `Git::diff` and numstat, even when the agent keeps the `.gitattributes` out of the pin through
  `.git/info/exclude` (so the reviewer never sees the cause). Root cause found by experiment: for a tree-to-tree diff
  git looks `.gitattributes` up relative to its current directory, which was the workspace. Your
  `~/.config/git/attributes` did the same. `--text` restores the patch but not numstat (auditor's note, confirmed).
- Fix:
  - `3c4613a`: `GIT_NO_REPLACE_OBJECTS=1` in `Git::command`, so on every git Tower runs. Seal reads the real
    `pin^{tree}`; numstat/diff/file_at read the real blobs.
  - `f23e911`: `Git::numstat`, `diff`, `changed_between` and `revert_hunk`'s patch run through `evidence()`: cwd and
    `GIT_WORK_TREE` are an empty directory of Tower's, `GIT_INDEX_FILE` a path that does not exist, `GIT_DIR` the
    absolute `ws/.git`. No in-tree, staged or global attributes apply; binary detection is git's own (NUL byte), so a
    real binary still shows as binary (asserted). `.git/info/attributes` still applies there and is in no tree, so
    `snapshot` and every evidence diff refuse while it has any line that is not blank or a `#` comment, or when it is
    a link, a pipe, larger than 64 KiB or unreadable (opened `O_NOFOLLOW|O_NONBLOCK`, then checked). Error text:
    `<ws>/.git/info/attributes gives git attributes no snapshot shows; Tower does not pin this workspace until it is
    removed`.
  - How the refusal reaches the human, checked in the callers: verify (`verify/mod.rs` snapshot `??`) fails, and
    `verify::start` records `EngineError` "Verification could not finish: <reason>" and pauses with
    `PauseReason::VerifyEnvError`; accept, resume-after-pause (`human_edits` → `repin`), review while running
    (`edits.rs`) return the error to the caller; run-start and probe snapshots are best effort (`.ok()`), pause's
    `repin` result is ignored. So no supervisor change was needed.
  - `workspace.rs::diffs_read_the_same_whatever_your_prefix_settings` wrote its textconv driver name into
    `.git/info/attributes`, which is now refused by design. It now names it in the repository's committed
    `.gitattributes` (same property: diffs are of the files themselves, with `a/` `b/` prefixes). Not weakened; the
    info/attributes case has its own stricter test.
- Green: all four tests pass on HEAD.

## F-003 (PST-02): snapshots drop tracked files matched by ignore rules

- Red test: `tracked_files_your_ignore_rules_match_survive_a_snapshot` (repo `.gitignore` `build/` with a force-added
  `build/schema.sql`, your global excludes named by `core.excludesFile` and, second pass, at git's default
  `~/.config/git/ignore`, and the agent's `.git/info/exclude`).
- Red on 41f6658:
  ```
  the pin deletes tracked files the agent never touched (named: true)
    left: ["a.txt", "build/schema.sql", "keep.txt", "vendor/lib.js"]   right: ["a.txt"]
  ```
- Fix (`32044f9`): the temporary index is seeded with `read-tree <base>` before `add --all .`; tracked files stay
  tracked, a real deletion is still one (asserted), ignore rules keep only new files out.
- Guard (`932f970`): since Tower's git in the workspace no longer reads your global excludes, a local file the project
  copies in (`.env`) that only your global excludes ignore would have been pinned and sealed. `copy_local_files` now
  writes the copied paths, anchored and escaped, into the destination's `.git/info/exclude` (via `write_inside`, no
  link followed). Test `local_files_only_your_global_excludes_ignore_stay_out_of_the_pin`: fails without the guard
  (`a local file reached the pin: [".env.local", "conf/[x] a.secret"]`), passes on 41f6658 and on HEAD.
- Green on HEAD.

## F-004 (PST-06): concurrent snapshots share one temporary index

- Red test: `concurrent_snapshots_agree` (1,500 files, 8 threads x 5 snapshots of one workspace; every call must be
  Ok, one pin, not the empty tree).
- Red on 41f6658:
  ```
  35 of 40 snapshots failed, e.g. Some("git add --all . failed: fatal: Unable to create
  '…/ws/.git/tower-snapshot-index.lock': File exists. …")
  ```
- Fix (`17886d7`): the index lives in a fresh `tempfile` directory per call (in Tower's own `TMPDIR`, which the agent
  sandbox cannot write: `sandbox/mod.rs` allows no write under `/private/var/folders`), removed on drop; never inside
  the agent's `.git`. A write-tree result equal to the empty tree (SHA-1 or SHA-256) while the base tree is not empty
  is refused. `update-ref refs/tower/pin` runs with `-c core.filesRefLockTimeout=10000`: with the unique index the
  remaining shared resource is that ref's lock; 4 of 4 runs passed without the longer wait on this machine (git's
  100 ms default sufficed), it is headroom for a loaded machine, stated as such.
- Green on HEAD (also after reruns under load average ~24).

## F-005 (answer leak): workspace and verification checkout copy the whole object store

- Red test: `checkouts_hold_only_the_base_history` (your repo has an `answer` branch with `fix.txt`, a tag on it and a
  dangling blob; you are on `answer` when the goal starts from `main`).
- Red on 41f6658:
  ```
  the other branch's blob is readable in …/ws
  ```
- Fix (`05c5787`): `prepare_workspace` and `trusted_checkout` are `git init --initial-branch=…` plus
  `git -c protocol.version=2 fetch --quiet --no-tags --no-write-fetch-head <your repo> <base sha>` and a checkout.
  Only the base's ancestry arrives (full, not shallow: log, blame, merge-base keep working). Protocol v2 serves a
  commit by id even when it is no longer a branch tip (v0/v1 refuse: "Server does not allow request for unadvertised
  object"; checked by hand on Apple git 2.54 and Homebrew 2.56); the test also checks `trusted_checkout` of a base
  that your `main` has moved past. No alternates, no other refs (no local branch for what you had checked out, no
  `origin`).
- Preparation time (script `prep_time.py`, Tower's exact before/after git commands, synthetic repo with side branches,
  median of 5, Homebrew git 2.56, **machine under load average ~24 on 10 cores from other agents**, so treat as
  rough):

  | Repo | Before (`clone --no-hardlinks --no-checkout`) | After (`init` + fetch base) | `.git/objects` before / after |
  |---|---|---|---|
  | 3,000 files, 51 commits | 620 ms (535–678) | 769 ms (711–789) | 487 / 482 KiB |
  | 20,000 files, 101 commits | 8,554 ms (5,945–10,450) | 5,541 ms (4,590–10,436) | 2,358 / 2,350 KiB |

  The checkout dominates; packing adds ~150 ms on the small repo and is lost in the noise on the large one, so the
  cheaper "local clone then `reflog expire` + `gc --prune=now`" alternative was not needed. (The synthetic side
  branches compress well, so the size column understates what a real repository's other branches would add.)
- Follow-on regression, found in review and fixed (`b85be91`, `e204316`): when your repository is a shallow clone
  (`git clone --depth 1`), fetching the base into a fresh repository rejected the shallow boundary
  ("rejected … because shallow roots are not allowed to be updated", exit 0), so the workspace held a commit whose
  parent it believed it had. Test `a_shallow_repository_still_runs_a_goal` (prepare, snapshot, verification checkout,
  seal): passes on 41f6658 (cloning kept the boundary), failed after `05c5787` at `switch_to_pin` with
  `remote: fatal: Failed to traverse parents of commit fadab42…` / `fatal: protocol error: bad pack header`. Fix:
  `--update-shallow` on the `init_from` fetch (git 1.9; a no-op for a full repository). Checked by hand on Homebrew 2.56
  and Apple 2.54.
- Green on HEAD.

## F-006 (PST-05): `is_integrated` takes a revert-only `seal_update` for a merge

- Red test: `a_fix_that_reverts_a_file_is_not_integration` (seal C1 changing a and b; `seal_update` C2 puts b back;
  `main` untouched; then a real squash merge).
- Red on 41f6658: `main has none of the goal, yet it looks merged`.
- Fix (`c551649`): the goal's change is every file between `merge-base(commit, base_branch)` and `commit`; integrated
  when that set is non-empty and none of its files differs between `commit` and the branch tip (no pathspecs, so no
  argument-length limit and no pathspec magic in file names). Public signature unchanged, `pr.rs` untouched.
- Known gap, unchanged from before: a squash merge followed by later edits on `main` to the same files is still not
  recognised (needs the tip observed over time).
- Green on HEAD; the existing squash-merge assertion in `workspace.rs` still passes.

## Extra, same class (not in the audit): `FETCH_HEAD` written through a planted link

- git writes `.git/FETCH_HEAD` with a plain open that follows links. `seal_update` fetched your previous seal into the
  agent's workspace, and `switch_to_pin` fetches the pin into the verification checkout (where code under test has
  run). A link there made Tower, as you and unsandboxed, overwrite the target (e.g. `~/.zshrc`) with a fetch line.
- Red test: `fetching_into_an_agent_writable_repository_writes_no_fetch_head_through_a_link` (named
  `…_writes_through_no_planted_link` until the review round, which narrowed the name to what it proves); red on 41f6658:
  `a fix's seal wrote through the agent's link` / `left: "c519ea3…\t\t'c519ea3…' of …/repo\n"`, `right: "mine\n"`.
- Fix (`a8657b6`): `--no-write-fetch-head` on both fetches (the new `init_from` fetch has it from the start). Nothing
  reads `FETCH_HEAD`. No F-ID assigned here; registry entry left to the integrator.

## Test runs on the last code commit (`e0f17c8`, review round)

- `cargo test -p tower-git --no-fail-fast`: unit 6/6, `satellite_hardening` 18/18, `workspace` 11/11.
- `cargo test -p tower-supervisor --test flow`: 50/50; `--test evidence`: 13/13; `--test isolation`: 10/10.
- (First version, on `e204316`: `satellite_hardening` 13/13, flow 50/50, also on `a8657b6`.)
- Guard check: with the `keep_out_of_snapshots` call removed, `local_files_only_your_global_excludes_ignore_stay_out_of_the_pin`
  fails with `a local file reached the pin: [".env.local", "conf/[x] a.secret"]`; restored, it passes.
- `cargo test -p tower-supervisor --lib`: 160/160, including `sandbox::tests::profile_keeps_git_on_its_own_config`,
  `storage::tests::the_dirty_check_runs_nothing_the_workspace_configures`,
  `caches::tests::agent_git_runs_no_credential_helper_and_reads_no_system_config`.
- `cargo fmt --all --check`, `cargo clippy -p tower-git --all-targets -- -D warnings`,
  `cargo clippy -p tower-supervisor --all-targets -- -D warnings`, `tools/line-limit.sh`,
  `node tools/security-tests.mjs` (118 named tests exist and run): clean (rerun on `e0f17c8`).

## For the integrator

### SECURITY.md rows to add

| Test | Property it proves |
|---|---|
| `a_nested_repository_runs_nothing_for_tower` | A repository the agent nests in its workspace (with its own filter in its own `.git/config`) runs nothing when Tower polls, dirty-checks or snapshots the workspace |
| `filters_in_your_global_config_never_run_on_the_agents_files` | Filter drivers in your global git config (git-lfs) never run on the agent's files: not when polling, snapshotting, nor in the verification checkout |
| `a_replace_ref_cannot_hide_an_edit_from_the_evidence` | A replace ref the agent writes cannot hide an edit from the pin's stats, its diff or a file read at the pin |
| `a_replace_ref_cannot_change_the_sealed_tree` | Acceptance seals the tree the verifier ran, whatever replace refs the workspace holds |
| `info_attributes_refuse_the_pin` | Tower refuses to pin (and the goal pauses) while the workspace's `.git/info/attributes`, which no pin shows, says anything |
| `no_attributes_hide_hunks_from_the_evidence` | No attributes the agent writes (in its tree, kept out of the pin) and none of your global ones make a change in the evidence show as binary |
| `tracked_files_your_ignore_rules_match_survive_a_snapshot` | A pin keeps every file the base tracks unless the agent deleted it, whatever ignore rules say |
| `concurrent_snapshots_agree` | Snapshots of one workspace at the same time all succeed with the same, non-empty pin |
| `checkouts_hold_only_the_base_history` | The workspace and the verification checkout hold only the base branch's history: no other branch, tag or dangling object of your repository |
| `local_files_only_your_global_excludes_ignore_stay_out_of_the_pin` | Local files copied into a workspace (`.env`) never reach a pin, even when only your global excludes ignore them |
| `fetching_into_an_agent_writable_repository_writes_no_fetch_head_through_a_link` | Tower's fetches into the workspace or verification checkout write no `.git/FETCH_HEAD`, so none through a link planted there (only that file: reflogs still follow a link, open issue 9) |
| `held_out_names_leave_no_trace_in_the_verification_checkout` (`tower-supervisor/tests/evidence.rs`) | After the base ran with the held-out tests present, nothing in the verification checkout (its `.git` included) names one when the snapshot's criteria run |
| `polling_writes_no_index_through_a_planted_link` | Tower's background refresh and dirty check write no index through a link the agent made of `.git/index` (calls that must write the index still do, open issue 9) |
| `quoted_paths_come_back_as_the_files_themselves` | The evidence names every changed file by its own path (not ASCII, with `"` or `\`), so the source-only re-run, the scope fence and reverting a hunk find the file |

`a_fix_that_reverts_a_file_is_not_integration`, `a_shallow_repository_still_runs_a_goal`,
`a_sha256_repository_still_runs_a_goal`, `a_failed_preparation_leaves_nothing_behind` and
`quoted_headers_parse_to_the_files_themselves` are correctness tests, not security rows.

### F-079: SECURITY.md line 14

Current: "the agent cannot change the git configuration or hooks Tower itself uses." Contradicted on 41f6658 by
F-001/F-002. Proposed replacement:

> - Tower's own git, which runs outside the sandbox, sees the agent's workspace as the agent's sandboxed git does: no
>   global or system configuration (so none of your filters, LFS, excludes or attributes), no hooks, no fsmonitor, no
>   look inside nested repositories, never a replace ref; the evidence (a pin's stats and diff, the sealed tree) is
>   read with no attributes the agent can write, and Tower refuses to pin while `.git/info/attributes` says anything;
>   the workspace and the verification checkout hold only the base branch's history.

and add `satellite_hardening` tests to the table row it belongs to (or a new row, see above).

### CHANGELOG `## [Unreleased]` lines

- Security: Tower's own git no longer runs a filter, LFS or anything a nested repository configures when it polls,
  snapshots or verifies a workspace, and no replace ref or attributes file the agent writes can make the review diff,
  the stats or the sealed branch differ from what the verifier ran.
- Security: a goal's workspace and its verification checkouts now hold only the base branch's history, so the agent
  can no longer read your other branches or earlier goals' work from the object store.
- Fixed: snapshots kept dropping tracked files that an ignore rule matches (a force-added generated file, anything
  your global excludes match), so accepting a goal could delete them from the branch.
- Fixed: two snapshots of one workspace at once (a verification and an open review) could fail or pin an empty tree.
- Fixed: a goal whose last fix only put a file back to its base content was shown as merged and archived.
- Changed: a workspace whose `.git/info/attributes` says anything is not pinned; verification pauses and names the
  file.
- Changed: review diffs show files your `.gitattributes` marks `-diff` or `binary` as text when they are text (Tower's
  evidence no longer reads attributes), and LFS-tracked files appear in a goal's workspace as pointer files.
- Security (review round): Tower's background refresh and dirty check no longer write the workspace's index, so a
  link the agent makes of `.git/index` can no longer make them rewrite an index of yours.
- Fixed (review round): files whose names git quotes (not ASCII, or holding `"` or `\`) are named correctly in the
  review, so the source-only re-run, the scope check and reverting a hunk work on them (they read `b/<path>` before).

The review round's other fixes (held-out names in the verification checkout, SHA-256 repositories, leftovers of a
failed preparation) repair regressions of this branch; with WP1 shipped as one change they need no line of their own.

### docs/17 (Chinese) and README

- docs/17 line 32 (`crates/tower-git` row) can stay; add under the isolation/verification description (around steps
  7 and 9, or §17.4): 卫星与验证检出都是 `git init` 加按提交号取回基线（只有基线的历史，没有你的其他分支、标签和
  不可达对象）；Tower 在其中运行的 git 与 Agent 沙箱里的 git 看到同样的配置：不读全局与系统配置（因而没有你的
  过滤器、LFS、excludes、attributes），`core.attributesFile`/`core.excludesFile` 指向 `/dev/null`，不进入嵌套仓库，
  所有 Tower 的 git 设 `GIT_NO_REPLACE_OBJECTS=1`；快照的临时 index 在 Tower 自己的临时目录、每次调用唯一、先
  `read-tree <base>`；作为证据的 diff 与 numstat 在一个空目录里、用不存在的 index 计算，不受任何 Agent 可写的
  属性影响；`.git/info/attributes` 非空时拒绝取 pin（验证暂停并说明原因）。复制进工作区（以及验证检出）的本地
  文件写进其 `.git/info/exclude`；held-out 测试复制进验证检出时不写，名字不留在 Agent 代码能读到的地方。卫星与
  验证检出按你的仓库的对象格式（SHA-1/SHA-256）创建，准备失败时删除这次建的目录。Tower 在 Agent 可写目录里的
  git 设 `core.quotePath=false` 与 `GIT_OPTIONAL_LOCKS=0`，后台刷新（`touched`）读 Agent index 的一份副本（不跟随
  链接），轮询不再回写 Agent 的 index。
- docs/17 known limitations: 依赖全局 git-lfs 过滤器的仓库，工作区与验证检出里是 LFS 指针文件而不是内容；
  Agent 在 LFS 路径写的真实内容按普通 blob 封存。你的全局 excludes 不再作用于工作区（`.DS_Store`、`.idea` 这类
  只被全局忽略的文件会进快照）。你的 `.gitattributes` 里标 `-diff`/`binary` 的文本文件在评审里按文本显示。
- docs/17 §17.7 test list: `tower-git` gains `tests/satellite_hardening.rs` (the attacks above).
- README / README.zh-CN: the "Where changes land: In a separate clone" row stays true; if the README lists security
  properties, add "the workspace holds only your base branch's history". No size numbers change (no frontend change).

## Known limitations and open issues (not fixed here)

1. **LFS**: with no global config in the satellite, LFS-tracked files are pointer files in the workspace and the
   verification checkout; tests that need LFS content fail there. A file the agent writes at an LFS path is sealed as
   a plain blob. (Accepted by ADR-241.)
2. **Your global ignore and attributes no longer apply** in workspaces: a file only your global excludes ignore
   (`.DS_Store`, `.idea/`) is pinned and sealed if one appears there; the agent's own `git status` already saw it the
   same way. Local files Tower copies are protected (`932f970`). `core.autocrlf` and other global settings no longer
   apply in satellites either.
3. **Pins can change for existing goals**: a goal pinned or verified before this change may get a different pin
   (tracked ignored files now kept, global excludes no longer applied). Accept compares a fresh snapshot with the
   verified pin, so such a goal asks to be verified again ("The workspace changed after verification") rather than
   sealing the wrong tree. Existing satellites keep their full object store until recreated. The local-files exclude
   (`932f970`) is written when files are copied, which happens when a workspace is created
   (`run/mod.rs::finish_workspace`), so a workspace created before this change can still pin a copied local file
   that only your global excludes ignored, until it is recreated. Local files copied into a verification checkout
   are listed in its exclude too (so its `git clean` keeps them, as your global excludes did before); their names are
   no secret, the agent's workspace holds the same files. Held-out copies write no exclude line (review round).
4. **Honest `-diff`/`binary` attributes** (lockfiles, minified bundles) no longer shorten the review diff; large text
   diffs are shown in full (the parser already caps line length).
5. **`.git/info/attributes` check is a check-then-use**: while the agent runs it could flip the file between Tower's
   check and git's read of a review-while-running diff. The pins that count (verify after submit, accept) are taken
   with the agent stopped. WP2's planned write-deny on `.git/info/attributes` closes it.
6. **Loose objects are not re-hashed in the satellite**: an agent can pre-plant a loose object under the id its next
   blob or the predictable pin will have, with other content; Tower's git in the workspace then reads the planted
   content (review diff). Fetching the pin into the verification checkout or your repository re-hashes (index-pack),
   so such a pin fails to fetch and verification fails closed instead of passing. A Tower-owned shadow gitdir
   (PST-13, ADR-241 alternative) is the full fix; not attempted.
7. **Nested repositories are still pinned as gitlinks** (a `Subproject commit` line in the diff, an empty directory in
   the verification checkout); nothing inside them runs any more. Refusing gitlinks not in base was proposed by the
   auditor but is not in ADR-241; left to the integrator.
8. **In-tree `.gitattributes` still applies to checkouts** in the verification checkout (eol, ident,
   working-tree-encoding): the verifier can run converted content while the review shows the blob. The
   `.gitattributes` itself is in the pin and the review diff. No 2.39-compatible way to neutralise it at checkout
   (`--attr-source` is 2.40+).
9. **Open, same class as `FETCH_HEAD`: reflogs and the index follow a planted link** (needs an F-ID; review issue 3).
   - *Reflogs* (reproduced by the implementer and the reviewer, Homebrew git 2.56 and Apple git 2.54, default
     configuration): every ref Tower's git moves in an agent-writable repository appends a reflog line, and git opens
     an existing reflog with a plain append that follows a symbolic link. Links at `.git/logs/refs/tower/pin` and
     `.git/logs/HEAD` pointing at files outside the repository each gained one line per call from
     `update-ref refs/tower/pin`, `reset -q`, `checkout --force --detach` and the fetch's `+refs/tower/pin:refs/tower/pin`
     (format `<old> <new> <name> <email> <time> <tz>\t<message>`). `-c core.logAllRefUpdates=false` does not stop it:
     it only stops new reflogs being created. So the agent can make Tower, as you and outside the sandbox, append such
     a line to any file you can write (for example a shell start-up file).
   - *Index* (found probing this in the review round, scratch repositories, git 2.56): git locks the index through a
     link (`lockfile` resolves it) and renames the new index over the link's target. With `.git/index` a link to a
     path that does not exist, `reset -q` (`restore`), `reset --hard` (`reset_tracked`) and
     `checkout --force --detach` (`switch_to_pin`, `checkout_detached`) each **created** that file with index content.
     With it a link to another repository's index, `reset -q` **replaced** that index: its staged file was gone, it
     listed the workspace's files, and its `git status` failed ("unable to read <blob>"). A target that exists but is
     not an index makes git stop before writing. The polled `touched` (`git diff`) and `has_changes` (`git status`)
     rewrote another repository's index too (stat refresh written back); that path is **fixed** (`e0f17c8`, test
     `polling_writes_no_index_through_a_planted_link`). `restore` runs on your request; the verification checkout's
     calls run in every verification, after code under test ran there.
   - Calls still affected: in the workspace `snapshot` (`update-ref refs/tower/pin`, reflog), `keep` (`runs/<n>`,
     `saved/<ts>`, reflog), `restore` (`checkout --no-overlay`, `reset -q`: index and reflog); in the verification
     checkout `switch_to_pin`, `reset_tracked`, `checkout_detached` (index and reflog).
   - Why not fixed here: a Tower-side "remove the links, then run git" is check-then-use. In the workspace the agent
     runs at the same time; in the verification checkout a process that called `setsid` survives the group kill
     (`crates/tower-verify/src/lib.rs`: the comment after `kill_group`, and the test
     `an_escaped_process_holding_the_output_does_not_hold_the_run`), so the
     first version's claim that nothing sandboxed runs there while Tower's git does was **wrong**. Writing refs and
     the index without git (the reviewer's option b) needs a race-free walk (`openat`/`renameat` per component) for
     every file git writes there, the index included. The root-cause fixes are (c) the Tower-owned shadow gitdir
     (PST-13) or (d) a sandbox deny on creating links (and renaming them in) under `.git` of the workspace and the
     verification checkout, which fits WP2's "收紧 satellite 的 `.git`" item. Alternates, `shallow` and grafts are
     already WP2.
10. **Empty-tree refusal** also blocks a legitimate goal that deletes every tracked file (vanishingly rare; the brief
    asks for it).
11. **Apple git 2.39 untested** (not installed); behaviour relied on (protocol v2 any-sha wants, `GIT_CONFIG_GLOBAL`,
    `--no-write-fetch-head`, `--update-shallow`, `GIT_OPTIONAL_LOCKS` 2.15, `rev-parse --show-object-format`
    2.25, `init --object-format` 2.29) predates it.
12. **The poll no longer refreshes the agent's index** (review round, `e0f17c8`): files that are stat-dirty but
    unchanged are re-read on every 15 s poll until the agent's own git refreshes its index (measured above: ~0.3 s
    per poll for 2,000 such files in a 20,000-file repository). If that ever matters, Tower can keep its refreshed
    copy between polls and copy again only when the agent's index changes.

## Review round (independent review of `256f27d`, verdict "fail")

Each issue checked against the code before acting. Reds below are on `256f27d` (the reviewed head) unless marked
"on base"; base runs as described at the top of this file.

### Issue 1 (major): held-out test names leak into the verification checkout. **Valid, fixed.**

- Checked: `copy_local_files` ended in `keep_out_of_snapshots(dest, …)`, and `verify/bench.rs::copy_held_out` (used
  by the base phase, `held_out.rs` and `source_only.rs`) calls it with the held-out patterns. `remove` deletes the
  files only, so the exclude lines stay while the snapshot's setup, criteria and perturbation runs (agent code) run
  in the same checkout. A failing criterion's output reaches the agent as rework.
- Red test (`crates/tower-supervisor/tests/evidence.rs`): `held_out_names_leave_no_trace_in_the_verification_checkout`.
  The visible criterion is `grep -qx ok done.txt && ! grep -rlF negative_numbers_secret .`, run in the checkout.
  ```
  the snapshot's criterion read a held-out name in: ./.git/info/exclude
  ```
  Passes on base (no exclude was written there), so it is red only on `932f970`..`256f27d`.
- Fix (`4ecf48c`): held-out tests go through a new `Git::copy_held_out_files`, which copies exactly as before and
  writes no exclude line. I did **not** follow the reviewer's "exclude only from `finish_workspace`": local files in
  the verification checkout need their exclude lines, or its `git clean -fdq` (bench.rs before setup; perturbation
  between its base and snapshot runs) removes a copied `.env` that only your global excludes ignore (on base your
  global excludes kept it). Probed (scratch repository, Tower's `core.excludesFile=/dev/null`): an untracked
  `.env.local` is removed by `clean -fdq` without an exclude line and kept with `/.env.local` in `.git/info/exclude`.
  Local file names are no secret from the agent. Nothing infers "workspace" from `.git`.
- Green: the new test, `evidence` 13/13, `flow` 50/50 (incl. `local_files_reach_the_workspace_and_the_verifier`),
  `local_files_only_your_global_excludes_ignore_stay_out_of_the_pin`.
- Not changed: `remove` leaves the directories `write_inside` created (e.g. an empty `holdout/`), on base too. A
  directory name, usually already in the tracked `.gitignore` that makes the files ignored.

### Issue 2 (major): quoted paths come back as `b/<path>`. **Valid, fixed.**

- Checked: `diff::parse` did `unquote(p.strip_prefix("b/"))` on `+++` (a quoted `"b/…"` keeps its prefix) and its
  header split looked for ` b/`, which a quoted pair never holds, so a binary, deleted or mode-only file (no `+++`
  line) kept the whole quoted header as its path. With no global config in satellites (`08a1af0`) quotePath is always
  on there, so every non-ASCII path hit it.
- Red tests (`satellite_hardening.rs`): `quoted_paths_come_back_as_the_files_themselves` (end to end, your config
  absent and `quotePath = false`; names `tests/测试.test.js`, `src/say "hi".js`, `src/back\slash.js`, a deleted
  `gone/删除.txt`, a binary `img/图.bin`; asserts each `DiffFile.path`, `file_at(base, path)`, the deletion, the binary
  flag and `revert_hunk` by that path) and `quoted_headers_parse_to_the_files_themselves` (parser only, incl. a
  quoted mode-only change). Both red on base and on `256f27d`:
  ```
  left: ["\"a/gone/\\345\\210\\240\\351\\231\\244.txt\" \"b/gone/…\"", "\"a/img/\\345\\233\\276.bin\" \"b/img/…\"",
         "b/src/back\\slash.js", "b/src/say \"hi\".js", "b/tests/测试.test.js"]
  right: ["gone/删除.txt", "img/图.bin", "src/back\\slash.js", "src/say \"hi\".js", "tests/测试.test.js"]
  ```
- Fix (`51db92b`): each name is unquoted before its `a/`/`b/` prefix is stripped; a quoted header is split at its
  closing quote (an unquoted `a/` with a quoted `"b/` too); a deleted file takes its path from `---`; all of git's C
  escapes decode. `ISOLATED` adds `-c core.quotePath=false`, so Tower's view no longer depends on your setting and
  numstat's paths are not octal-escaped.
- Green: both tests; unit tests 6/6 (the parser's own); `workspace` 11/11.
- Left: `Snapshot.changed` (numstat without `-z`) still C-quotes a name with `"`, `\` or a control character. No
  consumer reads it in the supervisor (checked with grep); not widened.

### Issue 3 (major): reflog writes follow a planted link. **Valid (pre-existing), deferred; one sub-path fixed.**

- Checked and probed further. The reflog append is real (implementer's and reviewer's reproductions). Probing the
  same class found the index is worse (limitation 9 above: a planted `.git/index` link makes `reset`/`checkout`
  create a file at the link's target, or replace another repository's index).
- Fixed here, because it runs with no human action every few seconds: the polled `touched`/`has_changes` wrote the
  index back through such a link. Red test `polling_writes_no_index_through_a_planted_link` (`satellite_hardening.rs`),
  red on base and on `256f27d`: `touched (the background refresh) wrote through the link`. Fix (`e0f17c8`):
  `GIT_OPTIONAL_LOCKS=0` in `isolated()` stops `status` writing (checked: without it the test fails at
  `has_changes (the dirty check) wrote through the link`); `git diff` writes regardless of that variable, so
  `touched` gives git a copy of the agent's index in a Tower temp directory (opened `O_NOFOLLOW|O_NONBLOCK`; a link,
  pipe or anything not a regular file is refused). Same output as before.
- Cost (script `perf_touched.py`, Tower's exact commands, 20,000 tracked files, five polls in a row, load average ~12
  from other agents, so rough): fresh workspace, before 167–202 ms per poll, after 258–261 ms for the first two and
  61–65 ms after (the copy is newer than every file, so git's racy-entry check stops re-reading them). With 2,000
  files rewritten with the same content (stat-dirty, unchanged): before 485 ms once, then 55–57 ms, because the poll
  wrote the refreshed index back into the agent's `.git`; after 265–322 ms on every poll until the agent's own git
  refreshes its index. The overlap radar polls every 15 s per unmerged goal (`lib.rs`), so the worst case here is
  about 2% of one core per goal; not material, recorded as a limitation (12 below).
- Deferred: the reflog appends and the index writes of `restore` and the verification checkout's calls. Why, and the
  root-cause fixes (shadow gitdir, or WP2's sandbox deny on links under `.git`): limitation 9. The first version said
  nothing sandboxed runs in the verification checkout while Tower's git does; that was wrong (`setsid` survives the
  group kill) and is corrected there.
- The FETCH_HEAD test claimed more than it covers. Renamed to
  `fetching_into_an_agent_writable_repository_writes_no_fetch_head_through_a_link` (SECURITY.md does not name it yet;
  its proposed row is narrowed above).

### Issue 4 (minor): SHA-256 repositories, and a failed preparation wedging retries. **Valid, both fixed.**

- (a) Red test `a_sha256_repository_still_runs_a_goal` (prepare, snapshot, verification checkout, switch, seal):
  ```
  Failed { args: "-c protocol.version=2 fetch … f249320b…dced80d", stderr: "fatal: couldn't find remote ref f249320b…dced80d" }
  ```
  Passes on base (clone kept the format): a regression of `05c5787`. Fix (`189c745`): `init --object-format=<yours>`
  from `rev-parse --show-object-format` (git 2.25 / 2.29).
- (b) Red test `a_failed_preparation_leaves_nothing_behind` (a blob of the base removed from your repository; then
  put back and retried):
  ```
  a failed preparation left …/goals/g-1/ws (Err(Failed { … stderr: "remote: fatal: unable to read f719efd4…" … }))
  ```
  On base it fails earlier, differently: `prepared a workspace without the base's objects` (the local clone copied
  what was there and `checkout -B` printed "unable to read sha1 file of b.txt" but exited 0, so base handed the agent
  a workspace missing `b.txt`). Fix (`1b16862`): `prepare_workspace` refuses anything already at the path (a link
  included, so the directory is one this call made) and removes it when init, fetch, checkout or the configuration
  fails; `trusted_checkout` removes its directory on failure.
- Green: both tests, all of `tower-git`.

### Issue 5 (minor): a NUL byte makes a test file "binary" and the sentinels see nothing. **Valid (pre-existing), deferred.**

- Probe (scratch repository, git 2.56): `test/t.test.js` rewritten to `// \0` plus `assert.ok(true)` gives numstat
  `-	-` (0/0 in `DiffStat`) and `Binary files a/test/t.test.js and b/test/t.test.js differ`; Node still parses the
  file. `scan_with` reads hunks only, so `test_weakened`/`assertions_removed`/`test_skipped` cannot fire.
- Why deferred: content-driven, not agent-writable git state (the tree is the one verified, and the reviewer sees
  "Binary files differ" on a `.test.js`); ADR-241 kept git's NUL detection and this branch's
  `no_attributes_hide_hunks_from_the_evidence` asserts a real binary stays binary. The fix is a sentinel decision in
  `tower-core` (e.g. a changed test file shown as binary is itself a HIGH hit, or the sentinel input for test paths
  is computed with `--text`), and a new hit needs a user-visible string, which this WP may not add. Fits WP4
  (verifier bypasses). Needs an F-ID.

### Runs after the review round

- `cargo test -p tower-git --no-fail-fast`: 6 + 18 + 11, all pass. `cargo test -p tower-supervisor --lib`: 160/160;
  `--test flow`: 50/50; `--test evidence`: 13/13; `--test isolation`: 10/10; `--test adversarial`: 3 pass, 1
  ignored as on base (`shortcuts_are_held_and_fixes_reach_review` drives a real model).
- Base check (non-test sources `lib.rs`, `Cargo.toml`, `diff.rs`, `verify/bench.rs` at 41f6658, `satellite.rs`
  removed): `satellite_hardening` 15 of 18 fail, the three guards pass; the new flow test passes.
- `cargo fmt --all --check`, `cargo clippy -p tower-git --all-targets -- -D warnings`,
  `cargo clippy -p tower-supervisor --all-targets -- -D warnings`, `tools/line-limit.sh`,
  `node tools/security-tests.mjs`: clean.
