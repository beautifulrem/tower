/** Trace event kinds that do not change goal detail (criteria, claims, runs, sentinels). */
export const DETAIL_IRRELEVANT = new Set([
  "tool_started",
  "tool_ended",
  "mode_changed",
  "assistant_message",
  "cost_updated",
  "inbox_opened",
  "inbox_resolved",
  "steered",
  "injected",
  "note",
  "pr_checked",
]);

/** Debounce window (ms) for coalescing bursts of detail-invalidating trace events. */
export const DETAIL_RELOAD_DEBOUNCE_MS = 800;
