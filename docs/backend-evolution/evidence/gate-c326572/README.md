# Gate run on `c326572`

The full local gate on `c326572` (integration head after F-141 merged and its records were written), run in the
integration worktree with no other suite of this programme running. The machine was shared: other sessions built
and tested Rust, and other apps ran. Later commits on the way to the round-3 record change only `docs/`, `SECURITY.md`
and `CHANGELOG.md` (`git diff --stat c326572 -- crates extensions apps tools .github` is empty on that branch).

| File | What |
|---|---|
| `pre-push.log` | `tools/pre-push.sh </dev/null`, condensed: 55 min 40 s, exit 1, 1/5/15-minute load averages 30/72/97 at the start and 192/161/123 at the end |
| `e2e.log` | the e2e part of that run (`/tmp/tower-pre-push-e2e.log`), with every failure's error |
| `cargo.log` | the `cargo test --workspace` part of that run: 54 test binaries and doc-test sets, 914 passed, 0 failed |
| `e2e-rerun-1.log` | the two failing specs again, alone, on the fixtures the gate dumped, 5 workers, load 113–167 |
| `e2e-rerun-2.log` | `flows.spec.ts:713` again with one worker, load 25–100 |

The gate stops at the first failing step, so everything before e2e passed: rustfmt, the line limit, the security
test table, clippy `-D warnings`, `pnpm check`, vitest, the build, the bundle budget, the quoted sizes, the workspace
tests (above), the generated bindings left unchanged, and the extension tests. e2e: 435 passed, 7 failed, 78 skipped, 2 did not run (17.3 min). The seven:

- `flows.spec.ts:277`, a decision line with no project to name;
- `flows.spec.ts:713`, the live and identity columns give way by measure and cut nothing, in six of its eight cases
  (en with PRs open and settled; zh-CN with PRs open, settled, nopr and stress).

In `e2e.log` every one is a test timeout and no assertion failed: `:277` ran out of its 30 s waiting for two
animation frames (`tauri.ts:69`), and each `:713` case ran out of its 120 s in `evaluateAll` at `flows.spec.ts:752`
while it stepped the viewport through its 324 widths. Run again alone (`e2e-rerun-1.log`), `:277` passed and `:713`
failed in three of eight cases, again each with "Test timeout of 120000ms exceeded" (`setViewportSize` or
`evaluateAll` at `flows.spec.ts:750`/`752`). With
one worker (`e2e-rerun-2.log`) `:713` passed 8 of 8 in 3.5 min. The same test timed out at the same lines in the e2e
rerun on `6bad551` (`../gate-6bad551/rerun-e2e.log`). `apps/desktop/src` has not changed since `27e6559`; the fixtures
are this head's.

So the gate as a whole did not pass in one run on this machine. Every failure was a timeout under load that passed
when run again (`:713` only with one worker); a single clean run of the whole gate is still not on record.
