# Gate runs on `7c8d07b`

The full local gate and what was run after it on `7c8d07b` (integration head after final review round 2's record
corrections), before final review round 3's verdict. macOS; the machine was shared with other sessions and apps.

| File | What |
|---|---|
| `pre-push.log` | `tools/pre-push.sh </dev/null`, condensed: 23 min 10 s, exit 1, stopped at `cargo test --workspace` |
| `cargo.log` | the cargo part of that run: `infra` 19 of 20, `a_verification_queued_behind_a_preflight_does_not_start_after_quit` failing (F-141, `../F-141.md`) |
| `widen-window.diff` | the 1.5 s sleep used to reproduce F-141 (not committed to any branch) |
| `rerun.log` | the follow-up script's summary: the failing test 5 times alone (all passed, load 7–19), then the whole workspace with `--no-fail-fast`, the extension tests and e2e |
| `rerun-cargo-workspace.log` | that workspace run (exit 101), under load: a second suite ran in another worktree, and later e2e |
| `rerun-node.log` | `node --test` of the extension tests: 43 of 43 |
| `rerun-e2e.log` | `tools/e2e.sh`: 425 passed, 17 failed, 78 skipped, 2 did not run, at load 90–129 |

In the workspace rerun, `infra` passed (F-141's test among them). Two other tests failed:

- `flow`'s `the_phone_page_answers_with_the_pairing_token_only` (`flow.rs:1234`): the phone page reported "Tailscale is
  not connected" yet had links. Read in the code, at least two interleavings give both, and both are in the baseline: the
  20-second phone page check applying old settings between the stop and the problem of the save's own apply, or
  after the save's apply has finished, its start landing between `remote_info`'s read of the problem and its read
  of the hosts. That is F-143, registered and DEFERRED.
- `real_pi`'s `a_test_edited_to_pass_is_held_for_the_human`: no verdict within its 30 s wait, the goal still
  Verifying (a scripted mock model, not a real one). It passed in one rerun on the fix branch (`2239227`: `real_pi`'s two tests, 2 of 2).

Every one of the 17 e2e failures is a timeout, a closed page or "Importing a module script failed" from the Vite
server. None is a layout value that came out wrong. `apps/desktop/src` has not changed since `9296c35`. The full gate
was run again on `73ba374`, the integration head after F-141 merged, with no other suite of this programme
running (other sessions still built on the machine): `../gate-73ba374/`.
