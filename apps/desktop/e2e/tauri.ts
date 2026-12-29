/**
 * A stand-in for Tauri's IPC: the interface's `invoke` calls are answered
 * from JSON views dumped by a real supervisor (`cargo run -p
 * tower-supervisor --example dump_views -- <dir>`; E2E_FIXTURES points at
 * the directory). Commands that would change state are recorded instead.
 * One it does not know is refused and fails the test, even when the interface swallows the refusal.
 */
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { type Locator, type Page, expect } from "@playwright/test";

/**
 * A goal page's (or readout's) criterion block by its id, matched on the id cell exactly. A bare `hasText: "C2"` is a
 * case-insensitive substring: it also finds a row whose commit hash, command or title happens to contain "c2".
 */
/** Opens every verified criterion's readings on the goal page: folded, a criterion shows its verdict and one line of
 *  what qualifies it; the baseline, canary and held-out lines are in its open readings. */
export async function openReadings(page: Page): Promise<void> {
  await page.locator(".goal-page .criterion").first().waitFor();
  const closed = page.locator('.goal-page .criterion .col-result[aria-expanded="false"]');
  for (let n = await closed.count(); n > 0; n--) await closed.first().click();
}

/**
 * The review opens on the riskiest unit, as the supervisor orders them. The hunk-loop tests read the source unit
 * (`enrichReview`'s second, `src/`, two files and two hunks): open it the way a reader would, by its row.
 */
export async function openSourceUnit(page: Page): Promise<void> {
  await page.locator(".review-units .unit").filter({ hasText: "src/" }).click();
  await page.locator('.hunk-head[data-hunk-path="src/cart/money.js"]').waitFor();
}

export function criterion(scope: Page | Locator, id: string, within = ".goal-page .criterion"): Locator {
  const page = "page" in scope ? scope.page() : scope;
  return scope.locator(within).filter({ has: page.locator(".criterion-row > .num", { hasText: new RegExp(`^${id}$`) }) });
}

/** What each route draws once its own content is on the page (not only the shell's <main>, which never leaves). */
const LANDMARK: Array<[RegExp, string]> = [
  [/^overview/, ".view .overview"],
  [/^inbox/, ".view .inbox"],
  [/^learning/, ".view .learning-page"],
  [/^operations/, ".view .ops-page"],
  [/^goal\//, ".goal-page .criterion"],
  [/^review\//, ".view table"],
  [/^settings/, ".view .settings"],
  [/^new/, ".view .editor:not(.contract-skeleton) .clause-head"],
];

/** The page's requests still in flight (code loaded on demand, pictures), counted from `openTower` on. */
const inflight = new WeakMap<Page, Set<Request>>();

/**
 * Waits until `route`'s own content is drawn, the fonts are in and every finite animation has run out — instead of a
 * fixed sleep, which is too short on a busy machine and wasted on an idle one. Infinite animations (a live pulse) are
 * left running. Use it before reading layout, running axe, or pressing a view's keys.
 *
 * Drawn means no code still loading on demand (the steer box's chunk), no colours still due from the highlighting
 * worker and every picture in and decoded: twice over, two frames apart, as one load can start the next (review 18,
 * record only: a shot caught the goal page without its steer box, a look's pictures not yet in, a diff untinted). A
 * request a test holds back is waited on for `cap` (5 s) at most, and a picture still loading is not decoded.
 *
 * Returns null once the page was quiet; at the cap, what was still pending, also written to the test's output (review
 * 19, record only: the cap was silent, and 3 of 36 probes returned with five answers still owed). A shot fails on it.
 */
export async function settled(page: Page, route?: string, cap = 5_000): Promise<string | null> {
  const landmark = route && LANDMARK.find(([re]) => re.test(route))?.[1];
  if (landmark) await page.locator(landmark).first().waitFor();
  const frames = () => page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  let quiet = 0;
  for (const end = Date.now() + cap; quiet < 2 && Date.now() < end; ) {
    const idle = !inflight.get(page)?.size && (await page.evaluate(() => !(window as any).__towerBusy?.() && [...document.images].every((i) => i.complete)));
    quiet = idle ? quiet + 1 : 0;
    await frames();
  }
  let pending: string | null = null;
  if (quiet < 2) {
    const open = [...(inflight.get(page) ?? [])].map((r) => r.url());
    const [owed, pictures] = await page.evaluate(() => [(window as any).__towerBusy?.() ?? 0, [...document.images].filter((i) => !i.complete).length]);
    const what = [open.length && `${open.length} request(s): ${open.join(", ")}`, owed && `${owed} worker answer(s)`, pictures && `${pictures} picture(s) loading`];
    pending = what.filter(Boolean).join("; ") || null;
    if (pending) console.warn(`settled: still drawing after ${cap} ms on ${route ?? page.url()}: ${pending}`);
  }
  await page.evaluate(async () => {
    await Promise.all([...document.images].filter((i) => i.complete).map((i) => i.decode().catch(() => undefined)));
    await document.fonts.ready;
    const finite = document.getAnimations().filter((a) => a.effect?.getComputedTiming().iterations !== Infinity);
    await Promise.all(finite.map((a) => a.finished.catch(() => undefined)));
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  });
  return pending;
}

const FIXTURES = process.env.E2E_FIXTURES ?? "/tmp/e2e-fixtures";
/** The same demo seeded by a supervisor running in Chinese (tools/e2e.sh dumps both), for the Chinese interface. */
export const FIXTURES_ZH = process.env.E2E_FIXTURES_ZH;

/** The dumped views; in Chinese, the Chinese supervisor's when they were dumped, so its own words are Chinese too. */
export function fixtures(lang?: "en" | "zh-CN"): Record<string, unknown> {
  const dir = lang === "zh-CN" && FIXTURES_ZH ? FIXTURES_ZH : FIXTURES;
  const out: Record<string, unknown> = {};
  for (const f of readdirSync(dir).filter((n) => n.endsWith(".json"))) {
    out[f.replace(/\.json$/, "")] = JSON.parse(readFileSync(join(dir, f), "utf8"));
  }
  // The parts of the start-up's snapshot by their own names, for the enrichments to edit; `openTower` puts them together.
  Object.assign(out, out.snapshot);
  // The demo's G-0002 is still at work while its views are dumped, so a dump may or may not catch one of its calls in
  // flight, in the list, in the goal's own view, in one language and not the other (review 25). A call in flight is
  // busy, never silent (D151), so what a test or a screenshot shows would follow the dump's timing. Every test opens on
  // the run at rest; one about a call in flight says so in its own enrichment.
  const F = out as Record<string, any>;
  for (const g of [F.goals?.find((x: any) => x.id === "G-0002"), F["goal-G-0002"]?.summary]) if (g?.live_line) g.live_line.running = false;
  // The demo's scripted engine gives no version, so the supervisor calls it too old. The tests open on a Pi that can run.
  pi(F).health = "ok";
  return out;
}

/** What the supervisor found of the user's Pi. */
export const pi = (F: Record<string, any>) => F.desk.engines.find((e: { id: string }) => e.id === "pi");

/**
 * The goal's details may read differently, said as the supervisor says it: the goal again, with another number. What
 * they read as by then a test puts in the fixtures; `pin` puts its changes on a new snapshot.
 */
export const detailMoved = (page: Page, id: string, pin?: string) =>
  page.evaluate(
    ([id, pin]) => {
      const w = window as any;
      const goal = w.__towerFixtures.goals.find((g: { id: string }) => g.id === id);
      goal.detail_rev += "+";
      if (pin) for (const it of [w.__towerFixtures[`goal-${id}`], w.__towerFixtures[`review-${id}`]]) it.pin = pin;
      w.__towerEmit("tower://update", { type: "goal", goal: { ...goal } });
    },
    [id, pin] as const,
  );

/**
 * A demo goal's title as the views of that language dump it: the Chinese seed titles its goals in Chinese, so a test
 * that runs in both languages names a goal through this. Given the English title or its start; any other title (one an
 * enrichment adds) is returned as given.
 */
export function titleIn(lang: "en" | "zh-CN" | undefined, title: string): string {
  if (lang !== "zh-CN" || !FIXTURES_ZH) return title;
  const id = (fixtures().goals as Array<{ id: string; title: string }>).find((g) => g.title.startsWith(title))?.id;
  return (fixtures("zh-CN").goals as Array<{ id: string; title: string }>).find((g) => g.id === id)?.title ?? title;
}

/** What the supervisor was sent with `command`, one entry a call. */
export const calls = (page: Page, command: string): Promise<any[]> =>
  page.evaluate((command) => (window as any).__towerCalls.filter(([c]: [string]) => c === command).map(([, a]: [string, unknown]) => a), command);

/** An event from the app's Rust side: an update (`tower://update`), a menu item, a notification that was opened. */
export const emit = (page: Page, event: string, payload: unknown) =>
  page.evaluate(([event, payload]) => (window as any).__towerEmit(event, payload), [event, payload] as const);

/** Answers yes to every question the interface asks from now on. */
export const sayYes = (page: Page) => page.evaluate(() => void ((window as any).__towerAsk = true));

/** Picks `item` in a "…" menu, a native one: the goal's, unless `menu` names another. */
export async function pickAction(page: Page, item: string, menu = "More actions") {
  await page.getByRole("button", { name: menu }).first().click();
  await expect.poll(() => page.evaluate((item) => !!(window as any).__towerMenu?.[item], item)).toBe(true);
  await page.evaluate((item) => (window as any).__towerMenu[item].onmessage("click"), item);
}

/** What a page left behind was still loading, for itself or for its worker: nobody is there to need it. */
const LEFT_BEHIND = /Importing a module script failed|^Cannot load .+ due to access control checks/;
/** What each page reported so far: a page opened twice is watched once. */
const watched = new WeakMap<Page, string[]>();

/** From now on an error the page throws, or a warning or error in its console, fails the running test on the spot. */
export function failOnProblems(page: Page, expected = LEFT_BEHIND): string[] {
  const errors: string[] = [];
  const problem = (what: string) => {
    if (LEFT_BEHIND.test(what) || expected.test(what)) return;
    errors.push(what);
    expect.soft(what, "the page reports a problem").toBe("");
  };
  page.on("pageerror", (e) => problem(String(e)));
  page.on("console", (m) => ["warning", "error"].includes(m.type()) && problem(`${m.text()} (${m.location().url})`));
  return errors;
}

export async function openTower(
  page: Page,
  route: string,
  opts: {
    lang?: "en" | "zh-CN";
    /** Edits the dumped views before they are served, for states the demo does not reach (a second ready goal, a look criterion…). */
    enrich?: (F: Record<string, any>) => void;
    theme?: "light" | "dark";
    /** A problem the test brings about itself; any other fails it. */
    expected?: RegExp;
  } = {},
) {
  const F = fixtures(opts.lang) as Record<string, any>;
  if (opts.lang) F.settings = { ...F.settings, language: opts.lang };
  opts.enrich?.(F);
  // The lists an enrichment adds are counted as the supervisor counts them.
  const count = (list: Array<{ status: string }> | undefined, status: string) => (list ?? []).filter((x) => x.status === status).length;
  F.counts = { ...F.counts, proposals: count(F.memoryProposals, "pending"), conflicts: count(F.mergeQueue, "conflict") };
  if (opts.theme) route = `${route}?theme=${opts.theme}`;
  await page.addInitScript(
    ([F, route]) => {
      let seq = 0;
      const calls: Array<[string, unknown]> = [];
      (window as any).__towerCalls = calls;
      (window as any).__towerFixtures = F;
      // Delivers an event to everyone listening for it, as Tauri does: a handler is a registered callback id. An update
      // goes in its numbered envelope, as the supervisor sends it; `__towerLose` is one that never arrived.
      const listeners = new Map<number, { event: string; handler: number }>();
      (window as any).__towerEmit = (event: string, sent: unknown) => {
        const payload = event === "tower://update" ? { rev: ++F.rev, update: sent } : sent;
        for (const [id, l] of [...listeners]) if (l.event === event) (window as any)[`_${l.handler}`]?.({ event, id, payload: structuredClone(payload) });
      };
      (window as any).__towerLose = () => void F.rev++;
      (window as any).__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
        transformCallback(cb: unknown) {
          const id = ++seq;
          (window as any)[`_${id}`] = cb;
          return id;
        },
        unregisterCallback(id: number) {
          delete (window as any)[`_${id}`];
        },
        convertFileSrc: (p: string) => p,
        // Over real IPC both ways are copies: neither side can change what the other holds.
        async invoke(cmd: string, args: any = {}) {
          // A native menu's handlers are channels, called on this side: they stay themselves.
          const sent = cmd.startsWith("plugin:menu|") ? args : JSON.parse(JSON.stringify(args));
          calls.push([cmd, sent]);
          try {
            return structuredClone(await answer(cmd, sent));
          } finally {
            if (/scheduled_goal(_now)?$|_proposal$|(enqueue|reorder|remove_from|reverify)_merge/.test(cmd)) send({ type: "counts", counts: (F.counts = { ...F.counts, rev: F.counts.rev + 1 }) });
          }
        },
      };
      // What is stored or found goes out as an update too, after the command's own answer, as with the supervisor.
      const send = (update: unknown) => setTimeout(() => (window as any).__towerEmit("tower://update", update));
      const keep = (settings: unknown) => {
        F.settings = settings;
        (window as any).__towerEmit("tower://update", { type: "settings", settings });
        return [F.rev, settings];
      };
      const sendDesk = (change: object) => send({ type: "desk", desk: Object.assign(F.desk, change) });
      async function answer(cmd: string, a: any): Promise<unknown> {
        switch (cmd) {
          case "startup_route":
            return route;
          case "environment":
            sendDesk({});
            return F.desk.env;
          case "save_settings":
            return keep({ ...a.settings, remote_token: F.settings.remote_token });
          case "snapshot":
            return Object.fromEntries(Object.keys(F.snapshot).map((part) => [part, F[part]]));
          case "goal":
            if (F.goalError) throw F.goalError;
            // As the store answers for an id it has no row for.
            if (!F[`goal-${a.id}`]) throw `goal ${a.id} not found`;
            return F[`goal-${a.id}`];
          // Newest first, a page at a time. An earlier page takes a few frames, as over real IPC.
          case "trace":
            if (a.before !== null) await new Promise((r) => setTimeout(r, 100));
            return (F[`trace-${a.id}`] ?? []).filter((e: { seq: number }) => a.before === null || e.seq < a.before).slice(0, a.limit);
          case "review":
            if (!F[`review-${a.id}`]) throw "no review";
            return F[`review-${a.id}`];
          case "file_text": {
            const text = F.files[`${a.id}:${a.path}:${a.old ? "old" : "new"}`] ?? null;
            // A test can hold reads (`__towerHold`) to see what lands after the snapshot moved on meanwhile.
            await (window as any).__towerHold;
            return text;
          }
          case "ui_state":
            return {};
          case "accept":
            return `tower/${a.id}`;
          case "look_image":
            return F.lookImages?.[a.file] ?? null;
          case "remote_info":
            return F.remoteInfo ?? null;
          case "reset_remote_token":
            // A new pairing token: the old one stops working, as with the supervisor.
            return keep({ ...F.settings, remote_token: `fresh-${Date.now()}` });
          case "test_push":
            if (F.testPushError) throw F.testPushError;
            sendDesk({ push: { at: Date.now(), error: null } });
            return null;
          case "models":
            return F.models ?? [];
          case "validate_contract":
            return [];
          case "memory_proposals":
            return (F.memoryProposals ?? []).filter((p: any) => !a.status || p.status === a.status);
          case "calibration_rows":
            return F.calibrationRows ?? [];
          case "scheduled_goals":
            return F.scheduledGoals ?? [];
          case "run_scheduled_goal_now":
            if (F.runNowError) throw F.runNowError;
            return null;
          case "merge_queue":
            if (F.mergeQueueError) throw F.mergeQueueError;
            return F.mergeQueue ?? [];
          // Work in no branch is refused, with the supervisor's words, until the call says you were told.
          case "archive":
          case "remove_workspace":
            if (F.onlyCopy && !a.unaccepted) throw { unaccepted: F.onlyCopy };
            return null;
          case "storage_inventory":
            return F.storageInventory ?? { total_bytes: 0, reclaimable_bytes: 0, goals: [] };
          case "list_snapshots":
            return F[`snapshots-${a.id}`] ?? [];
          case "compare_snapshots":
            if (F.compareError) throw F.compareError;
            return F[`review-${a.id}`] ?? null;
          case "workspace_files":
            return F[`workspaceFiles-${a.id}`] ?? [];
          case "generate_holdout_drafts":
            return F.holdoutDrafts ?? [];
          case "ratify_holdout_draft":
            return a.filename ?? "holdout/boundary.test.js";
          case "check_for_updates":
            return F.updateCheck ?? { configured: false, available: false, current_version: "0.1.0", latest_version: null, notes: null, error: null };
          case "plugin:event|listen":
            // Kept so a test can push a live update the way the supervisor does (`__towerEmit`).
            listeners.set(++seq, a);
            return seq;
          // Told, not asked: what comes of it a test puts in the fixtures or pushes.
          case "abandon":
          case "amend_contract":
          case "answer":
          case "answer_assumption":
          case "check_integration":
          case "check_merge_queue":
          case "check_project":
          case "create_goal":
          case "create_scheduled_goal":
          case "enqueue_merge":
          case "human_check":
          case "install_update":
          case "mark_viewed":
          case "open_file":
          case "open_pi_login":
          case "open_workspace":
          case "pause":
          case "push":
          case "quick_goal":
          case "ratify":
          case "reclaim_storage":
          case "reject_proposal":
          case "remove_from_merge_queue":
          case "remove_project":
          case "reorder_merge_queue":
          case "request_changes":
          case "resume":
          case "retry_verify":
          case "reverify_merge_queue_entry":
          case "revert_hunk":
          case "rollback":
          case "set_git_identity":
          case "set_project_loopback":
          case "set_ui_state":
          case "snooze":
          case "start_demo":
          case "steer":
          case "toggle_scheduled_goal":
          case "undo_rollback":
          case "update_draft":
          case "update_project":
          case "write_file":
          case "plugin:event|unlisten":
          case "plugin:opener|open_path":
          case "plugin:opener|open_url":
            return null;
          case "add_project":
            return F.projects[0];
          case "plugin:dialog|open":
            return F.pickedFolder ?? null;
          case "plugin:dialog|ask":
            return true;
          case "plugin:dialog|message":
            // `ask` and `confirm` come here: unanswered (no) unless a test says yes (`__towerAsk = true`).
            return (window as any).__towerAsk ? (a.buttons?.OkCancelCustom?.[0] ?? "Yes") : null;
          default:
            if (cmd.startsWith("plugin:menu|")) {
              // Kept by label so a test can pick a native menu item (`__towerMenu["Edit this file"].onmessage()`).
              if (cmd === "plugin:menu|new" && a.options?.text) ((window as any).__towerMenu ??= {})[a.options.text] = a.handler;
              return [1, "m"];
            }
            // Reported apart from the refusal, which the interface may well turn into a passing toast.
            console.error(`the fake backend does not know the command ${cmd}`);
            throw `unknown command ${cmd}`;
        }
      }
      (window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_: string, id: number) => listeners.delete(id) };
      // The highlighting worker answers each request once: `settled` waits until every request has its answer. A worker
      // that failed to load or broke answers nothing more: what it owed is let go.
      // Each `openTower` adds this script again, so a page opened twice wraps the wrapper: each wrap keeps its own count.
      const Native = window.Worker;
      let busy = 0;
      const owed = new WeakMap<Worker, number>();
      (window as any).__towerBusy = () => busy;
      window.Worker = class extends Native {
        constructor(url: string | URL, opts?: WorkerOptions) {
          super(url, opts);
          owed.set(this, 0);
          this.addEventListener("message", () => {
            const n = owed.get(this)!;
            if (n > 0) (owed.set(this, n - 1), busy--);
          });
          this.addEventListener("error", () => void ((busy -= owed.get(this)!), owed.set(this, 0)));
        }
        postMessage(message: unknown, transfer?: any) {
          owed.set(this, owed.get(this)! + 1);
          busy++;
          super.postMessage(message, transfer);
        }
      };
    },
    [F, route] as const,
  );
  if (!inflight.has(page)) {
    const open = new Set<object>();
    page.on("request", (r) => void open.add(r));
    page.on("requestfinished", (r) => void open.delete(r));
    page.on("requestfailed", (r) => void open.delete(r));
    inflight.set(page, open);
  }
  const errors = watched.get(page) ?? failOnProblems(page, opts.expected);
  watched.set(page, errors);
  await page.goto("/");
  return { errors, fixtures: F };
}
