# Gate run on `ffe1f6f`

The full local gate on `ffe1f6f` (integration head after F-143 and F-144 were merged, `2c97d7e`, their records,
`5ef225e`, and the STATUS note on the removed worktrees), run in the integration worktree with no other suite of this
programme running. The commit that adds this folder changes only `docs/backend-evolution/`. Other sessions on the machine were mostly idle: the 1/5/15-minute load averages were 5.8/6.8/12.5 at
the start and 12.5/11.3/12.1 at the end.

| File | What |
|---|---|
| `pre-push.log` | `tools/pre-push.sh </dev/null`, condensed: 905 s (15 min 5 s), exit 0, `pre-push: ok` |
| `cargo.log` | the `cargo test --workspace` part of that run: 54 test binaries and doc-test sets, 920 passed, 0 failed |
| `e2e.log` | the e2e part of that run: 444 passed, 78 skipped, 0 failed (3.6 min) |

Every step passed in this one run: rustfmt, the line limit, the security test table (446 tests named), clippy
`-D warnings`, `pnpm check`, vitest, the build, the bundle budget, the quoted sizes, the workspace tests, the generated
bindings left unchanged, the extension tests and e2e. No test was run again. The "Importing a module script failed"
line in `e2e.log` comes from `smoke.spec.ts:24`, which makes a worker fail to load on purpose.

This is the first single run of the whole gate that passed on this programme's integration branch (`../gate-73ba374/`
needed reruns of two e2e specs). It is one run on macOS at low load: it does not show that the timing-sensitive tests
pass under load, and nothing was run on Linux after FR-02 or F-143.
