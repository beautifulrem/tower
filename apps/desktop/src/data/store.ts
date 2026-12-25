/**
 * The renderer's read-only replica (ADR-005): one snapshot of the supervisor,
 * then its updates in the order of their numbers. Nothing here is
 * authoritative, and nothing but this file writes it.
 */
import { batch } from "solid-js";
import { createStore, produce, reconcile } from "solid-js/store";

import type { EngineDescriptor } from "../gen/EngineDescriptor";
import type { Envelope } from "../gen/Envelope";
import type { EnvironmentStatus } from "../gen/EnvironmentStatus";
import type { GoalSummary } from "../gen/GoalSummary";
import type { InboxItem } from "../gen/InboxItem";
import type { ProjectView } from "../gen/ProjectView";
import type { QuietHours } from "../gen/QuietHours";
import type { SandboxPosture } from "../gen/SandboxPosture";
import type { Settings } from "../gen/Settings";
import type { Snapshot } from "../gen/Snapshot";
import type { ToastLevel } from "../gen/ToastLevel";
import type { TraceEntry } from "../gen/TraceEntry";
import type { UiUpdate } from "../gen/UiUpdate";
import { ensureLocale, localeOf } from "../lib/i18n";
import { go, route } from "../lib/nav";
import { setThemeChoice } from "../lib/theme";
import { api, errorText, onGoalGone, onOpen, onUpdate } from "./api";

export interface ToastAction {
  label: string;
  run: () => void;
}

export interface Toast {
  id: number;
  level: ToastLevel;
  text: string;
  /** The goal it is about: the toast offers to open it. */
  goalId?: string | null;
  action?: ToastAction;
  /** Fading out: removed 100ms later. */
  leaving?: boolean;
}

/** One line of the activity log: errors and warnings since Tower started. */
export interface ActivityEntry {
  id: number;
  at: number;
  level: ToastLevel;
  text: string;
  goalId: string | null;
}

export const ACTIVITY_MAX = 200;

export interface Pulse {
  /** When the goal's event stream last moved (ms since the epoch). */
  at: number;
  /** The newest tool call still in flight, if any: the one the run is at work on. */
  tool: { name: string; since: number } | null;
  /** Every call in flight, by its id: an engine may run tools side by side, and one ending leaves the others running
   *  (review 16: a single slot read the run as idle while its command still ran). */
  calls?: Record<string, { name: string; since: number }>;
}

interface State {
  loaded: boolean;
  loadError: string | null;
  env: EnvironmentStatus | null;
  settings: Settings | null;
  projects: ProjectView[];
  goals: Record<string, GoalSummary>;
  inbox: InboxItem[];
  /**
   * Decisions put aside with "remind me later" (`snoozed_until` set), so the
   * inbox can say where a card went. The supervisor's list, sent with every
   * inbox update, so it survives a restart.
   */
  snoozed: InboxItem[];
  /** Assistant text currently streaming, per goal (Watch mode). */
  streams: Record<string, string>;
  /**
   * The engine's pulse per goal: when its event stream last moved (a trace
   * entry or streamed text) and the tool call still in flight, if any. The
   * heartbeat reads this, so a long tool run is "a tool running for 3m",
   * not "silent".
   */
  pulse: Record<string, Pulse>;
  toasts: Toast[];
  activity: ActivityEntry[];
  /** Errors and warnings logged since the activity panel was last opened. */
  unseenActivity: number;
  /**
   * Why the phone page is not being served although it is switched on
   * (Tailscale disconnected, the port taken), in the supervisor's words;
   * null when it is served or off. Read with the settings, so the title bar
   * can say it and Settings can show the way out.
   */
  remoteProblem: string | null;
  /** The OS sandbox in use. */
  sandboxPosture: SandboxPosture | null;
  /** Engine descriptors with trust tiers from backend. */
  engines: EngineDescriptor[];
  /** Pending memory proposals awaiting human ratification. */
  pendingProposals: number;
  /** Enabled scheduled goals & merge queue conflicts for the sidebar rail. */
  activeSchedules: number;
  mergeConflicts: number;
  /** How many times updates were lost and the replica read again: a view then reads again what it follows by itself. */
  lost: number;
  /** Ticks so relative times stay fresh without per-component timers. */
  now: number;
}

const [state, setState] = createStore<State>({
  loaded: false,
  loadError: null,
  env: null,
  settings: null,
  projects: [],
  goals: {},
  inbox: [],
  snoozed: [],
  streams: {},
  pulse: {},
  toasts: [],
  activity: [],
  unseenActivity: 0,
  remoteProblem: null,
  sandboxPosture: null,
  engines: [],
  pendingProposals: 0,
  activeSchedules: 0,
  mergeConflicts: 0,
  lost: 0,
  now: Date.now(),
});

export { state };

type TraceListener = (e: TraceEntry) => void;
const traceListeners = new Map<string, Set<TraceListener>>();

/** Subscribe to live trace entries of one goal. Returns an unsubscribe. */
export function onTrace(goalId: string, fn: TraceListener): () => void {
  let set = traceListeners.get(goalId);
  if (!set) traceListeners.set(goalId, (set = new Set()));
  set.add(fn);
  return () => set!.delete(fn);
}

let toastSeq = 0;
let activitySeq = 0;

/** Errors and warnings are kept (the last 200) so a missed toast is not lost. */
export function logActivity(level: ToastLevel, text: string, goalId: string | null = null) {
  if (level !== "error" && level !== "warning") return;
  setState(
    produce((s) => {
      s.activity.push({ id: ++activitySeq, at: Date.now(), level, text, goalId });
      if (s.activity.length > ACTIVITY_MAX) s.activity.splice(0, s.activity.length - ACTIVITY_MAX);
      s.unseenActivity++;
    }),
  );
}

export function markActivitySeen() {
  setState("unseenActivity", 0);
}

export function clearActivity() {
  setState({ activity: [], unseenActivity: 0 });
}

/**
 * At most two toasts; each leaves with a 100ms fade (human-caused removal).
 * Errors and warnings stay six seconds — a warning about nothing in
 * particular (the phone page could not start) has no page to say it again,
 * only the activity log — the rest four.
 */
export function toast(level: ToastLevel, text: string, opts: { ttl?: number; goalId?: string | null; action?: ToastAction } = {}) {
  const id = ++toastSeq;
  setState("toasts", (t) => [...t.slice(-1), { id, level, text, goalId: opts.goalId, action: opts.action }]);
  logActivity(level, text, opts.goalId ?? null);
  const ttl = opts.ttl ?? (level === "error" || level === "warning" || opts.action ? 6000 : 4200);
  setTimeout(() => dismissToast(id), ttl);
}
export function dismissToast(id: number) {
  setState("toasts", (t) => t.map((x) => (x.id === id ? { ...x, leaving: true } : x)));
  setTimeout(() => setState("toasts", (t) => t.filter((x) => x.id !== id)), 110);
}

/** Runs an action, surfacing failures as an error toast. */
export async function act<T>(fn: () => Promise<T>, success?: string): Promise<T | undefined> {
  try {
    const r = await fn();
    if (success) toast("success", success);
    return r;
  } catch (e) {
    toast("error", errorText(e));
    return undefined;
  }
}

export async function refreshEnvironment() {
  const [env, settings] = await Promise.all([api.environment(), api.settings()]);
  setState({ env, settings });
  // The phone page's problem is part of the environment's truth: read it whenever the settings are, so it is never stale.
  const [remoteProblem, sandboxPosture, engines] = await Promise.all([
    settings.remote_enabled ? api.remoteInfo().then((i) => i?.problem ?? null, () => null) : Promise.resolve(null),
    api.sandboxPosture().catch(() => null),
    api.engines().catch(() => null),
  ]);
  setState({ remoteProblem, sandboxPosture: sandboxPosture ?? null, engines: Array.isArray(engines) ? engines : [] });
}

/** Refreshes lightweight console counters (ratification queue, schedules, merge conflicts) without blocking first paint. */
export async function refreshConsoleMeta() {
  const [proposals, schedules, queue] = await Promise.all([
    api.memoryProposals("pending").catch(() => null),
    api.scheduledGoals().catch(() => null),
    api.mergeQueue(null).catch(() => null),
  ]);
  setState({
    pendingProposals: Array.isArray(proposals) ? proposals.length : 0,
    activeSchedules: Array.isArray(schedules) ? schedules.filter((s) => s.enabled).length : 0,
    mergeConflicts: Array.isArray(queue) ? queue.filter((e) => e.status === "conflict").length : 0,
  });
}

/** Saves a partial change to the settings (quiet hours, muted goals) and reloads them. */
export async function patchSettings(patch: Partial<Settings>): Promise<boolean> {
  const current = state.settings ?? (await api.settings());
  const ok = await act(() => api.saveSettings({ ...current, ...patch }));
  if (ok === undefined) return false;
  await refreshEnvironment();
  return true;
}

const MINUTE = 60_000;
const DAY_MINUTES = 24 * 60;

/** Minutes after local midnight, the unit of `QuietHours`. */
export function minuteOfDay(at: number): number {
  const d = new Date(at);
  return d.getHours() * 60 + d.getMinutes();
}

/** Whether `minute` falls inside the daily window; the same rule as the supervisor's (`QuietHours::contains`): it may cross midnight, and an empty window is never quiet. */
export function inQuietHours(q: QuietHours | null | undefined, minute: number): boolean {
  if (!q || q.start === q.end) return false;
  return q.start < q.end ? minute >= q.start && minute < q.end : minute >= q.start || minute < q.end;
}

/**
 * When the current silence ends (ms since the epoch), or null when nothing
 * is silenced: the later of a "quiet until" and today's quiet hours, so the
 * bell reads one time whichever rule is the reason.
 */
export function quietUntil(now = state.now): number | null {
  const s = state.settings;
  if (!s) return null;
  const until = s.quiet_until && s.quiet_until > now ? s.quiet_until : null;
  let hours: number | null = null;
  if (inQuietHours(s.quiet_hours, minuteOfDay(now))) {
    const minute = minuteOfDay(now);
    const left = (s.quiet_hours!.end - minute + DAY_MINUTES) % DAY_MINUTES || DAY_MINUTES;
    hours = now - (now % MINUTE) + left * MINUTE;
  }
  return until === null ? hours : hours === null ? until : Math.max(until, hours);
}

/** Whether notifications are silenced right now, by "quiet until" or by the daily quiet hours. */
export function quietNow(): boolean {
  return quietUntil() !== null;
}

/** Mutes or unmutes one goal's notifications. */
export async function setGoalMuted(id: string, muted: boolean): Promise<boolean> {
  const list = state.settings?.muted_goals ?? [];
  const next = muted ? [...new Set([...list, id])] : list.filter((g) => g !== id);
  return patchSettings({ muted_goals: next });
}

export async function refreshProjects() {
  setState("projects", reconcile(await api.projects()));
}

/**
 * What you typed in a card and have not sent, by item (`DecisionCard`): it outlives the card (another view) while the app
 * is open, and goes once an answer to the item is sent. An item that leaves takes it along (answered on the phone,
 * withdrawn), unless a new item of its goal, kind and words comes in its place in the same update (D259 replaces one so):
 * that one finds it. Two such items open at once (two dialogs asking the same) each have their own (review 24, record
 * only 4). Put aside, an item is still open, and so is what you typed in it.
 */
export const drafts: Record<string, string> = {};
function carryDrafts(now: InboxItem[]) {
  const was = [...state.inbox, ...state.snoozed];
  const key = (i?: InboxItem) => i && i.goal_id + i.kind + i.subject;
  for (const id in drafts)
    if (!now.some((i) => i.id === id)) {
      const k = key(was.find((i) => i.id === id));
      const heir = now.find((i) => key(i) === k && !was.some((w) => w.id === i.id));
      if (heir) drafts[heir.id] = drafts[id];
      delete drafts[id];
    }
}

/** The numbers of the last update that came and of the last snapshot. Updates come in order; a snapshot may overtake some. */
let last = 0;
let base = 0;
const have = () => Math.max(last, base);
/** A snapshot is in and no other is on its way. Until then updates wait. */
let ready = false;
let waiting: Envelope[] = [];
/** The snapshot could not be read last time: what was lost before that is no longer to be seen from the numbers. */
let failed = false;
/** What a snapshot holds. A toast, a trace entry or text being written is in none: it counts even below the snapshot's number. */
const held = new Set<UiUpdate["type"]>(["goal", "inbox", "projects"]);
const RETRY_MS = 2_000;

/** The one way in for the supervisor's updates. Numbers follow each other: one missing means an update was lost. */
function take(e: Envelope) {
  if (!ready || e.rev > have() + 1) {
    waiting.push(e);
    return void resync();
  }
  accept(e);
}

function accept(e: Envelope) {
  if (e.rev <= last) return;
  last = e.rev;
  if (e.rev > base || !held.has(e.update.type)) apply(e.update);
}

/** Puts a snapshot in, then what waited for it. */
function put(s: Snapshot) {
  const came = waiting;
  waiting = [];
  const lost = failed || s.rev - have() > came.filter((e) => e.rev > have() && e.rev <= s.rev).length;
  failed = false;
  base = s.rev;
  ready = true;
  batch(() => {
    apply({ type: "inbox", items: s.inbox, snoozed: s.snoozed });
    apply({ type: "projects", projects: s.projects });
    setState("goals", reconcile(Object.fromEntries(s.goals.map((g) => [g.id, g]))));
    if (lost) setState({ streams: {}, pulse: {}, lost: state.lost + 1 });
    came.forEach(take);
  });
}

/** Reads the whole replica again. The old picture stays until the new one is there. */
async function resync() {
  if (!ready) return;
  ready = false;
  const s = await api.snapshot().catch(() => null);
  if (s) return put(s);
  // Not this time. What came meanwhile is shown all the same, each a whole object and right by itself.
  failed = ready = true;
  waiting.splice(0).forEach(accept);
  setTimeout(resync, RETRY_MS);
}

function apply(u: UiUpdate) {
  switch (u.type) {
    case "goal":
      setState("goals", u.goal.id, reconcile(u.goal));
      break;
    case "inbox":
      // Before the cards: a new one reads its draft as it is made.
      carryDrafts([...u.items, ...(u.snoozed ?? [])]);
      setState("inbox", reconcile(u.items, { key: "id" }));
      setState("snoozed", reconcile(u.snoozed ?? [], { key: "id" }));
      break;
    case "projects":
      setState("projects", reconcile(u.projects, { key: "id" }));
      break;
    case "stream":
      setState("streams", u.goal_id, u.text);
      beat(u.goal_id, null);
      break;
    case "traces":
      for (const entry of u.entries) {
        traceListeners.get(entry.goal_id)?.forEach((fn) => fn(entry));
        if (entry.event.kind === "assistant_message") setState("streams", entry.goal_id, "");
        beat(entry.goal_id, entry.event);
      }
      break;
    case "toast": {
      // The goal's own page already shows what the toast says: log it, stay quiet.
      const r = route();
      if (u.goal_id && (r.name === "goal" || r.name === "review") && r.id === u.goal_id) {
        logActivity(u.level, u.text, u.goal_id);
        break;
      }
      toast(u.level, u.text, { goalId: u.goal_id });
      break;
    }
  }
}

let subscribed: Promise<unknown> | null = null;
function subscribe() {
  if (subscribed) return subscribed;
  // Out of sight for some minutes, the page is frozen by the system.
  document.addEventListener("visibilitychange", () => document.hidden || void resync());
  onGoalGone((id) => id in state.goals && void resync());
  // Tower brought to the front by a notification: open what it was about.
  void onOpen((r) => openStartupRoute(r));
  setInterval(() => setState("now", Date.now()), 15_000);
  return (subscribed = onUpdate(take));
}

/** Records that a goal's event stream moved; tool starts and ends keep the in-flight tool. */
export function beat(goalId: string, event: TraceEntry["event"] | null, now = Date.now()) {
  setState(
    produce((s) => {
      const p = s.pulse[goalId] ?? { at: 0, tool: null };
      p.at = now;
      const calls = (p.calls ??= {});
      // Work, as the supervisor counts it: not a note (log), the hand-in (submit) or a question to you.
      if (event?.kind === "tool_started" && !/^(log|submit|ask_user)$/.test(event.tool)) calls[event.call_id] = { name: event.tool, since: now };
      else if (event?.kind === "tool_ended") delete calls[event.call_id];
      else if (event?.kind === "run_ended") p.calls = {};
      // At work on the newest call still in flight, as the supervisor's mode and live line say (review 17); of two
      // started in the same millisecond, the later (the calls keep their order: an engine's ids are not numbers).
      const work = Object.values(p.calls).reduce<Pulse["tool"]>((w, c) => (w && w.since > c.since ? w : c), null);
      p.tool = work && { ...work };
      s.pulse[goalId] = p;
    }),
  );
}

/**
 * How alive a running goal's engine is: when it last moved (the newer of
 * its event stream and its summary) and the tool it is inside, if any. The
 * supervisor's live line has the last word on whether a call is in flight:
 * after a reload the desk has seen no call start, and a turn that ends
 * leaves calls whose end never comes (review 18).
 */
export function livenessOf(g: GoalSummary): { at: number; tool: Pulse["tool"] } {
  const p = state.pulse[g.id], l = g.live_line;
  return { at: Math.max(g.updated_at, p?.at ?? 0), tool: l?.running === false ? null : p?.tool ?? (l?.running ? { name: l.action, since: l.at } : null) };
}

/** Loads the replica. Safe to call again after a failure (the Retry button). */
export async function init() {
  // A retry starts from the boot screen, not from a shell with nothing in it (which would read as a first run).
  setState({ loadError: null, loaded: false });
  ready = false;
  try {
    // The stream before the snapshot: what changes between the two waits, and nothing falls through.
    await subscribe();
    const [snapshot, startup] = await Promise.all([api.snapshot(), api.startupRoute().catch(() => null)]);
    await refreshEnvironment();
    // The setting's language may not be the system's: its words come before the replica is shown, so no frame reads in the wrong one.
    await ensureLocale(localeOf(state.settings?.language));
    // Opened by a notification: the first frame is the view it was about, not the board crossfading into it.
    openStartupRoute(startup, false);
    batch(() => {
      put(snapshot);
      setState("loaded", true);
    });
    void refreshConsoleMeta();
  } catch (e) {
    // The data directory is still worth knowing when the rest failed.
    void api.environment().then((env) => setState({ env })).catch(() => {});
    setState({ loadError: errorText(e), loaded: true });
  }
}

/**
 * `goal/G-0001`, `review/G-0001`, `inbox`, `settings`, `new`. A trailing
 * `?theme=light|dark|system` (used by the screenshot tooling) sets the theme.
 */
function openStartupRoute(route: string | null, animate = true) {
  if (!route) return;
  const [path, query] = route.split("?");
  const theme = new URLSearchParams(query ?? "").get("theme");
  if (theme === "light" || theme === "dark" || theme === "system") setThemeChoice(theme);
  const [name, id] = path.split("/");
  if ((name === "goal" || name === "review") && id) go({ name, id }, { animate });
  else if (name === "inbox" || name === "learning" || name === "operations" || name === "settings" || name === "overview")
    go({ name }, { animate });
  else if (name === "new") go({ name: "new" }, { animate });
}

export function goalList(): GoalSummary[] {
  return Object.values(state.goals).sort((a, b) => b.created_at - a.created_at);
}
