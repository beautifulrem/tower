/**
 * The review queue: every goal ready to accept, stepped through one after
 * another. Accepting or sending one back opens the next instead of going
 * back to the list. Kept in sessionStorage so a reload does not lose the
 * place; empty means no queue is running.
 */
import { createSignal } from "solid-js";

import { isBlocking } from "./labels";
import { go, onLeaveReview } from "./nav";
import { state } from "../data/store";

const KEY = "tower.reviewQueue";

const read = (): string[] => {
  try {
    const v = JSON.parse(sessionStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
};

const [queue, setQueueSignal] = createSignal<string[]>(read());

function write(ids: string[]) {
  setQueueSignal(ids);
  try {
    sessionStorage.setItem(KEY, JSON.stringify(ids));
  } catch {
    // A webview that denies storage can still run the queue in memory.
  }
}

/** The goals still to review, in order (reactive). */
export const reviewQueue = queue;

/** Starts a queue over `ids` and returns the first to open, or null. */
export function startQueue(ids: string[]): string | null {
  write([...ids]);
  return ids[0] ?? null;
}

/** Where `id` stands in the queue: `{ i, n }` (1-based), or null when it is not queued. */
export function queuePosition(id: string): { i: number; n: number } | null {
  const q = queue();
  const i = q.indexOf(id);
  return i < 0 ? null : { i: i + 1, n: q.length };
}

/**
 * Called when `id` is done (accepted or sent back): removes it and returns
 * the next goal to open, or null when the queue is finished (and cleared).
 */
export function advanceQueue(id: string): string | null {
  const q = queue();
  const i = q.indexOf(id);
  if (i < 0) return null;
  const next = q[i + 1] ?? null;
  write(next ? q.slice(i + 1) : []);
  return next;
}

export function clearQueue() {
  write([]);
}

onLeaveReview(clearQueue);

/** Every goal waiting for your review, in the inbox's order: one queue, whether it starts from the sidebar, the palette, the inbox or ⇧R. */
export const toReviewIds = (): string[] => state.inbox.filter((i) => !isBlocking(i)).map((i) => i.goal_id);

/** Starts the queue over every goal to review and opens the first. */
export function reviewEach() {
  const first = startQueue(toReviewIds());
  if (first) go({ name: "review", id: first });
}
