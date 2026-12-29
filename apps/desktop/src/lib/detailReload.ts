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

/** Throttle window (ms) for coalescing bursts of detail-invalidating trace events. */
export const DETAIL_RELOAD_DEBOUNCE_MS = 800;

/**
 * Schedules at most one `reload` per `delayMs` window so bursts coalesce
 * without letting a sustained event stream postpone refreshes indefinitely.
 */
export function createDetailReloader(reload: () => void, delayMs = DETAIL_RELOAD_DEBOUNCE_MS) {
  let timer: number | undefined;
  const cancel = () => {
    if (timer === undefined) return;
    clearTimeout(timer);
    timer = undefined;
  };
  const schedule = () => {
    if (timer !== undefined) return;
    timer = window.setTimeout(() => {
      timer = undefined;
      reload();
    }, delayMs);
  };
  return { schedule, cancel };
}
