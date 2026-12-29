/**
 * Needs-You (docs/04 §4.8): every item is actionable, most urgent first.
 * Two scale-style groups say the order: what blocks a run, then what is
 * ready to accept; one that arrives joins the end of its group. j/k move;
 * 1–9 pick an option on the focused card, h puts it aside, and a destructive
 * option asks for the key twice. A card put aside is not gone: the footer says
 * how many and when they come back, and opens to bring one back now.
 */
import { For, type JSX, Show, createComputed, createMemo, createSignal, onMount } from "solid-js";

import { DecisionCard, pressOption, snoozeMenu, unsnooze } from "../components/DecisionCard";
import { Icon } from "../components/Glyph";
import { Button, Empty, Kbd } from "../components/ui";
import type { InboxItem } from "../gen/InboxItem";
import { clock } from "../lib/format";
import { t } from "../lib/i18n";
import { useKeys } from "../lib/keys";
import { isBlocking } from "../lib/labels";
import { type Lingering, linger } from "../lib/linger";
import { go, lastGoal, lastInboxItemId, rememberInboxItem } from "../lib/nav";
import { reviewEach } from "../lib/reviewQueue";
import { goalList, state } from "../data/store";

/** How long a card that took the focused one's place ignores its keys. */
const SWAP_MS = 600;

export function Inbox() {
  const blocking = createMemo(() => state.inbox.filter(isBlocking));
  const review = createMemo(() => state.inbox.filter((i) => !isBlocking(i)));
  const items = createMemo(() => [...blocking(), ...review()]);
  // An answered card folds away over 160ms instead of vanishing on the next update.
  const shownBlocking = linger(blocking, (i) => i.id);
  const shownReview = linger(review, (i) => i.id);
  // The cards as they stand on the screen, without those on their way out.
  const standing = (l: Lingering<InboxItem>) => l.list().filter((i) => !l.leaving(i.id));
  const shown = () => [...standing(shownBlocking), ...standing(shownReview)];

  // The keys' card is held by its id. When it goes, the one in its place takes over, and you have not read it yet.
  const initialList = shown();
  const restored =
    (lastInboxItemId ? initialList.find((x) => x.id === lastInboxItemId) : undefined) ??
    (lastGoal ? initialList.find((x) => x.goal_id === lastGoal) : undefined);
  const [focus, setFocus] = createSignal<string | undefined>(restored?.id);
  let place = restored ? initialList.findIndex((x) => x.id === restored.id) : 0;
  let swappedAt = 0;
  const focusCard = (id: string) => {
    setFocus(id);
    rememberInboxItem(id);
  };
  onMount(() => {
    if (!restored) return;
    document.querySelector<HTMLElement>(`[data-decision="${restored.id}"] .decision`)?.scrollIntoView({ block: "nearest" });
  });
  // Where the pointer was last seen. WebKit sends a resting pointer a move when the page scrolls under it, so the first
  // move after j, k or a change of the list only says where it is; one to another place points at a card.
  let pointer: string | undefined;
  createComputed(() => {
    const list = shown();
    pointer = undefined;
    const i = list.findIndex((x) => x.id === focus());
    if (i >= 0) return void (place = i);
    const next = list[Math.min(place, list.length - 1)];
    if (!next) return;
    if (focus() !== undefined) swappedAt = Date.now();
    setFocus(next.id);
  });
  const current = () => shown().find((i) => i.id === focus());
  /** The card a key may act on: none just after a swap. */
  const keyed = () => (Date.now() - swappedAt < SWAP_MS ? undefined : current());

  const pick = (n: number) => {
    const it = keyed();
    if (it) pressOption(it, n);
  };
  const move = (d: number) => {
    const list = shown();
    const it = list[Math.max(0, Math.min(list.findIndex((x) => x.id === focus()) + d, list.length - 1))];
    if (!it) return;
    pointer = undefined;
    focusCard(it.id);
    const el = document.querySelector<HTMLElement>(`[data-decision="${it.id}"] .decision`);
    el?.focus({ preventScroll: true });
    el?.scrollIntoView({ block: "nearest" });
  };
  const point = (e: MouseEvent, id: string) => {
    const at = `${e.screenX},${e.screenY}`;
    if (pointer !== undefined && at !== pointer) focusCard(id);
    pointer = at;
  };

  useKeys(
    [
      { key: "j", run: () => move(1), desc: () => t("keys.move"), hint: "j k" },
      { key: "k", run: () => move(-1) },
      { key: "arrowdown", run: () => move(1) },
      { key: "arrowup", run: () => move(-1) },
      {
        key: "enter",
        run: () => {
          const it = keyed();
          if (!it) return;
          rememberInboxItem(it.id);
          go({ name: "goal", id: it.goal_id });
        },
        desc: () => t("keys.open"),
      },
      {
        key: "r",
        run: () => {
          const it = keyed();
          if (it?.kind !== "review_ready") return;
          rememberInboxItem(it.id);
          go({ name: "review", id: it.goal_id });
        },
        desc: () => t("keys.reviewSelected"),
      },
      // Linear's H: the selected decision steps aside until later.
      { key: "h", run: () => keyed() && void snoozeMenu(keyed()!), desc: () => t("keys.snooze") },
      ...Array.from({ length: 9 }, (_, i) => ({ key: String(i + 1), run: () => pick(i), desc: i === 0 ? () => t("keys.choose") : undefined, hint: i === 0 ? "1–9" : undefined })),
    ],
    () => t("common.needsYou"),
  );

  const running = () => goalList().filter((g) => g.state === "running").length;

  const Group = (props: { title: string; count: number; shown: Lingering<InboxItem>; aside?: JSX.Element }) => (
    <Show when={props.shown.list().length > 0}>
      <h2 class="scale-title">
        {props.title}
        <span class="num">{props.count}</span>
        {props.aside}
      </h2>
      <For each={props.shown.list()}>
        {(it) => (
          <div class="decision-slot" classList={{ leaving: props.shown.leaving(it.id) }} data-decision={it.id} onMouseMove={(e) => point(e, it.id)} onFocusIn={() => focusCard(it.id)}>
            <DecisionCard item={it} focused={current()?.id === it.id} quiet />
          </div>
        )}
      </For>
    </Show>
  );

  return (
    <div class="inbox">
      <Show
        when={items().length > 0 || shownBlocking.list().length > 0 || shownReview.list().length > 0}
        fallback={
          <Empty
            title={t("inbox.emptyTitle")}
            poster
            action={
              <Button size="s" onClick={() => go({ name: "overview" })} kbd="mod+1">
                {t("chrome.openOverview")}
              </Button>
            }
          >
            {running() > 0 ? t("inbox.emptyRunning", { n: running() }) : t("inbox.emptyBody")}
          </Empty>
        }
      >
        <Group title={t("inbox.blocking")} count={blocking().length} shown={shownBlocking} />
        <Group
          title={t("sidebar.toReview")}
          count={review().length}
          shown={shownReview}
          aside={
            <Show when={review().length > 1}>
              <Button size="s" variant="ghost" onClick={reviewEach} kbd="shift+r">
                {t("inbox.reviewAll")}
              </Button>
            </Show>
          }
        />
        <p class="key-hints" aria-hidden="true">
          <span>
            <Kbd k="j k" /> {t("inbox.keyMove")}
          </span>
          <span>
            <Kbd k="1–9" /> {t("inbox.keyChoose")}
          </span>
          <span>
            <Kbd k="h" /> {t("inbox.keySnooze")}
          </span>
          <span>{t("inbox.keyTwice")}</span>
        </p>
      </Show>
      <SnoozedFooter />
    </div>
  );
}

/** Where the put-aside cards went (the supervisor's list): a count with the next return time; open, each one with its way back. */
function SnoozedFooter() {
  const [open, setOpen] = createSignal(false);
  const until = (i: InboxItem) => i.snoozed_until ?? 0;
  const list = () => [...state.snoozed].sort((a, b) => until(a) - until(b));
  return (
    <Show when={list().length > 0}>
      <div class="snoozed" classList={{ open: open() }}>
        <button class="snoozed-head link-plain meta t3" aria-expanded={open()} onClick={() => setOpen((o) => !o)} title={t("inbox.snoozedTitle")}>
          <Icon name={open() ? "caret-down" : "caret-right"} size={10} />
          <Icon name="bell" size={10} />
          <span class="num">{t("inbox.snoozedCount", { n: list().length, time: clock(until(list()[0])) })}</span>
        </button>
        <Show when={open()}>
          <ul class="snoozed-list">
            <For each={list()}>
              {(s) => (
                <li class="snoozed-item meta">
                  <button class="link-quiet ellipsis" onClick={() => go({ name: "goal", id: s.goal_id })} title={s.subject || s.title}>
                    <span class="code-val t3">{s.goal_id}</span> {s.subject || s.title}
                  </button>
                  <span class="t3 num">{t("inbox.snoozedUntil", { time: clock(until(s)) })}</span>
                  <Button size="s" variant="ghost" onClick={() => void unsnooze(s.id)}>
                    {t("decision.unsnooze")}
                  </Button>
                </li>
              )}
            </For>
          </ul>
        </Show>
      </div>
    </Show>
  );
}
