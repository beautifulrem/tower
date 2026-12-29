/**
 * Overview board (docs/04 §4.4). Two kinds of thing, in one column:
 *
 *   1. The decision queue — every item that blocks a run, as one line on
 *      the board's grid; the selected one opens into its card in place
 *      (1–9 on it, text with ⌘↩, Esc folds it back). Needs you keeps
 *      every card open; here the board is what fits on the first screen.
 *   2. Everything else as 36px instrument rows, grouped as scale marks:
 *      running, verifying and ready to accept, ready, paused, done.
 *
 * j/k walk one list through both; ↩ opens; r reviews. The same page reads
 * at 0 goals (one statement and a way to start), at 1 and at 12.
 */
import { For, Show, Suspense, createComputed, createEffect, createMemo, createSignal, lazy, on, onCleanup, onMount } from "solid-js";

import { DecisionCard, DecisionLine, pressOption } from "../components/DecisionCard";
import { DemoButton } from "../components/Demo";
import { GoalRow } from "../components/GoalRow";
import { BaseTestsNotice } from "../components/TestCheck";
import { Button, Empty, Kbd, Loading, Select, trapTab } from "../components/ui";
import type { GoalSummary } from "../gen/GoalSummary";
import type { InboxItem } from "../gen/InboxItem";
import { api } from "../data/api";
import { type Box, play, snapshot } from "../lib/flip";
import { ime, useKeys } from "../lib/keys";
import { clock } from "../lib/format";
import { t, withLater } from "../lib/i18n";
import { type Group, groupLabel, groupOf, isBlocking, modeLabel, pauseLabel, statusWord } from "../lib/labels";
import { linger } from "../lib/linger";
import { spaceMs } from "../lib/motion";
import { usePeekKeys } from "../lib/peekKeys";
import { go, lastGoal } from "../lib/nav";
import { act, goalList, state } from "../data/store";

// The first-run screen and Space quick-peek drawer load only on demand, keeping start-up JS lean.
const loadShell = () => import("./Learning");
const Welcome = lazy(withLater(() => loadShell().then((m) => ({ default: m.Welcome }))));
const PeekDrawer = lazy(withLater(() => loadShell().then((m) => ({ default: m.PeekDrawer }))));

// Claim focus immediately. Tab must not select a different row before the drawer's first import finishes.
function OpeningPeek(props: { goalId: string; onClose: () => void; onTab: () => void }) {
  usePeekKeys(props);
  let pending!: HTMLElement;
  onMount(() => pending.focus({ preventScroll: true }));
  return (
    <div class="peek-backdrop instant" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <aside class="peek-drawer" role="dialog" aria-modal="true" aria-label={t("peek.scope")} tabindex="-1" ref={pending} onKeyDown={trapTab(() => pending)}>
        <div class="peek-head">
          <div class="peek-head-top">
            <Loading />
            <span class="grow" />
            <Button size="s" onFocus={props.onTab} onClick={props.onClose}>{t("common.close")}</Button>
          </div>
        </div>
      </aside>
    </div>
  );
}

const ORDER: Group[] = ["running", "verifying", "review", "ready", "paused", "done"];
const FILTER_KEY = "tower.overviewProject";
const ALL = "__all__";

type Item = { kind: "decision"; id: string; item: InboxItem } | { kind: "goal"; id: string; goal: GoalSummary };

export function Overview() {
  const [selected, setSelected] = createSignal<string | null>(null);
  // Which decision is open as its card. Selecting a line (j/k, Tab) only moves the highlight, so the board never jumps
  // under the keys; Enter or a click opens the card where its line was.
  const [opened, setOpened] = createSignal<string | null>(null);
  const [peeking, setPeeking] = createSignal<string | null>(null);
  const [project, setProject] = createSignal(localStorage.getItem(FILTER_KEY) ?? ALL);
  // Named: written in the property, Solid makes a memo of the condition on each read, also from an event handler.
  const quickProject = () => (project() === ALL ? undefined : project());
  const pickProject = (id: string) => {
    setProject(id);
    localStorage.setItem(FILTER_KEY, id);
  };
  const projectOk = (projectId: string) => project() === ALL || project() === projectId || !state.projects.some((p) => p.id === project());

  const decisions = createMemo(() => state.inbox.filter((i) => isBlocking(i) && projectOk(state.goals[i.goal_id]?.project_id ?? "")));
  // An answered card folds away over 160ms instead of vanishing on the next update.
  const shownDecisions = linger(decisions, (i) => i.id);
  const decided = createMemo(() => new Set(decisions().map((d) => d.goal_id)));
  const live = createMemo(() =>
    goalList().filter((g) => g.state !== "archived" && g.state !== "abandoned" && projectOk(g.project_id) && !decided().has(g.id)),
  );
  const groups = createMemo(() => {
    const by = new Map<Group, GoalSummary[]>();
    // Goals with a decision card are in the queue above, so no row lands in "needs you".
    for (const g of live()) {
      const k = groupOf(g, decided());
      if (k === "needs_you") continue;
      by.set(k, [...(by.get(k) ?? []), g]);
    }
    return ORDER.filter((k) => by.has(k)).map((k) => ({ key: k, goals: by.get(k)! }));
  });
  // The groups are rendered by key: a regroup builds new group objects, and rendering those would rebuild every row,
  // dropping the focus of the row you are on whenever any goal changes group.
  const groupKeys = createMemo(() => groups().map((g) => g.key));
  const goalsIn = (k: Group) => groups().find((g) => g.key === k)?.goals ?? [];
  const flat = createMemo<Item[]>(() => [
    ...decisions().map<Item>((item) => ({ kind: "decision", id: item.id, item })),
    ...groups().flatMap((g) => g.goals.map<Item>((goal) => ({ kind: "goal", id: goal.id, goal }))),
  ]);
  const current = () => flat().find((i) => i.id === selected()) ?? null;
  // A decision opens into its card where its line was, and takes the keyboard with it: the line's own button is gone.
  const focusCard = (id: string) => document.querySelector<HTMLElement>(`[data-decision="${id}"] .decision`)?.focus({ preventScroll: true });
  const openDecision = (id: string) => {
    setSelected(id);
    setOpened(id);
    focusCard(id);
  };
  // Esc folds the open card back into its line and leaves the keyboard on that line.
  let folding = false;
  const closeDecision = () => {
    const id = opened();
    setOpened(null);
    folding = true;
    document.querySelector<HTMLElement>(`[data-decision="${id}"] .g-title`)?.focus({ preventScroll: true });
    folding = false;
  };

  // A row that changes group slides to its new line (220ms) rather than reappearing there: the rows'
  // places are read in the pure phase, before the DOM changes, and the move is played after it.
  let board!: HTMLDivElement;
  let placesBefore = new Map<string, Box>();
  createComputed(on(groups, () => board && (placesBefore = snapshot(board, "goal")), { defer: true }));
  createEffect(on(groups, () => board && play(board, "goal", placesBefore, spaceMs(), "cubic-bezier(0.23, 1, 0.32, 1)"), { defer: true }));

  const move = (d: number) => {
    const list = flat();
    if (!list.length) return;
    const i = list.findIndex((x) => x.id === selected());
    const next = list[Math.max(0, Math.min(list.length - 1, i < 0 ? 0 : i + d))];
    setSelected(next.id);
    if (opened() && opened() !== next.id) setOpened(null);
    const el = document.querySelector<HTMLElement>(next.kind === "goal" ? `[data-goal="${next.id}"] .g-title` : `[data-decision="${next.id}"] .g-title`);
    el?.focus({ preventScroll: true });
    el?.scrollIntoView({ block: "nearest" });
  };
  // A line reached with Tab is selected like one reached with j/k, and stays a line.
  const onQueueFocus = (e: FocusEvent) => {
    const slot = (e.target as HTMLElement).closest<HTMLElement>("[data-decision]");
    const id = slot?.dataset.decision;
    if (id && !folding && (e.target as HTMLElement).matches(".decision-line .g-title")) setSelected(id);
  };
  const goalOf = (c: Item) => (c.kind === "goal" ? c.id : c.item.goal_id);
  // Back from a goal's page or review, its first line on the board is the one selected: j/k go on from where you were.
  setSelected(flat().find((c) => goalOf(c) === lastGoal)?.id ?? null);
  const openCurrent = () => {
    const c = current();
    if (!c) return;
    if (c.kind === "decision" && opened() !== c.id) return openDecision(c.id);
    go({ name: "goal", id: goalOf(c) });
  };
  // R reviews what changed; a goal with nothing changed yet has nothing to review, so R takes you to its page instead.
  const reviewCurrent = () => {
    const c = current();
    if (c) go({ name: state.goals[goalOf(c)]?.diffstat?.files ? "review" : "goal", id: goalOf(c) });
  };
  const peekGoal = (id: string) => {
    setSelected(id);
    setPeeking((cur) => (cur === id ? null : id));
  };
  const peekCurrent = () => {
    const c = current();
    if (c) setPeeking((cur) => (cur === goalOf(c) ? null : goalOf(c)));
  };
  const closePeek = () => {
    const id = peeking();
    setPeeking(null);
    if (id) document.querySelector<HTMLElement>(`[data-goal="${id}"] .g-title, [data-decision="${selected()}"] .g-title`)?.focus({ preventScroll: true });
  };
  // Numbers choose on an open card only: a folded line does not show the options they would pick.
  const pick = (n: number) => {
    const c = current();
    if (c?.kind === "decision" && opened() === c.id) pressOption(c.item, n);
  };

  useKeys(
    [
      { key: "j", run: () => move(1), desc: () => t("keys.move"), hint: "j k" },
      { key: "k", run: () => move(-1) },
      { key: "arrowdown", run: () => move(1) },
      { key: "arrowup", run: () => move(-1) },
      { key: "space", run: peekCurrent, desc: () => t("keys.peekSelected") },
      { key: "enter", run: openCurrent, desc: () => t("keys.open") },
      { key: "r", run: reviewCurrent, desc: () => t("keys.reviewSelected") },
      { key: "/", run: () => document.querySelector<HTMLInputElement>(".quick-input")?.focus(), desc: () => t("keys.quick") },
      { key: "escape", run: closeDecision, desc: () => t("keys.foldCard"), when: () => !!opened() },
      ...Array.from({ length: 9 }, (_, i) => ({ key: String(i + 1), run: () => pick(i), desc: i === 0 ? () => t("keys.choose") : undefined, hint: i === 0 ? "1–9" : undefined })),
    ],
    () => t("app.overview"),
  );

  const total = () => decisions().length + live().length;
  const ended = () => goalList().filter((g) => g.state === "archived" || g.state === "abandoned").length;

  return (
    <Show when={state.projects.length > 0} fallback={<Welcome />}>
      <div class="overview" ref={board}>
        <Briefing />
        <div class="overview-top">
          <QuickPath project={quickProject()} />
          <Show when={state.projects.length > 1}>
            <Select
              class="overview-filter"
              label={t("overview.filterLabel")}
              value={project()}
              options={[{ value: ALL, label: t("overview.allProjects") }, ...state.projects.map((p) => ({ value: p.id, label: p.name }))]}
              onChange={pickProject}
            />
          </Show>
        </div>
        <Show
          when={total() > 0}
          fallback={
            <>
              <Empty
                title={project() === ALL ? t("overview.emptyTitle") : t("overview.emptyProject", { project: state.projects.find((p) => p.id === project())?.name ?? "" })}
                poster
                action={
                  <span class="row">
                    <DemoButton size="s" />
                    <Button size="s" variant="ghost" kbd="mod+n" onClick={() => go({ name: "new", projectId: project() === ALL ? undefined : project() })}>
                      {t("overview.writeContract")}
                    </Button>
                    <Show when={ended() > 0}>
                      <span class="meta t3">{t("overview.endedCount", { n: ended() })}</span>
                    </Show>
                  </span>
                }
              >
                {t("overview.emptyBody")}
              </Empty>
            </>
          }
        >
          <Show when={shownDecisions.list().length > 0}>
            <section class="board-group">
              <h2 class="scale-title">
                {t("group.needs_you")}
                <span class="num">{decisions().length}</span>
              </h2>
              <div class="board-rows board-queue" role="list" onFocusIn={onQueueFocus}>
                <For each={shownDecisions.list()}>
                  {(it) => (
                    <div role="listitem" class="decision-slot" classList={{ leaving: shownDecisions.leaving(it.id), open: opened() === it.id, selected: selected() === it.id }} data-decision={it.id}>
                      <Show when={opened() === it.id} fallback={<DecisionLine item={it} onOpen={() => openDecision(it.id)} onPeek={() => (setSelected(it.id), peekCurrent())} />}>
                        <DecisionCard item={it} focused />
                      </Show>
                    </div>
                  )}
                </For>
              </div>
            </section>
          </Show>
          <For each={groupKeys()}>
            {(key, i) => (
              <section class="board-group">
                <h2 class="scale-title">
                  {groupLabel(key)}
                  <span class="num">{goalsIn(key).length}</span>
                </h2>
                <Show when={i() === 0}>
                  <BoardCols class="flight-strip-head" />
                </Show>
                <div class="board-rows" role="list">
                  <For each={goalsIn(key)}>
                    {(g) => (
                      <div role="listitem">
                        <GoalRow goal={g} selected={selected() === g.id} onSelect={() => setSelected(g.id)} onPeek={() => peekGoal(g.id)} />
                      </div>
                    )}
                  </For>
                </div>
              </section>
            )}
          </For>
          <p class="key-hints board-keys" aria-hidden="true">
            <span>
              <Kbd k="j k" /> {t("inbox.keyMove")}
            </span>
            <span>
              <Kbd k="space" /> {t("overview.keyPeek")}
            </span>
            <span>
              <Kbd k="enter" /> {t("common.open").toLowerCase()}
            </span>
            <span>
              <Kbd k="r" /> {t("goal.review").toLowerCase()}
            </span>
          </p>
        </Show>
        <Show when={peeking()}>
          {(id) => {
            // Preserve the first Tab even if the drawer loads between Tab and Enter.
            let tabbed = false;
            return (
              <Suspense fallback={<OpeningPeek goalId={id()} onClose={closePeek} onTab={() => (tabbed = true)} />}>
                <PeekDrawer goalId={id()} onClose={closePeek} focusClose={() => tabbed} />
              </Suspense>
            );
          }}
        </Show>
      </div>
    </Show>
  );
}


/**
 * The board before anything stands on it: its column heads and three empty
 * lines in the real row grid, every hairline where a goal's will be. The
 * emptiest screen already says what this place is for — a departures board
 * with no departures yet — and the rows are hollow (the "not yet" segment,
 * the draft ring), never pretend data.
 */
function BoardCols(props: { class: string }) {
  return (
    <div class={`g-row ${props.class}`} aria-hidden="true">
      <span />
      <span>{t("overview.colGoal")}</span>
      <span>{t("overview.colLive")}</span>
      <span>{t("live.criteria")}</span>
      <span class="g-diff">{t("overview.colChange")}</span>
      <span class="g-spend">{t("overview.colSpend")}</span>
      <span class="g-age">{t("overview.colAge")}</span>
      <span class="g-id">{t("overview.colIdentity")}</span>
    </div>
  );
}


const SEEN_KEY = "tower.overviewSeenAt";
/** The briefing names this many goals; the rest are a count. */
const BRIEFING_MAX = 3;

/** A pause reason's short form: the label without its trailing aside, so "Paused (…)" never nests two parentheses. */
const shortPauseLabel = (r: NonNullable<GoalSummary["pause_reason"]>): string => pauseLabel(r).replace(/\s*[(（][^()（）]*[)）]\s*$/, "");

/** The re-entry briefing (docs/04 §4.9.1): what moved since you last looked, one line, dismissable. */
function Briefing() {
  const since = Number(localStorage.getItem(SEEN_KEY) ?? 0);
  onCleanup(() => localStorage.setItem(SEEN_KEY, String(Date.now())));
  const [open, setOpen] = createSignal(true);
  const changed = createMemo(() => (since ? goalList().filter((g) => g.updated_at > since && g.state !== "archived") : []));
  const shown = () => changed().slice(0, BRIEFING_MAX);
  const more = () => changed().length - shown().length;
  const describe = (g: GoalSummary) =>
    g.state === "paused" && g.pause_reason
      ? t("overview.pausedWith", { reason: shortPauseLabel(g.pause_reason) })
      : g.needs_you > 0 && g.state === "running"
        ? modeLabel("waiting_on_you")
        : statusWord(g);
  return (
    <Show when={open() && changed().length > 0}>
      <div class="today-bar" role="status">
        <span class="briefing-title">{t("overview.since", { time: clock(since) })}</span>
        <For each={shown()}>
          {(g) => (
            <button class="briefing-item link-plain" onClick={() => go({ name: "goal", id: g.id })} title={`${g.id}, ${describe(g)}`}>
              <span class="num t3">{g.id}</span> {describe(g)}
            </button>
          )}
        </For>
        <Show when={more() > 0}>
          <span class="briefing-item briefing-more t3">{t("overview.moreGoals", { n: more() })}</span>
        </Show>
        <button class="link meta text-btn" onClick={() => setOpen(false)}>
          {t("overview.gotIt")}
        </button>
      </div>
    </Show>
  );
}

/** The one-line quick path (docs/04 §4.10.3): intent in, minimal contract out. */
function QuickPath(props: { project?: string }) {
  const [intent, setIntent] = createSignal("");
  const [project, setProject] = createSignal<string>(props.project ?? state.projects[0]?.id ?? "");
  const [busy, setBusy] = createSignal(false);
  const current = () => state.projects.find((p) => p.id === (props.project ?? project())) ?? state.projects[0];

  const submit = async (e: KeyboardEvent) => {
    if (e.key !== "Enter" || ime(e)) return;
    const text = intent().trim();
    if (!text || !current()) return;
    e.preventDefault();
    if (e.altKey) {
      go({ name: "new", projectId: current()!.id });
      sessionStorage.setItem("tower.draftIntent", text);
      setIntent("");
      return;
    }
    setBusy(true);
    const g = await act(() => api.quickGoal(current()!.id, text));
    setBusy(false);
    if (g) setIntent("");
  };

  return (
    <div class="quick">
      <Show when={state.projects.length > 1 && !props.project}>
        <Select
          class="quick-project"
          label={t("contract.project")}
          value={current()?.id ?? ""}
          options={state.projects.map((p) => ({ value: p.id, label: p.name }))}
          onChange={setProject}
        />
      </Show>
      <div class="quick-line">
        <span class="quick-prompt" aria-hidden="true">
          ›
        </span>
        <input
          class="quick-input"
          aria-label={t("overview.quickLabel", { project: current()?.name ?? t("overview.project") })}
          placeholder={t("overview.quickPlaceholder", { project: current()?.name ?? t("overview.project") })}
          value={intent()}
          disabled={busy()}
          onInput={(e) => setIntent(e.currentTarget.value)}
          onKeyDown={submit}
        />
        <div class="quick-hints" aria-hidden="true">
          {t("overview.quickHints")}
        </div>
      </div>
      <Show when={current() && !current()!.test_command}>
        <div class="quick-warn meta">
          {t("overview.noTestCommand")}
          <Button size="s" variant="ghost" onClick={() => go({ name: "settings" })}>
            {t("overview.setTestCommand")}
          </Button>
        </div>
      </Show>
      <BaseTestsNotice projectId={current()?.id} />
    </div>
  );
}
