/** View routing: a small stack, so Esc and ⌘[ always go back one step. */
import { createSignal } from "solid-js";

export type Route =
  | { name: "overview" }
  | { name: "inbox" }
  | { name: "learning" }
  | { name: "operations" }
  | { name: "goal"; id: string }
  | { name: "review"; id: string }
  | { name: "new"; projectId?: string; draftId?: string; amendId?: string }
  | { name: "settings" };

const [stack, setStack] = createSignal<Route[]>([{ name: "overview" }]);

export function route(): Route {
  const s = stack();
  return s[s.length - 1];
}

/** How one view gives way to the next: a plain crossfade, a change of space, or the queue turning a page. */
export type TransitionKind = "view" | "space" | "page";

/**
 * A change of view is a short crossfade (120ms) so the eye keeps its place;
 * entering or leaving review is a change of space (full screen, no title
 * bar) and gets the longer spatial one (docs/12 §12.7: 220ms). The queue's
 * step from one review to the next is a page turn in the same space: the
 * file tree stays put and only the diff changes, over the short crossfade.
 * Nothing animates when the system asks for reduced motion.
 */
export function transitionKind(from: Route, to: Route): TransitionKind {
  if (from.name === "review" && to.name === "review") return "page";
  return from.name === "review" || to.name === "review" ? "space" : "view";
}

let latest: ViewTransition | null = null;
function transition(from: Route, to: Route, apply: () => void) {
  const dvt = document as Document & { startViewTransition?: (cb: () => void) => ViewTransition };
  if (!dvt.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return apply();
  document.documentElement.dataset.transition = transitionKind(from, to);
  const vt = dvt.startViewTransition(apply);
  latest = vt;
  // A move made before this one has drawn aborts it: the view is changed all the same, and the kind is the next one's.
  vt.ready.catch(() => {});
  void vt.finished.finally(() => latest === vt && delete document.documentElement.dataset.transition);
}

/** The goal whose page or review was opened last: back on the board, its line is the one selected. */
export let lastGoal: string | null = null;

const leaveReviewListeners = new Set<() => void>();

/** Registers a callback invoked when committed navigation leaves a review route for any non-review route. */
export function onLeaveReview(cb: () => void): () => void {
  leaveReviewListeners.add(cb);
  return () => void leaveReviewListeners.delete(cb);
}

function notifyLeaveReview() {
  for (const cb of leaveReviewListeners) cb();
}

function place(r: Route, replace = false) {
  const from = route();
  if ("id" in r) lastGoal = r.id;
  // Top-level destinations reset the stack; detail views push onto it (or replace the top entry).
  if (r.name === "overview") setStack([r]);
  else if (r.name === "inbox" || r.name === "learning" || r.name === "operations" || r.name === "settings")
    setStack([{ name: "overview" }, r]);
  else if (replace) setStack((s) => [...s.slice(0, -1), r]);
  else setStack((s) => [...s, r].slice(-12));
  if (from.name === "review" && r.name !== "review") notifyLeaveReview();
}

/** Whether the view may be left now: true or false at once, or a question (unsaved work) answered later. */
type LeaveGuard = () => boolean | Promise<boolean>;
let guard: LeaveGuard | null = null;
let asking = false;

/** A view holding work that leaving would lose registers this; every way out (keys, sidebar, menu) asks it first. */
export function guardLeave(g: LeaveGuard): () => void {
  guard = g;
  return () => void (guard === g && (guard = null));
}

/** True when the move is held: refused, or waiting on the question, after which a yes makes it (once). */
function held(move: () => void): boolean {
  if (!guard) return false;
  if (asking) return true;
  const ok = guard();
  if (typeof ok === "boolean") return !ok;
  asking = true;
  void ok.catch(() => false).then((yes) => {
    asking = false;
    if (yes) (guard = null, move());
  });
  return true;
}

export function go(r: Route, opts: { animate?: boolean; replace?: boolean } = {}) {
  const cur = route();
  if (JSON.stringify(cur) === JSON.stringify(r) || held(() => go(r, opts))) return;
  if (opts.animate === false) place(r, opts.replace);
  else transition(cur, r, () => place(r, opts.replace));
}

/** The project fields a "fix it in the project settings" link can point at. */
export type ProjectField = "test" | "setup" | "local" | "holdout";
let pendingField: { project: string; field: ProjectField } | null = null;

/** Settings, opened on one project's block with one of its fields in view and focused: where a card or a line says the fix is. */
export function goProjectSetting(project: string, field: ProjectField) {
  pendingField = { project, field };
  go({ name: "settings" });
}

/** For the project block as it mounts: the field a link sent you to, once. */
export function takeProjectField(project: string): ProjectField | null {
  if (pendingField?.project !== project) return null;
  const f = pendingField.field;
  pendingField = null;
  return f;
}

export function back() {
  const s = stack();
  if (s.length <= 1 || held(back)) return;
  const from = s[s.length - 1];
  const to = s[s.length - 2];
  transition(from, to, () => {
    // Several Back requests can be waiting for their transition callbacks at once.
    const current = stack();
    if (current.length <= 1) return;
    const leaving = current[current.length - 1].name === "review" && current[current.length - 2].name !== "review";
    setStack(current.slice(0, -1));
    if (leaving) notifyLeaveReview();
  });
}

export function canGoBack(): boolean {
  return stack().length > 1;
}
