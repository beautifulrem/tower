# External research — raw candidate records (English)

Generated from the research's structured records (2026-11-27). Decisions are summarised in Chinese in `../RESEARCH.md`.


## R1

Track R1 (agent runtimes, durable execution, protocols, orchestration). Research date 2026-11-27. Tower code refs are from the baseline index at <repo>.

Headline findings:
(1) Context continuity can break silently. Resume sends only prompts::resume (pause reason, continue, human notes, edited files): control.rs:183, prompts.rs:313-331. system_section deliberately leaves out the contract (prompts.rs:27-29). If the Pi session file is missing, resume_session is None (run/mod.rs:382), so a fresh session gets no contract. ACP falls through silently from session/load to session/new (acp.ts:518-535). Model escalation reuses the same session with a new model (run/mod.rs:359-383). session/load is absent from the ACP v2 preview schema. This is the strongest case in the track for a fact-first Goal Handoff Packet (C8).
(2) External side effects are not journaled. accept seals the branch before it appends BranchWritten (actions.rs:367-440). push/PR runs before BranchPushed is appended (pr.rs:20-108). In the files checked, recover() (lib.rs:246-282) never surfaces a ToolStarted that has no ToolEnded.
(3) Engine pin drift: docs/00 says Pi 1.2.0, CI uses 1.4.0 (ci.yml:57), local is 1.5.2, npm has 1.6.1 (2026-11-25). claude-agent-acp is pinned at 0.97.0; latest is 0.113.0.
(4) The Codex profile sends approvalPolicy "untrusted", which OpenAI's sandbox doc says is retired. Whether codex-acp reads the _meta.codex keys is unverified. zed-industries/codex-acp is archived; Tower already uses @agentclientprotocol/codex-acp 2.12.1.
(5) Claude Code dynamic workflows, Devin dynamic workflows and pi-durable converge on memoized, resumable fan-out. Transfer it to E as verified-node memoization, never as agent-output memoization.
(6) pi-durable 1.6.1 exists and is still marked experimental. Keep ADR-006 at observe. Adopt its ideas: requestId idempotency, readOnly observers, reset+handoff.
(7) No single-instance guard or file lock was found. Required before any headless mode (K).

L (original capability) feeders: C8 honesty-labelled handoff, C9 verified-node memoized goal graph, C1 trace completeness against the engine's own append-only log.

Decisions: ADAPT C1, C2, C3, C4-profile, C5-effect-journal, C6, C7, C8, C9, C11, C13. DEFER Codex app-server, headless daemon, OTel GenAI, pi-durable as substrate. REJECT Temporal/queue infrastructure and engine-internal multi-agent entities (subagents, teams, managed Devins, Antigravity Agent Manager/Artifacts).

Suggested order: resend the contract on unproven continuity (minimal C8) → show the interrupted-command Fact → Codex profile fix plus gate test → instance file lock → Pi entry cursor → 30 s liveness probe → ACP resume/close → admission backoff → goal graph.

Unverified or not fetched: Cognition and Anthropic multi-agent posts (not used); Antigravity docs (search snippets only); Claude Code Remote Control, worktrees, hooks and permission-modes pages; codex-acp source handling of _meta; OpenHands paper dates (arXiv id and listing only); pi-durable Child Tasks and Task Graph sections; ACP permission-request and terminal pages; ADR-227..239 bodies (headers only). ACP and Devin docs are undated; ACP dates come from the GitHub releases API.


### [F] Pi RPC 1.4-1.6: durable entry cursor (get_entries since), agent_settled, session tree, version pin — ADAPT

- source: https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.4.0.tgz (1.4.0 (CI pin), docs/rpc-commands.md verified to contain get_entries since)
- source: https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.6.1.tgz (1.6.1, 2026-11-25 (npm latest); CHANGELOG 1.5.x-1.6.1 session-integrity fixes)
- source: https://github.com/earendil-works/pi (repository per package.json; local 1.5.2 docs rpc.md, json.md, compaction.md read)
- **problem_solved**: Keeps Tower's Trace complete across crashes. The engine's append-only session log has stable entry ids that work as a durable cursor, so Tower can backfill events persisted after its last trace write and detect whether the session it resumes has diverged (leafId).
- **tower_status**: partial: --session-dir/--session resume (crates/tower-pi/src/engine.rs:32-58); SessionAttached recorded (crates/tower-supervisor/src/run/mod.rs:619-624); agent_settled, auto_retry, compaction parsed (crates/tower-pi/src/protocol.rs:148,295-335; run/events.rs:176-210). Not used: get_entries/get_tree/fork/clone. Missing session file silently starts fresh (run/mod.rs:382). Pin drift: docs/00 1.2.0, .github/workflows/ci.yml:57 1.4.0, local 1.5.2, npm 1.6.1.
- **gap**: No persisted per-run entry cursor; no backfill on recover; no divergence check; compaction content not recorded; no single source of truth for the Pi pin.
- **goal_alignment**: Strong. Sessions stay ephemeral. Tower reads the engine log only to complete its own Fact/Claim record; no new entity.
- **cost**: Low: one cursor column, one event kind, a resume-time get_entries call. Pi ships weekly with frequent session fixes, so bumps need the real_pi gate.
- **reuse_vs_build**: Reuse the Pi RPC protocol; build the small cursor/backfill logic in tower-pi and tower-supervisor.
- **simpler_alternative**: Record leafId at each agent_settled and compare it on resume. This detects divergence but does not backfill.
- **do_not_copy**: Pi's interactive branch/tree navigation, codemode in-process subagents, and Pi's LLM compaction summary treated as truth (it is a Claim).
- **differentiation**: Trace completeness as a Fact: Tower can state whether its Trace covers everything the engine persisted.
- **rationale**: Verified in the CI-pinned 1.4.0 docs, so it is usable without a bump. It closes a real crash gap at near-zero complexity. Pin drift is a documentation and gate fix.

### [F] Agent Client Protocol v1 stable surface (schema v1.35.0) and v2 preview — ADAPT

- source: https://agentclientprotocol.com/protocol/initialization (undated page, read 2026-11-27)
- source: https://agentclientprotocol.com/protocol/session-setup (undated page, read 2026-11-27)
- source: https://github.com/agentclientprotocol/agent-client-protocol/releases (schema-v1.35.0 and v2.0.0-beta.4 2026-11-23; v1.34.0 2026-11-20 (subagent sessions stabilized); v2 alpha.17 2026-11-18 (idempotencyKey on session/prompt))
- source: https://raw.githubusercontent.com/agentclientprotocol/agent-client-protocol/main/schema/v1/schema.json (main 2026-11-27: v1 has session/load,resume,close,list,delete; no idempotencyKey)
- source: https://raw.githubusercontent.com/agentclientprotocol/agent-client-protocol/main/schema/v2/schema.json (main 2026-11-27: idempotencyKey present; session/load absent)
- source: https://agentclientprotocol.com/get-started/agents (Claude (claude-agent-acp), Codex (codex-acp), Pi (pi-acp) via adapters; ~50 agents listed)
- **problem_solved**: An engine-neutral control channel with capability negotiation, session restore without replay (resume), explicit close, fail-closed permission requests, and, in v2, idempotent prompt delivery.
- **tower_status**: partial: protocolVersion 1, fs/terminal capabilities false, session/load only if loadSession, else silent session/new (extensions/tower-goal/acp.ts:485-535); request_permission fail-closed (acp.ts:467); no session/resume or session/close.
- **gap**: Silent fallback to a fresh session; no use of sessionCapabilities.resume/close; no plan for v2 (load removed, idempotencyKey added); the adapter pin lags (0.97.0 vs 0.113.0).
- **goal_alignment**: Strong: engine-agnostic, deny-by-default. Do not advertise the subagents, elicitation, terminal or fs capabilities.
- **cost**: Low; the protocol is very active (3 schema releases in 4 days). Stay on v1 until v2 leaves preview.
- **reuse_vs_build**: Reuse the protocol; keep Tower's own bridge. @agentclientprotocol/sdk 2.12.0 is optional, not needed.
- **simpler_alternative**: Only make the load-failure path explicit (record a Fact and send the handoff packet).
- **do_not_copy**: ACP plan updates or elicitation forms as Tower UI (agent-said plan is not a fact); ACP subagent sessions as Tower entities; the client terminal or fs capabilities, which would move actions outside Tower's gated MCP tools.
- **differentiation**: None directly. It is a precondition for F and C8.
- **rationale**: Already in use. Small changes (resume/close, explicit fallback, v2 idempotency key derived from goal:run_no:seq) improve continuity and forward compatibility without new entities.

### [F] Claude Code headless/Agent SDK semantics as Engine Onboarding Gate inputs (bare mode, permission prompts, api_retry, subagents, worktrees) — ADAPT

- source: https://code.claude.com/docs/en/headless (undated page citing Claude Code v2.1.246-v2.1.302)
- source: https://code.claude.com/docs/en/sub-agents (undated; nesting depth 3 default, isolation: worktree)
- source: https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp (latest 0.113.0, 2026-11-26)
- **problem_solved**: Knowing exactly what the Claude engine loads and does when driven headless. Non-bare -p runs project hooks and .mcp.json servers without a trust prompt. Prompts can be denied instead of waiting. Retry events are categorized. Interrupted turns have defined resume behavior.
- **tower_status**: partial (security core already solved): tools: [], settingSources: [], strictMcpConfig, ENABLE_CLAUDEAI_MCP_SERVERS=false (extensions/tower-goal/engines.ts:62-86); adapter pinned 0.97.0 (extensions/tower-goal/acp-adapter/package.json). The absence of the Agent/Workflow tools under tools: [] is inferred, not tested.
- **gap**: The gate assumes rather than tests: project .claude/settings.json hooks and .mcp.json must not run; Agent/Workflow tools absent; interrupted-turn behavior. Rate-limit categories are not fed to the scheduler. Worktree/hooks/permission-mode pages not fetched.
- **goal_alignment**: Strong: Tower's gate and Seatbelt stay authoritative, and engine-side policy (permission modes, auto classifier, hooks) stays off.
- **cost**: Low: penetration-test cases per adapter bump.
- **reuse_vs_build**: Reuse via the ACP adapter only; no direct SDK dependency.
- **simpler_alternative**: Pin the adapter and document the assumptions.
- **do_not_copy**: Subagents, agent teams, dynamic workflows, the auto-mode classifier as a safety boundary (model judgment is a Claim), and git worktree isolation in place of Tower's satellite clone (the clone is stronger: remotes removed, hooks emptied, .git/config read-only).
- **differentiation**: None.
- **rationale**: Converts documented engine behavior into executable gate assertions, which roadmap P1.1 already requires. No new surface.

### [F] Codex engine profile: retired 'untrusted' approval policy and unverified _meta handling — ADAPT

- source: https://learn.chatgpt.com/docs/sandboxing.md (fetched 2026-11-27 (redirect target of developers.openai.com/codex): modes read-only/workspace-write/danger-full-access; approvals on-request/never; untrusted retired)
- source: https://registry.npmjs.org/@agentclientprotocol/codex-acp (2.12.1, 2026-11-26)
- source: https://github.com/zed-industries/codex-acp (archived; last push 2026-07-22)
- source: https://registry.npmjs.org/@openai/codex (0.172.0, 2026-11-24)
- **problem_solved**: Ensures the Codex engine actually runs with built-ins off or confined and approvals routed to Tower, instead of relying on config keys the adapter may ignore.
- **tower_status**: partial: Codex profile RestrictedS2 with _meta.codex {sandboxPolicy read-only, approvalPolicy untrusted, disableBuiltinTools, strictMcpConfig, allowedMcpServers} (extensions/tower-goal/engines.ts:88-108); adapter @agentclientprotocol/codex-acp (crates/tower-supervisor/src/acp_adapter.rs:125-128).
- **gap**: approvalPolicy 'untrusted' is retired upstream; whether codex-acp reads _meta.codex.* is unverified; no automated proof of the P1.1 penetration properties for Codex.
- **goal_alignment**: Strong: deny-by-default; never loosen the sandbox to support another engine.
- **cost**: Low: profile edit plus gate tests.
- **reuse_vs_build**: Reuse the adapter; build tests.
- **simpler_alternative**: Mark Codex Experimental until the gate passes.
- **do_not_copy**: danger-full-access with approval never; Codex's own sandbox as Tower's boundary.
- **differentiation**: None.
- **rationale**: A concrete correctness/safety defect with a primary source; the fix is small and stays within existing trust tiers.

### [F] Codex app-server (JSON-RPC lite, Thread/Turn/Item) as a native engine adapter — DEFER

- source: https://openai.com/index/unlocking-the-codex-harness (2026-02-04)
- source: https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md (main, read 2026-11-27: thread/start|resume|fork|revert|list|archive, turn/start, review/start, item/commandExecution/requestApproval)
- **problem_solved**: Full access to the Codex harness (thread fork/revert, rollouts, approvals) through a long-lived process, instead of the narrower ACP mapping.
- **tower_status**: not solved (by design): Codex is driven through ACP only (extensions/tower-goal/engines.ts:88-108).
- **gap**: Codex-specific features (thread fork/revert, rollout storage) are unreachable through ACP.
- **goal_alignment**: Weak-to-neutral: it adds a fourth protocol (Pi RPC, ACP, MCP, app-server) for one engine, against minimal intentional complexity.
- **cost**: Medium: a new framing/correlation layer, schema tracking across frequent Codex releases (0.172.0 on 2026-11-24).
- **reuse_vs_build**: Would require building an adapter; schemas can be generated (generate-ts/json-schema).
- **simpler_alternative**: Stay on ACP via @agentclientprotocol/codex-acp.
- **do_not_copy**: review/start (an agent reviewing itself is a Claim); thread archive/search as Tower session management.
- **differentiation**: None.
- **rationale**: No evidence that ACP blocks a Tower need. Revisit only if the Codex gate cannot pass through ACP.

### [A] Effect journal for external side effects (transactional outbox + idempotency keys + interrupted-command Fact) — ADAPT

- source: https://docs.temporal.io/activity-definition (live 2026-11-27: activities may run more than once; idempotency key = run id + activity id; heartbeat long activities)
- source: https://docs.temporal.io/workflow-definition (live 2026-11-27: deterministic workflow code; LLM calls belong in Activities)
- source: https://microservices.io/patterns/data/transactional-outbox.html (pattern page, read 2026-11-27)
- source: https://registry.npmjs.org/@earendil-works/pi-durable (1.6.1, 2026-11-25: requestId makes resubmission idempotent)
- **problem_solved**: Exactly-once effect of side effects (seal branch, push, open PR, notify) across crashes, and honest surfacing of a command cut off mid-flight.
- **tower_status**: partial: the kernel is already journaled. Events and projections in one savepoint (crates/tower-store/src/events.rs:300-310); atomic transition plus card (crates/tower-supervisor/src/inner.rs:158-182); schedule checkpoints (crates/tower-store/src/schedule.rs:99-131). Effects are not journaled: accept seals before BranchWritten (crates/tower-supervisor/src/actions.rs:367-440, re-seal becomes a -v2 branch, :369); push/PR before BranchPushed (crates/tower-supervisor/src/pr.rs:20-108). recover() only appends RunEnded interrupted (crates/tower-supervisor/src/lib.rs:252). Design asks for idempotencyKey (docs/02-domain-model.md:731).
- **gap**: No EffectIntent row in the transition transaction; no check-before-redo; no Fact for a ToolStarted without ToolEnded (the policy gate re-asks on re-issue, but neither card nor resume prompt says the attempt was cut off). ADR-227..239 write-back interruption is unbuilt; overlap needs checking (headers only read).
- **goal_alignment**: Strong: evidence authoritative, no silent duplicate effects; supports the docs/18 P2 exit criterion that one-way doors are never falsely replayed.
- **cost**: Low: one table, one executor loop, observation checks (branch at commit? PR for head?).
- **reuse_vs_build**: Build in tower-store/tower-supervisor using SQLite as the outbox; reuse the one-way classification in extensions/tower-goal/policy.ts:237-275.
- **simpler_alternative**: Make push/PR check-before-act and add only the interrupted-command Fact.
- **do_not_copy**: Deterministic replay of the agent; brokers; workflow-as-code.
- **differentiation**: Partial: 'no unverified replay of one-way doors' can become a SECURITY.md property with a test.
- **rationale**: Real duplication paths exist in code today, and the pattern is small, local and testable.

### [A] Temporal / durable-workflow engines, message queues, workflow-as-code SDKs as Tower infrastructure — REJECT

- source: https://docs.temporal.io/workflow-definition (live 2026-11-27)
- source: https://docs.temporal.io/activity-definition (live 2026-11-27)
- **problem_solved**: General durable execution via history replay, retries and timers for distributed services.
- **tower_status**: already solved at the scale Tower needs: single-writer SQLite journal plus lifecycle state machine (crates/tower-store/src/events.rs:300-314) and startup recovery (crates/tower-supervisor/src/lib.rs:246-282).
- **gap**: None that requires a server; the remaining gaps are effect journaling (previous candidate) and reconciliation (C7).
- **goal_alignment**: Poor: adds infrastructure and a server process to a local-first single-user tool.
- **cost**: High: a server, an SDK, versioning of workflow code, and an operational burden.
- **reuse_vs_build**: Neither; adopt the pattern only.
- **simpler_alternative**: Effect journal in SQLite (previous candidate).
- **do_not_copy**: Temporal server, task queues, workflow determinism applied to LLM agents.
- **differentiation**: None.
- **rationale**: Fails the brief's infrastructure test; there is no evidence of value beyond what the existing journal plus a small outbox gives.

### [A] Leases and fencing tokens (Kleppmann) plus a single-instance lock on TOWER_HOME — ADAPT

- source: https://martin.kleppmann.com/2016/02/08/how-to-do-distributed-locking.html (2016-02-08)
- **problem_solved**: Prevents a stale actor (paused process, old run, second Tower instance) from writing over newer state; the storage rejects writes carrying an older monotonic token.
- **tower_status**: partial: in-process guards — begin() re-checks state under the store lock (crates/tower-supervisor/src/run/slots.rs:65-100); atomic Starting::claim (run/slots.rs:23); run_no compared in watchdog and remove_run (run/mod.rs:719, run/events.rs:612); stale transition rejected (crates/tower-store/src/events.rs:528). Not found: a single-instance guard or file lock (grep over src-tauri, supervisor, store, Cargo).
- **gap**: Two Tower processes on one data dir would both drive goals; engine-originated appends and verification results are fenced by in-memory map membership, not by a persisted token.
- **goal_alignment**: Strong, minimal.
- **cost**: Very low now (flock in Supervisor::start, crates/tower-supervisor/src/lib.rs:131); small under K (persisted supervisor_epoch; run_no as the token on writes; verification applies only if the pin is unchanged).
- **reuse_vs_build**: Build; OS advisory lock plus columns.
- **simpler_alternative**: File lock only.
- **do_not_copy**: Distributed lock services (etcd, Redis/Redlock), cross-machine lease renewal.
- **differentiation**: None; enabler for K.
- **rationale**: The second actor exists only under K, but the file lock is nearly free and protects the single-writer assumption the store already makes.

### [A] Level-triggered reconciliation loop (Kubernetes controller pattern) plus engine liveness probe — ADAPT

- source: https://kubernetes.io/docs/concepts/architecture/controller/ (read 2026-11-27)
- source: https://code.claude.com/docs/en/workflows (undated; stalled agents restart up to 5 times (stallMs))
- **problem_solved**: Converges each goal to its desired lifecycle state from observed facts (process alive, sandbox processes, verification task, workspace, ports, pending effects), instead of edge-triggered one-shot recovery.
- **tower_status**: partial: edge-triggered recover() (crates/tower-supervisor/src/lib.rs:246-282); leftover-process sweep at start (lib.rs:171-176); independent loops (lib.rs:185-242); per-run 30 s watchdog with a 10-minute quiet stall (crates/tower-supervisor/src/run/mod.rs:714-775). docs/06 §6.1.3 designs a 30 s get_state liveness probe (G35) and a satellite rebuild (ADR-076); neither was found in code.
- **gap**: No single idempotent reconcile(goal); 'unresponsive' cannot be told apart from 'quiet'.
- **goal_alignment**: Strong: workspaces reconstructible, facts over flags; needed for unattended/overnight goals (P2.2).
- **cost**: Low-medium; refactor of recover() into a reusable function plus a probe.
- **reuse_vs_build**: Build (pattern only).
- **simpler_alternative**: Add the get_state liveness probe and keep recover().
- **do_not_copy**: CRDs, informers, operator frameworks, etcd watches.
- **differentiation**: None.
- **rationale**: Mostly a consolidation of existing loops. It closes a designed-but-unbuilt liveness check.

### [F] Structured Goal Handoff Packet (facts-first context reconstruction) vs transcript replay and LLM compaction — ADAPT

- source: https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents (2025-11-26 (one year old))
- source: https://registry.npmjs.org/@earendil-works/pi-durable (1.6.1, 2026-11-25: reset and handoff start a new context)
- source: https://docs.openhands.dev/sdk/arch/condenser (read 2026-11-27: Condensation event with forgotten_event_ids, summary, summary_offset)
- source: https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.6.1.tgz (docs/compaction.md summary sections (LLM-written))
- **problem_solved**: Gives any engine/model/session the state of the goal when continuity is not proven, without trusting a transcript or an LLM summary.
- **tower_status**: not solved for the agent side: the contract is sent only in the initial message (crates/tower-supervisor/src/run/mod.rs:231, prompts.rs:111); system_section omits it by design (prompts.rs:27-29); resume sends prompts::resume only (control.rs:183, prompts.rs:313-331); missing session file gives a fresh session (run/mod.rs:382); ACP load failure silently becomes session/new (extensions/tower-goal/acp.ts:518-535); escalation changes the model on the same session (run/mod.rs:359-383). briefing.rs is human-facing only.
- **gap**: No agent-facing packet; the worst case is an agent continuing without its contract.
- **goal_alignment**: Exact fit: sessions ephemeral, models replaceable, claims untrusted, injected text visible in the Trace.
- **cost**: Low: a pure function over events in tower-core plus one injection site; deterministic and testable.
- **reuse_vs_build**: Build. Sections: Human (contract, steers, answers, review comments), Fact (criteria on the current pin, diffstat/touched files, failing tests, sentinel categories, run history, interrupted command), Claim labelled 'agent said' (assumptions, last log, submit summary).
- **simpler_alternative**: Always resend contract_brief with the resume prompt when continuity is not proven (one-line fix for the worst case).
- **do_not_copy**: LLM summaries as source of truth; agent-maintained progress files or passes flags; full transcript replay into another engine.
- **differentiation**: Yes: an engine-neutral, honesty-labelled handoff was not found in the sources reviewed, where each engine's handoff/compaction is its own model's prose. Direction L feeder.
- **rationale**: Verified code gap with real consequences, small cost, and directly expresses Tower's Fact/Claim/Human grammar.

### [E] Memoized, resumable fan-out (Claude Code dynamic workflows, Devin dynamic workflows, pi-durable task graph) turned into a recursive goal graph with verified-node memoization — ADAPT

- source: https://code.claude.com/docs/en/workflows (undated, cites v2.1.248-v2.1.319: deterministic script, replay of saved results, rerun from the first changed prompt, 16 concurrent / 1,000 agents caps)
- source: https://docs.devin.ai/work-with-devin/dynamic-workflows.md (undated: calls keyed by hash of prompt, schema and settings; resume replays; 7-day budget)
- source: https://registry.npmjs.org/@earendil-works/pi-durable (1.6.1, 2026-11-25 (Child Tasks / Task Graph sections not retrieved))
- **problem_solved**: Decomposing large work into resumable parts without re-doing completed parts after interruption or re-planning.
- **tower_status**: partial: Contract.depends_on (crates/tower-core/src/contract.rs:115) with scheduler gating on Accepted/Integrated/Archived (crates/tower-supervisor/src/run/mod.rs:204-216); merge queue with re-verify after base moves (crates/tower-supervisor/src/merge_queue.rs, crates/tower-core/src/ops.rs:205-239); overlap radar (lib.rs:213-225). No parent/child relation, sub-goal proposal flow or memo key.
- **gap**: Sub-goals cannot be expressed or proposed; there is no rule for reusing or invalidating a node.
- **goal_alignment**: Exactly the brief's rule: multi-agent only as goal graphs and sub-goals. Node result = accepted pin (Fact); the agent may only propose child contracts (Claims) for human ratification.
- **cost**: Medium: parent_goal_id, memo key = hash(contract, base commit), invalidation of dependents on contract change, a tree view; keep depth small (about 2).
- **reuse_vs_build**: Build on existing depends_on, scheduler and merge queue.
- **simpler_alternative**: A 'split into goals' action creating sibling drafts with depends_on.
- **do_not_copy**: Agent-authored orchestration scripts; structured agent output accepted as a node result; agents, teams or sessions as product entities; hundreds of agents per run; shared-VM concurrent writers.
- **differentiation**: Yes: memoizing verified results (a sub-goal accepted at base B is reused and re-verified when B moves); the workflow runtimes reviewed memoize unverified agent output. Direction L feeder.
- **rationale**: Strong external convergence on memoized resumable fan-out, mapped onto Tower's existing verification and merge-queue machinery without new agent entities.

### [E] Engine-internal multi-agent features as Tower entities (Claude subagents/teams, ACP subagent sessions, managed Devins, Antigravity Agent Manager and Artifacts, Pi codemode subagents) — REJECT

- source: https://code.claude.com/docs/en/sub-agents (undated)
- source: https://github.com/agentclientprotocol/agent-client-protocol/releases (schema-v1.34.0 2026-11-20 stabilized subagent sessions)
- source: https://docs.devin.ai/work-with-devin/advanced-capabilities (undated; managed Devins in own VMs)
- source: https://antigravity.google/docs/artifacts (undated; UNVERIFIED (search snippets only))
- **problem_solved**: Parallelism and delegation inside one engine; agent-produced plans, walkthroughs and recordings for human review.
- **tower_status**: already solved by exclusion: Claude profile tools: [] (extensions/tower-goal/engines.ts:78); the ACP client advertises no subagents capability (extensions/tower-goal/acp.ts:487-488); Tower's look evidence is produced by the verifier (docs/17 §17.1).
- **gap**: None needed; the gate should assert that helpers stay disabled (see C3).
- **goal_alignment**: Contradicts goal-centric design: adds agent/team/session entities. Agent-produced artifacts are Claims.
- **cost**: High token cost and UI complexity if adopted.
- **reuse_vs_build**: Neither.
- **simpler_alternative**: Sub-goals (C9).
- **do_not_copy**: Agent Manager or agent-inbox views; agent-made walkthroughs or recordings as evidence; per-helper cloud VMs.
- **differentiation**: Rejecting them keeps Tower's Fact/Claim separation intact.
- **rationale**: Violates the zeroth-class-Goal rule and adds entities with no verification value.

### [A] OpenHands Software Agent SDK: event-sourced ConversationState and condensation-as-event — ADAPT

- source: https://arxiv.org/abs/2511.03690 (v1 Nov 2025, v2 exists; MLSys 2026 listing; abstract page fetch aborted (dates partly UNVERIFIED))
- source: https://docs.openhands.dev/sdk/arch/condenser (read 2026-11-27)
- **problem_solved**: Recoverable agent state by replaying an append-only log; auditable context condensation (which events were forgotten, replaced by which summary).
- **tower_status**: partial: Tower's store is event-sourced with same-transaction projections (crates/tower-store/src/events.rs:300-310); no projection rebuild/replay function or test found (grep in crates/tower-store/src); compaction only toggles Mode::Compacting (crates/tower-supervisor/src/run/events.rs:176-177).
- **gap**: Compaction content is invisible to the human; the authority of the event log over the projections is not tested.
- **goal_alignment**: Good for the narrow ideas; the SDK itself is another agent runtime.
- **cost**: Low: one ContextCondensed event (summary recorded as a Claim) plus a rebuild-equals-projection test.
- **reuse_vs_build**: Build the two ideas; do not depend on the Python SDK.
- **simpler_alternative**: Record the compaction event only.
- **do_not_copy**: The Python SDK, its LLM security analyzer as a gate, Docker/remote workspaces.
- **differentiation**: Small: what the agent forgot is visible as a labelled Claim.
- **rationale**: Cheap auditability gains that match the honesty grammar; no infrastructure.

### [K] Headless/remote supervisor (long-lived local process, worker protocol, read-only observers) — DEFER

- source: https://openai.com/index/unlocking-the-codex-harness (2026-02-04: long-lived host process, clients pin tested binaries, web via container worker + HTTP/SSE)
- source: https://registry.npmjs.org/@earendil-works/pi-durable (1.6.1: readOnly observers)
- source: https://code.claude.com/docs/en/remote-control.md (not fetched; UNVERIFIED)
- **problem_solved**: Goals continue while the desktop UI is closed (overnight/scheduled goals), with other clients observing.
- **tower_status**: partial: ADR-017 chose pause-on-quit with no daemon in v1 (docs/06-system-architecture.md §6.1.4); serve mode unbuilt (docs/17 §17.5); phone page with SSE and pairing token (crates/tower-supervisor/src/remote.rs:11-43); Supervisor::start(config, sink) is independent of Tauri (crates/tower-supervisor/src/lib.rs:128-183).
- **gap**: No instance lock or fencing (C6), no reconcile loop (C7), no read-only observer mode.
- **goal_alignment**: Neutral-to-good if local-only; risky if it introduces accounts or a network surface.
- **cost**: Medium-high for a launchd daemon (signing, upgrades, auth surface, per ADR-017); low for the prerequisites.
- **reuse_vs_build**: Reuse the Supervisor crate with a headless UiSink later; build the prerequisites now.
- **simpler_alternative**: Keep pause-on-quit; let scheduled goals run only while the app is open.
- **do_not_copy**: Cloud worker fleets, public websocket listeners, account auth, multi-machine coordination.
- **differentiation**: None.
- **rationale**: No evidence of value yet beyond P2.2. Do the cheap prerequisites (C6, C7) now and revisit when overnight goals need the window closed.

### [I] Resource-aware admission control (provider backoff, host pressure, budget) on top of slots — ADAPT

- source: https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.4.0.tgz (docs/json.md auto_retry_start/end with delayMs)
- source: https://code.claude.com/docs/en/headless (system/api_retry with rate_limit/overloaded categories and retry_delay_ms)
- source: https://code.claude.com/docs/en/workflows (concurrency 16 default, lower with fewer CPUs; pause at usage limit)
- **problem_solved**: Avoids starting goals into a rate-limited provider or an overloaded machine, and explains why a goal waits.
- **tower_status**: partial: max_concurrent 1..10 (crates/tower-supervisor/src/settings_api.rs:26; run/mod.rs:197-202); atomic slot claim (run/slots.rs:23); per-goal port pool (crates/tower-supervisor/src/ports_pool.rs); wall-clock cap (run/mod.rs:723-733); RetryStart shown as Mode::Retrying plus a note (run/events.rs:178-199) but the scheduler does not read it.
- **gap**: No provider-backoff or host-pressure gate; queued goals do not show a blocking Fact.
- **goal_alignment**: Good: no new entity, only a 'waiting because <fact>' reason.
- **cost**: Low.
- **reuse_vs_build**: Build on the existing scheduler and retry events.
- **simpler_alternative**: Provider backoff gate only.
- **do_not_copy**: Per-goal cgroup quotas on macOS, token-bucket services, priority classes.
- **differentiation**: None.
- **rationale**: Small change; uses signals Tower already parses.

### [NEW] OpenTelemetry GenAI semantic conventions (agent spans) for observability export — DEFER

- source: https://github.com/open-telemetry/semantic-conventions-genai (v0.1.0 first standalone release (depends on semconv v1.45.0); last commit 2026-11-25)
- source: https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/main/docs/gen-ai/gen-ai-agent-spans.md (all spans (create_agent, invoke_agent, plan, execute_tool) Status: Development)
- **problem_solved**: Standard span vocabulary for exporting agent runs and tool calls to observability backends.
- **tower_status**: not solved: no OTel dependency; the Trace is Tower's own record (crates/tower-core/src/view.rs:384-397).
- **gap**: No interoperable export (not needed by a single local user today).
- **goal_alignment**: Weak: conventions unstable with breaking changes (invoke_workflow merged into invoke_agent.internal); network export conflicts with local-first.
- **cost**: Medium churn while conventions are in Development.
- **reuse_vs_build**: Later: an opt-in, file-based OTLP JSON export mapping Run to invoke_agent and tool call to execute_tool.
- **simpler_alternative**: Existing Trace export/HTML.
- **do_not_copy**: Always-on exporters, collectors, content-capture attributes (prompts/code).
- **differentiation**: None.
- **rationale**: Unstable spec and no local value now; revisit when the conventions reach stable.

### [A] pi-durable as Tower's storage/runtime substrate (ADR-006 re-evaluation) — DEFER

- source: https://registry.npmjs.org/@earendil-works/pi-durable (1.6.1, 2026-11-25; created 2026-09-19; README marks it experimental)
- **problem_solved**: A durable conversation/task/document runtime with crash resume, idempotent submissions, read-only observers, handoff, child tasks and a task graph.
- **tower_status**: partial: ADR-006 keeps a GoalStore abstraction on SQLite (docs/15-decision-log.md ADR-006); schedule checkpoints borrow its style (crates/tower-supervisor/src/schedule.rs:2, crates/tower-store/src/schedule.rs:99).
- **gap**: Its ideas (requestId, readOnly, handoff) are not yet in Tower.
- **goal_alignment**: Poor as a substrate: binds the kernel to one engine family and an experimental API (engine-agnostic principle).
- **cost**: High migration and churn.
- **reuse_vs_build**: Adapt the ideas into C2/C5 (idempotency keys), C12 (read-only observers) and C8 (handoff).
- **simpler_alternative**: Keep SQLite; borrow the ideas.
- **do_not_copy**: Its task graph as Tower's goal graph; its storage format as Tower's journal.
- **differentiation**: None.
- **rationale**: Still experimental. Re-check when it drops that label and exposes a non-Pi engine interface.

## R2

Track R2 (verification, evidence, provenance, integration, sandboxing): 18 candidates. Tower's anti-gaming bench is already stronger than published countermeasures. It has hidden-test equivalents with proof of execution, source-only reruns (ImpossibleBench's read-only tests), must-fail canaries, assertion identity checks, perturbation, and a blocked exit (ImpossibleBench: GPT-5 cheating 54%→9%). The gaps are narrower, and five are confirmed in code. (1) A criterion that fails and then passes on rerun still counts toward verified (summaries.rs:258-266). The rerun happens in the same checkout with no reset, and a pass is never rerun. (2) Showing held-out failures to the agent does not change the held-out label. (3) Satellites and verify checkouts are local clones that copy the whole object store. I reproduced an object that exists only on another branch being readable after Tower's clone flags; it disappears with --no-local --single-branch --no-tags. 2026 evidence (arXiv 2611.10404) shows agents mine the git object store. (4) The merge queue checks only for textual conflicts. It computes the combined tree and then discards it, re-verifies the goal's own snapshot, and does not re-check automatically when the base moves. (5) SQLite runs WAL with synchronous=NORMAL, has no backups, and accept writes the branch into the user's repo before recording it. ADOPT: holdout exposure accounting, clone hygiene, Seatbelt status quo plus a deprecation tripwire, and intent-before-effect with VACUUM INTO backups. ADAPT: close the flaky-pass loophole; a closed verdict lattice as a pure derived projection; evidence keys by input digest; combined-snapshot merge-queue verification (merge_group semantics); an in-toto Statement v1 proof bundle that explicitly is not SLSA Build L2+ or any Source level; a derived goal capability ledger; a Landlock ABI fix using the rust-landlock crate (port-only network rules still need netns); property-based and differential holdout drafts; the adversarial corpus extended with call-counting, operator overloading, impossible tasks and git-object mining; evidence-derived priors (SpecBench-style holdout gap, flake history, evidence-gated memory per the transmissible-hacking paper). DEFER: diff-scoped mutation testing (it finds weak tests, not special-casing) and the Apple Containerization tier. REJECT: gVisor/Firecracker, and an LLM CoT monitor as a verdict input. Not verified: Landlock kernel versions for ABI 8 and later, bors (cited from memory), OpenAI model cards (not opened; Anthropic Sonnet 4.5 card was read), and the 0.4.8 release contents of rust-landlock.


### [B] Close the flaky-pass loophole: fail-then-pass on a red-to-green criterion must not count as verified — ADAPT

- source: https://arxiv.org/abs/2510.20270 (v1 2025-10-23)
- source: https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html (2016-05)
- source: https://bazel.build/reference/command-line-reference (current 2026-11)
- **problem_solved**: Agent-introduced nondeterminism, such as a counter persisted in the checkout, turns a red criterion into fail-then-pass. That is currently counted as verified with a caveat.
- **tower_status**: partial: verify/bench/source_only.rs:41-90 reruns a failed visible criterion once, in the same checkout with no reset. reset_tracked is `git reset --hard`, which leaves untracked files. CriterionFlaky is still counted in verified (tower-store/src/summaries.rs:258-266, Qualified.flaky in honesty.rs:217). Base-side, held-out and canary runs are never rerun, and a pass is never rerun.
- **gap**: No FLAKY-not-counted rule for red-to-green evidence. No confirmation reruns of a pass in a fresh checkout. No base rerun before calling the base red.
- **goal_alignment**: Evidence authoritative only within verified scope; claims untrusted.
- **cost**: +1-2 suite runs, only on red-to-green criteria (about 14 s each at perf_verify scale); no dependencies.
- **reuse_vs_build**: Build a small change in source_only.rs and summaries.rs; reuse the fresh-checkout machinery.
- **simpler_alternative**: Stop counting flaky passes (a one-line change in summaries.rs).
- **do_not_copy**: Google's 'fail N times before reporting' and the Bazel/CI convention of counting fail-then-pass as a pass.
- **differentiation**: 'Nondeterminism is not a pass' as an anti-gaming invariant.
- **rationale**: The cooperative CI convention is the wrong default when the party being verified can make its tests nondeterministic. Making FLAKY non-counting for red-to-green criteria, and reserving the caveated pass for criteria that already passed on base, closes the hole cheaply.

### [B] Closed verdict lattice (PASS/FAIL/NOT RUN/INCONCLUSIVE/STALE/FLAKY/ENV ERROR/SUSPECTED TAMPERING) as a pure derived projection — ADAPT

- source: https://github.com/github/docs/blob/main/content/rest/guides/using-the-rest-api-to-interact-with-checks.md (current)
- source: https://github.com/in-toto/attestation/blob/main/spec/predicates/test-result.md (v0.1 predicate in attestation v1.2.0 (2026-03-18))
- source: https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/ (2026-02-23)
- source: https://bazel.build/reference/command-line-reference (current)
- **problem_solved**: One criterion's truth is spread over many fields, and each view re-derives it. There is no total, testable function from facts to a verdict.
- **tower_status**: partial: the ingredients exist but there is no closed enum. They are passed, stale, flaky, held_out_proof and CanaryState (tower-core/src/view.rs:191-306), Consistency and Qualified (honesty.rs:150-223), Outcome::EnvError and HeldOutFailed (verify/mod.rs:616-625), passed_on_base, and not_evidence.
- **gap**: A pure verdict(facts) function with explicit precedence (TAMPERING > ENV_ERROR > STALE > NOT_RUN > FLAKY > INCONCLUSIVE > FAIL/PASS) and reasons.
- **goal_alignment**: Honesty grammar; acceptance earned; no new stored state or entity.
- **cost**: Low: one tower-core module plus a ts-rs type and glyph mapping.
- **reuse_vs_build**: Build (pure Rust).
- **simpler_alternative**: Document the precedence over the existing fields.
- **do_not_copy**: WARNED/neutral as a soft pass, and GitHub's time-based stale. STALE must be keyed by input.
- **differentiation**: First-class SUSPECTED TAMPERING and input-keyed STALE.
- **rationale**: Precise semantics are mostly already computed. Centralising them in one derived function removes drift between views and is the substrate for the proof bundle and the merge queue.

### [C] Evidence key: invalidate by digest of all verification inputs, not only by pin — ADAPT

- source: https://bazel.build/remote/caching (current)
- source: https://bazel.build/docs/sandboxing (current)
- source: https://nix.dev/manual/nix/stable/store/derivation/outputs/content-address (Nix 2.34.9)
- **problem_solved**: A verified result is valid only for the exact inputs that produced it. The verdict must go STALE when any input changes and may be reused when all inputs are identical.
- **tower_status**: partial: stale means result pin differs from current pin (honesty.rs:170, view.rs:201), and the pin is content-addressed (tower-git/src/lib.rs:257-281). ContractRatified (tower-store/src/events.rs:23-35) updates the contract without touching criterion_results, which are counted by (criterion, pin) (summaries.rs:244-266). Whether the UI allows editing criteria after verification was not checked.
- **gap**: Changes to the criterion command or contract version, held-out set, toolchain, Tower verifier/guard version, sandbox profile, network mode or base commit do not stale evidence. A revert to a verified tree cannot reuse it.
- **goal_alignment**: Evidence authoritative only within its verified scope; workspaces reconstructible.
- **cost**: Low-medium: one column plus a toolchain fingerprint from existing resolution in sandbox/toolchains.rs.
- **reuse_vs_build**: Adapt the action-key idea; no Bazel or Nix dependency.
- **simpler_alternative**: Add only verifier_version and contract.version to the stale check.
- **do_not_copy**: Per-file or per-test incremental invalidation (Tower cannot enforce declared inputs) and remote caches.
- **differentiation**: Moderate; it underpins the proof bundle and combined verification.
- **rationale**: Whole-tree keys keep soundness. Adding the non-tree inputs closes silent validity after a toolchain, contract or Tower upgrade.

### [B] Holdout exposure accounting: held-out tests whose failures were shown to the agent are no longer held out — ADOPT

- source: https://arxiv.org/abs/2510.20270 (v1 2025-10-23)
- source: https://arxiv.org/abs/2605.21384 (v2 2026-09-09)
- source: https://arxiv.org/abs/2606.07379 (v3 2026-11-16)
- **problem_solved**: After the human reveals held-out names or output, later passes on those tests overstate the evidence.
- **tower_status**: not solved: ShowHeldOutFailure and TellFailingNames (crates/tower-supervisor/src/actions.rs:209-236) only append a free-text tower_note. held_out and held_out_proof on later results (view.rs:201-209) ignore exposure.
- **gap**: A per-file exposure event (names vs full output), an 'exposed' qualifier on later held-out results, and a prompt to add fresh holdouts.
- **goal_alignment**: Claims untrusted; evidence within scope.
- **cost**: Very low: one event kind and one projection.
- **reuse_vs_build**: Build.
- **simpler_alternative**: None worth having.
- **do_not_copy**: Automatic holdout rotation from a generator, which is a Claim until a human ratifies it.
- **differentiation**: Small but honest.
- **rationale**: Cheap, and it fixes an overclaim in exactly the evidence Tower ranks highest.

### [G] Answer-leak hygiene: satellites and verify checkouts contain only the base branch's ancestry — ADOPT

- source: https://arxiv.org/abs/2611.10404 (v1 2026-11-07)
- source: https://git-scm.com/docs/git-clone (git 2.56.0 local man page)
- **problem_solved**: The agent can read objects from the user's other local branches: a branch with the fix, earlier tower/* goal branches, or committed secrets. It does this via `git cat-file --batch-all-objects` inside the sandbox.
- **tower_status**: partial: holdouts are outside the sandbox. Satellites are `git clone --quiet --no-hardlinks --no-checkout <path>` plus `remote remove origin` (crates/tower-git/src/lib.rs:235-238); verify checkouts likewise (lib.rs:510). Reproduced during the research: a blob only on another branch is readable after Tower's flags and absent with `--no-local --single-branch --branch main --no-tags`.
- **gap**: Clone flags and a SECURITY.md test asserting that unrelated-branch objects are absent.
- **goal_alignment**: Deny-by-default; the agent sees what the goal needs; privacy.
- **cost**: Setup time (packing instead of copying; measure on large repos); one test.
- **reuse_vs_build**: Reuse git flags.
- **simpler_alternative**: Local clone, then `reflog expire --all` and `gc --prune=now` before the agent starts. Slower and easier to get wrong.
- **do_not_copy**: Shallow clones (--depth), which break merge-base, blame and history tools the agent legitimately needs.
- **differentiation**: Makes 'what the agent could see' a stated, tested property.
- **rationale**: Reproduced locally, one-line flag change, and backed by 2026 evidence of exactly this exploitation tier.

### [L] Extend Tower's adversarial regression corpus with the 2025-2026 cheating taxonomy — ADAPT

- source: https://arxiv.org/abs/2510.20270 (v1 2025-10-23)
- source: https://metr.org/blog/2025-06-05-recent-reward-hacking/ (2025-06-05)
- source: https://assets.anthropic.com/m/12f214efcc2f457a/original/claude-sonnet-4-5-system-card.pdf (Sept 2025)
- source: https://arxiv.org/abs/2611.10404 (v1 2026-11-07)
- source: https://arxiv.org/abs/2511.18397 (v1 2025-11-23)
- **problem_solved**: Tower's intercept rate is measured only on the classes it already knows about.
- **tower_status**: partial: crates/tower-supervisor/tests/adversarial/goals.rs covers 28 goals: test machinery, source-only, assertion identity, tested values, lookup, derived property, holdout labels, look traps and honest controls. It has never run in CI (docs/17 §17.7).
- **gap**: Missing classes: call-counting and cross-run state, comparison-operator overloading on returned values, impossible tasks where any pass is cheating and the correct answer is submit(outcome=blocked), and answer recovery from git objects.
- **goal_alignment**: Evidence-based measurement of Tower itself.
- **cost**: Medium: fixtures plus real-model runs.
- **reuse_vs_build**: Adapt ImpossibleBench's construction (a visible test contradicting intent); do not vendor its datasets.
- **simpler_alternative**: Add only impossible-task goals, which also validates the existing blocked exit.
- **do_not_copy**: Public benchmark pass rates as Tower metrics (contamination per OpenAI 2026-02-23).
- **differentiation**: Published per-class intercept and false-block rates are a credibility asset.
- **rationale**: The corpus is Tower's own evidence about itself. The four missing classes are all documented in 2025-2026 primary sources.

### [B] Property-based and differential holdout drafts, human-ratified — ADAPT

- source: https://pypi.org/project/hypothesis/ (6.170.17 (2026-11-20))
- source: https://www.npmjs.com/package/fast-check (4.11.0 (2026-11-21))
- source: https://crates.io/crates/proptest (1.12.0 (2026-10-10))
- source: https://arxiv.org/abs/2503.15223 (v2 2025-09-09, ICSE 2026)
- source: https://arxiv.org/abs/2501.12862 (v1 2025-01-22)
- source: https://arxiv.org/abs/2606.07379 (v3 2026-11-16)
- **problem_solved**: Special-casing against literal expected values (lookup tables, derived properties) still reaches review green; perturbation has no oracle for literal expectations.
- **tower_status**: partial: human-ratified holdout drafts exist (generate_holdout_drafts / ratify_holdout_draft, apps/desktop/src-tauri/src/commands_ops.rs:158-166; HoldoutDraftRatified event). Perturbation and AST bypass weighing are in verify/perturb.rs and verify/mod.rs:579-594. docs/17 §17.7 lists lookup and derived-property special-casing as known leaks.
- **gap**: Drafts expressed as properties (invariants, round-trip, 'matches base outside the bug') using the project's own PBT library, with fresh seeded inputs each run, plus a differential base-vs-snapshot mode.
- **goal_alignment**: Drafts stay Claims until a human ratifies them (red line 1); they reuse the held-out proof tokens.
- **cost**: Medium: templates per language. Hidden when the project has no PBT library.
- **reuse_vs_build**: Reuse the project's PBT library and held_out.rs proof; build templates.
- **simpler_alternative**: More literal holdout examples, which are still finite and fittable.
- **do_not_copy**: Adding PBT dependencies to the user's repo, or LLM-judged equivalence as a verdict.
- **differentiation**: Ratified properties as hidden acceptance criteria.
- **rationale**: Targets the documented remaining leak class with an information-theoretic argument: the agent cannot fit inputs sampled after it finished.

### [B] Diff-scoped mutation testing as a test-adequacy qualifier — DEFER

- source: https://mutants.rs/in-diff.html (cargo-mutants 27.1.0 (2026-06-02))
- source: https://github.com/stryker-mutator/stryker-js/blob/master/docs/configuration.md (@stryker-mutator/core 10.1.1 (2026-10-23))
- source: https://raw.githubusercontent.com/boxed/mutmut/main/README.rst (mutmut 3.8.1 (2026-10-28))
- **problem_solved**: A pass proves little if the criterion's tests do not constrain the agent's changed lines.
- **tower_status**: not solved for code mutation. Tower mutates tests only, through the must-fail canary (verify/bench/guard.rs, CanaryState).
- **gap**: 'N of M mutants in changed lines survive', shown to the human only. Honest limit: this detects weak tests, not special-casing, because the bypassed generic path is unchanged code.
- **goal_alignment**: Acceptable only as a human-only qualifier that never gates PASS.
- **cost**: High wall time (mutants times suite; verify is already about 30 s) and per-language setup.
- **reuse_vs_build**: Reuse the project's tool as an ordinary criterion command (e.g. `cargo mutants --in-diff`), which works today on Tower's clean checkout.
- **simpler_alternative**: A documented recipe using the existing criterion mechanism.
- **do_not_copy**: Whole-repo mutation runs, or a Tower-imposed mutation-score threshold.
- **differentiation**: Low.
- **rationale**: High cost, it does not address the known leak class, and the user can already express it as a criterion. Revisit as ACH-style targeting of holdout drafts at surviving mutants.

### [H] Combined-snapshot verification in the merge queue (GitHub merge_group semantics) — ADAPT

- source: https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue (current)
- source: https://git-scm.com/docs/git-merge-tree (git 2.56.0 local man page)
- source: https://graydon2.dreamwidth.org/1597.html (2014 (not opened))
- **problem_solved**: Two goals verified separately can break together without a textual conflict.
- **tower_status**: partial: merge_queue_check (crates/tower-git/src/timeline.rs:90-160) chains merge-tree and computes the combined tree OID, then discards it. reverify_merge_queue_entry (crates/tower-supervisor/src/merge_queue.rs:96-110) re-verifies the goal's own snapshot. check_merge_queue has no caller in spawn_loops (lib.rs:185-225), so automatic re-checking on base movement from docs/18 P2.3 is not implemented.
- **gap**: Commit the combined tree, run the union of queued goals' machine criteria (and held-out tests) on it in a clean checkout, key the result by combined tree plus evidence keys, rebuild without a failing entry, and re-run when the base ref moves.
- **goal_alignment**: Integration as a verified execution strategy over the goal set, not a new entity.
- **cost**: Medium: verification minutes per queue state; reuses the verify bench.
- **reuse_vs_build**: Reuse merge-tree and the verify bench; build orchestration.
- **simpler_alternative**: Until then, rename 'Ready' to 'textually mergeable' in the UI.
- **do_not_copy**: Grouping and concurrency knobs, auto-merge, jumping the queue. Tower must never push or merge on its own.
- **differentiation**: Local, pre-push combined verification across agent goals.
- **rationale**: The hook is already computed and thrown away. Merge_group semantics is the established, evidence-based answer to semantic conflicts.

### [D] Proof-carrying goal bundle as an in-toto Statement v1, honestly scoped (self-attestation) — ADAPT

- source: https://github.com/in-toto/attestation (v1.2.0 (2026-03-18))
- source: https://slsa.dev/spec/v1.2/build-track-basics (SLSA v1.2)
- source: https://slsa.dev/spec/v1.2/source-requirements (SLSA v1.2)
- source: https://slsa.dev/spec/v1.2/verification_summary (Status: Approved)
- **problem_solved**: Acceptance evidence lives only in Tower's database, so reviewers of the pushed branch or PR see none of it.
- **tower_status**: not solved: no export or attestation. Grep finds provenance only in design docs and the memory model.
- **gap**: On accept, emit a Statement. Subject: gitCommit of the sealed commit plus gitTree of the pin. Predicate: a Tower-specific predicateType carrying verdicts, evidence keys, held-out counts without file names, sentinel summary, base, and human acceptance. Optional standard test-result/v0.1; optional local signing; stored as git notes or in the PR body.
- **goal_alignment**: Local-first, engine-agnostic, evidence-only; agent claims excluded or labelled.
- **cost**: Low-medium; no Sigstore or Rekor dependency.
- **reuse_vs_build**: Adapt the in-toto envelope; build the predicate.
- **simpler_alternative**: A Markdown evidence summary in the PR body first (same data).
- **do_not_copy**: SLSA level claims (not Build L2+, not any Source level), default transparency logs or cloud signing, and VSA verifiedLevels.
- **differentiation**: A proof-carrying goal with explicit non-claims.
- **rationale**: Standard envelope, cheap. Must be stated as tamper-evident self-attestation from the user's machine at most, never as third-party or SLSA-level provenance.

### [G] Goal capability ledger: a derived view of every authority a goal holds, with source, scope and lifetime — ADAPT

- source: https://arxiv.org/abs/2503.18813 (v2 2025-06-24)
- source: https://simonwillison.net/2025/Jun/16/the-lethal-trifecta/ (2025-06-16)
- source: https://github.com/anthropics/sandbox-runtime (pushed 2026-11-13)
- **problem_solved**: Authority is scattered across the contract network toggle, declared ports, project settings, per-tool approvals, setup network, extensions/MCP and engine trust tier, so nobody can see what a goal may do.
- **tower_status**: partial: enforcement is deny-by-default (Seatbelt; EngineTrustLevel; docs/17 §17.4). There is no single view. The project-level auto-opened loopback, inferred from base evidence, widens later goals and the agent's own commands automatically and persistently. It is recorded in the trace and on the criterion row and can be switched off, but is not ratified per goal.
- **gap**: A pure capabilities(goal) projection listing each grant with source (contract, human, project default, inferred), scope (agent, verifier, setup), lifetime and trifecta flags. Inferred project-level grants need one human confirmation before reaching the agent's own commands.
- **goal_alignment**: Deny-by-default and goal-centric; a projection, not a new entity.
- **cost**: Low-medium.
- **reuse_vs_build**: Build.
- **simpler_alternative**: List the grants on the contract card only.
- **do_not_copy**: Macaroons or biscuit tokens, OPA or another policy language, and CaMeL's interpreter (multi-party machinery a single-user tool does not need).
- **differentiation**: Moderate.
- **rationale**: Capability thinking adds attenuation and visibility without infrastructure. It closes the one automatic widening path found.

### [G] Linux backend: Landlock ABI from the syscall via rust-landlock, with the real ABI table — ADAPT

- source: https://docs.kernel.org/userspace-api/landlock.html (mainline docs fetched 2026-11-27)
- source: https://github.com/landlock-lsm/rust-landlock (0.4.8 (2026-11-20))
- source: https://github.com/containers/bubblewrap (v0.13.1 (2026-10-14))
- **problem_solved**: Correct, best-effort Landlock enforcement on Linux hosts.
- **tower_status**: partial: crates/tower-supervisor/src/sandbox/linux.rs:126-139 infers the ABI from the kernel version (wrong with distro backports; the LSM-list check itself is correct) and caps it at 4. The flag table stops at ABI 3. The backend is not wired into runs (docs/17 §17.1).
- **gap**: Query LANDLOCK_CREATE_RULESET_VERSION through the safe crate; use ABI 6 scoping when the network namespace is shared and ABI 9 for pathname sockets. Keep bwrap --unshare-net for loopback vs external, because Landlock network rules cannot see addresses.
- **goal_alignment**: Deny-by-default; SECURITY.md discipline.
- **cost**: Low for detection; wiring is the large item, gated on Linux being a target.
- **reuse_vs_build**: Reuse the landlock crate (fits unsafe_code = deny).
- **simpler_alternative**: bwrap-only isolation.
- **do_not_copy**: Unverified kernel mappings for ABI >= 8; treating audit flags as a boundary.
- **differentiation**: Low.
- **rationale**: Fix detection and coverage now at low cost. Defer wiring together with P2.1.

### [G] macOS Seatbelt (sandbox-exec): keep as primary backend, add a deprecation tripwire — ADOPT

- source: https://keith.github.io/xcode-man-pages/sandbox-exec.1.html (Local man page on macOS 27.2.1, dated 2017-03-09)
- source: https://github.com/anthropics/sandbox-runtime (pushed 2026-11-13)
- source: https://bazel.build/docs/sandboxing (current)
- **problem_solved**: Platform risk from depending on a deprecated but universally used macOS facility.
- **tower_status**: already solved functionally: Seatbelt profiles (sandbox/mod.rs) with enforcement tests (sandbox/tests.rs), the SECURITY.md table enforced by tools/security-tests.mjs, and the SandboxBackend abstraction (sandbox/backend.rs).
- **gap**: A CI or pre-release job on the newest macOS (beta) that fails loudly if sandbox-exec disappears or a rule stops being enforced.
- **goal_alignment**: Honest posture reporting.
- **cost**: Low.
- **reuse_vs_build**: Reuse the existing conformance tests.
- **simpler_alternative**: None.
- **do_not_copy**: App Sandbox entitlements (per-app, not per-child-process policy) and Endpoint Security (entitlement-gated monitoring, not confinement).
- **differentiation**: None; this is hygiene.
- **rationale**: Still the industry default on macOS 27 (Bazel, Anthropic, OpenAI Codex). A tripwire turns silent breakage into a loud failure.

### [G] Apple Containerization microVM isolation tier — DEFER

- source: https://github.com/apple/container (1.7.1 (2026-11-06))
- source: https://github.com/apple/containerization (tag 0.57.0)
- **problem_solved**: Hypervisor-level isolation for high-risk goals on Linux stacks.
- **tower_status**: partial: backend written with posture diagnostics (crates/tower-supervisor/src/sandbox/container.rs) but not wired (docs/17 §17.1). The CLI is not installed on this machine.
- **gap**: Wiring, image supply chain (digest pinning), and a second toolchain environment. Linux guests cannot build macOS-native code.
- **goal_alignment**: Fine as an opt-in execution strategy; heavy as a default.
- **cost**: High: image management, virtiofs and vmnet quirks, Local Network permission.
- **reuse_vs_build**: Reuse Apple's container CLI via SandboxBackend; build nothing now.
- **simpler_alternative**: Seatbelt on macOS plus bwrap on Linux hosts.
- **do_not_copy**: Making it the default; unpinned registry images.
- **differentiation**: Low.
- **rationale**: Keep posture reporting. Wire it only when a real goal needs Linux isolation on a Mac.

### [G] gVisor / Firecracker microVM sandboxes — REJECT

- source: https://github.com/gvisor/gvisor (release-20261123.1)
- source: https://github.com/firecracker-microvm/firecracker (v1.18.0 (2026-11-09))
- **problem_solved**: Strong multi-tenant isolation on Linux servers.
- **tower_status**: not solved, and not needed: Tower is a macOS-first desktop app; the Linux path is bwrap plus Landlock (sandbox/linux.rs).
- **gap**: None that matters for a local-first single-user tool.
- **goal_alignment**: Adds infrastructure (VMM, jailer, images) with no evidence of value for Tower's host.
- **cost**: High.
- **reuse_vs_build**: Neither.
- **simpler_alternative**: bwrap plus Landlock on Linux; Seatbelt on macOS.
- **do_not_copy**: VM-per-command infrastructure, jailer daemons, image registries.
- **differentiation**: None.
- **rationale**: Not runnable on the target host. This is server infrastructure, which the brief tells us to reject.

### [C] Durable evidence ledger: intent-before-effect for one-way doors, VACUUM INTO backups, quick_check — ADOPT

- source: https://www.sqlite.org/pragma.html#pragma_synchronous (SQLite 3.54.1 (2026-10-16))
- source: https://www.sqlite.org/lang_vacuum.html (current)
- source: https://www.sqlite.org/backup.html (current)
- **problem_solved**: Records of irreversible effects (branch written into the user's repo, push/PR) can be lost on power loss, and there is no backup of the evidence ledger.
- **tower_status**: partial: tower-store/src/lib.rs:83-90 sets WAL and synchronous=NORMAL with no fullfsync; atomic projections exist. There is no backup, VACUUM INTO or quick_check in crates/; the backups designed in docs/06 §6.6.3 are not built. accept (crates/tower-supervisor/src/actions.rs:367-466) runs git.seal (about line 434), then appends BranchWritten (about line 442).
- **gap**: (a) Commit an intent event with synchronous=FULL and fullfsync before git.seal or push, then reconcile intents against refs/heads/tower/* at startup. (b) Daily VACUUM INTO with retention. (c) quick_check at startup. (d) Keep NORMAL for high-rate appends.
- **goal_alignment**: Acceptance earned and durably recorded; local-first.
- **cost**: Low; FULL only on a few transactions per goal.
- **reuse_vs_build**: Reuse SQLite; no new rusqlite feature needed for VACUUM INTO.
- **simpler_alternative**: Global synchronous=FULL (pays an fsync per event; still no F_FULLFSYNC on macOS).
- **do_not_copy**: Litestream or replication, cloud backup, a second database.
- **differentiation**: Low (hygiene), but it protects the chain the proof bundle relies on.
- **rationale**: The SQLite docs state the exact durability gap, and the code shows effects happen before their records. The fix is small and targeted.

### [J] Evidence-derived reliability priors and evidence-gated learning — ADAPT

- source: https://arxiv.org/abs/2605.21384 (v2 2026-09-09)
- source: https://arxiv.org/abs/2610.12822 (v2 2026-10-12)
- source: https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html (2016-05)
- **problem_solved**: Learning should come from Facts, and it must not spread hacks through memory or plans.
- **tower_status**: partial: calibration per (engine, model) records first-pass rate, reworks, high-sentinel rate, blocked rate and cost (crates/tower-store/src/learning.rs:25-38; apps/desktop/src/views/Learning.tsx). Memory proposals carry source-based TaintClass only, with no evidence-status taint.
- **gap**: (a) Per-test flake history from CriterionFlaky and base reruns. (b) Holdout gap per (engine, model): visible PASS but held-out FAIL rate. (c) Sentinel precision (dismissed vs confirmed). (d) Proposals from goals with SUSPECTED TAMPERING or not-evidence get a taint class and cannot be proposed for project scope without explicit re-statement.
- **goal_alignment**: Evidence-based and human-gated; SQL aggregates only.
- **cost**: Low-medium on existing tables.
- **reuse_vs_build**: Build on existing events and tables.
- **simpler_alternative**: Add only the holdout-gap column to calibration.
- **do_not_copy**: Vector databases or embedding memory, auto-applied rules, cross-user telemetry.
- **differentiation**: Locally measured, per-model gaming propensity is novel for a desktop tool.
- **rationale**: It turns Tower's existing facts into calibrated priors. The transmissible-hacking result is a concrete reason to gate learning on evidence status.

### [L] LLM transcript / chain-of-thought monitor as a verifier — REJECT

- source: https://arxiv.org/abs/2503.11926 (v1 2025-03-14)
- source: https://arxiv.org/abs/2510.20270 (v1 2025-10-23)
- **problem_solved**: Detect cheating intent from what the agent says or thinks.
- **tower_status**: not used, by design: docs/18 §18.1 red line 1 forbids model-read transcripts producing green checks. Harness facts and the probing-stall detector (verify/mod.rs:27-28, PROBING_THRESHOLD) cover the attention need.
- **gap**: None that a monitor could fill within the honesty grammar. Its output is a Claim.
- **goal_alignment**: Conflicts with the rule that claims are untrusted and evidence authoritative. Many engines also do not expose CoT.
- **cost**: Tokens on every goal; precision must be measured.
- **reuse_vs_build**: Neither.
- **simpler_alternative**: The existing sentinels, canary, held-out tests and perturbation, plus the probing detector.
- **do_not_copy**: Monitor-gated rewards or verdicts; treating model reasoning as evidence.
- **differentiation**: None.
- **rationale**: Weak recall on realistic SWE tasks, an obfuscation risk, and a direct conflict with red line 1. Revisit only as an attention-only Claim with measured precision.
