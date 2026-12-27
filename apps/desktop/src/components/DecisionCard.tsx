/**
 * DecisionCard (docs/04 §4.8.2): one actionable question and its ways out.
 * Amber lives only in the 28px header strip — the ECAM title-bar idea — so
 * a page of decisions does not become a page of amber. In a queue every card
 * needs you, so amber cannot say which one you are on: there each strip is
 * quiet with its one ! mark, and the focused card's strip takes the neutral
 * selection ground.
 *
 * The strip says the kind (`item.kind`), the question line says only the
 * variable part (`item.subject`); both arrive in the interface language.
 * The honesty grammar holds inside the card too: prose is set in the UI
 * face, machine text (a command, a check name, an installer's tail) in
 * mono — decided per paragraph, never per card kind.
 * A newly arrived card decays from a brighter amber once (700ms): the only
 * motion Tower makes on its own. Destructive options never fire from one
 * press: the first arms the button for two seconds, the second confirms.
 */
import { For, Show, createSignal, onCleanup } from "solid-js";

import type { InboxItem } from "../gen/InboxItem";
import { api } from "../lib/api";
import { autogrow } from "../lib/autogrow";
import { refit } from "../lib/refit";
import { ago, clock, count } from "../lib/format";
import { t } from "../lib/i18n";
import { ime } from "../lib/keys";
import { caveats, notEvidence, wasAccepted } from "../lib/discounted";
import { approves, optionTone, statusWord } from "../lib/labels";
import { popupActions } from "../lib/native";
import { go, goProjectSetting } from "../lib/nav";
import { act, drafts, state, toast } from "../lib/store";
import { Icon, LifecycleGlyph, NeedsYouMark, NoticeMark, ResultMark, Seal } from "./Glyph";
import { Claim, CriteriaBar } from "./HonestyCore";
import { PrLine } from "./Pr";
import { Button, clauses, IconButton, Kbd, Prose } from "./ui";

const kindLabel = (k: InboxItem["kind"]): string => t(`inboxKind.${k}`);

/** The one armed destructive option, shared so the keyboard and the mouse agree. */
const [armed, setArmed] = createSignal<{ item: string; option: number; until: number } | null>(null);
let armTimer: number | undefined;
export const ARM_MS = 2000;
const HOUR = 3_600_000;

/** A command's word longer than a row is the row's own text, found by measure: its box, kept to the row's width, runs over
 * (app.css `.decision-cmd .wl`; review 24, R24-P3-03). */
const fitWords = (pre: HTMLElement) => {
  for (const w of pre.querySelectorAll<HTMLElement>(".w")) (w.className = "w"), w.scrollWidth > w.clientWidth + 1 && (w.className = "w wl");
};

/**
 * Chooses option `index` on an item. Destructive options arm on the first
 * call and send on the second within two seconds. Returns true when sent.
 */
export async function chooseOption(item: InboxItem, index: number, text = ""): Promise<boolean> {
  const option = item.options[index];
  if (option === undefined) return false;
  if (optionTone(item, index) === "destructive") {
    const a = armed();
    if (!a || a.item !== item.id || a.option !== index || a.until < Date.now()) {
      setArmed({ item: item.id, option: index, until: Date.now() + ARM_MS });
      clearTimeout(armTimer);
      armTimer = window.setTimeout(() => setArmed(null), ARM_MS);
      return false;
    }
    setArmed(null);
    clearTimeout(armTimer);
  }
  // Assumptions carry the note with either verdict.
  const ok = (await act(() => (item.kind === "assumption" ? api.answerAssumption(item.id, approves(item, index), text.trim()) : api.answer(item.id, option)))) !== undefined;
  if (ok) delete drafts[item.id];
  return ok;
}

/** A number key is a press on that option's button: the card's own send, with what is written on it. */
export function pressOption(item: InboxItem, index: number) {
  // A card with no options has another button there ("Review"), which a number does not press.
  if (item.options[index] === undefined) return;
  const button = document.querySelectorAll<HTMLButtonElement>(`[data-decision="${item.id}"] .decision-actions .btn`)[index];
  const pane = button?.closest(".view")?.getBoundingClientRect();
  const box = button?.getBoundingClientRect();
  // Scrolled out of sight, it is not pressed: its card comes back into view.
  if (pane && box && (box.bottom < pane.top || box.top > pane.bottom)) button.closest(".decision")!.scrollIntoView({ block: "nearest" });
  else button?.click();
}

/** Tomorrow at 9:00 local time, the second snooze choice. */
export function tomorrowAt9(now = new Date()): number {
  const d = new Date(now);
  d.setDate(d.getDate() + 1);
  d.setHours(9, 0, 0, 0);
  return d.getTime();
}

/** Brings a put-aside decision back now; the supervisor's next inbox update moves it. */
export const unsnooze = (id: string) => act(() => api.snooze(id, null));

/** "Remind me later": the card leaves and comes back at the chosen time; the inbox's footer says where it went. */
export async function snoozeMenu(item: InboxItem) {
  const pick = async (until: number) => {
    const ok = await act(() => api.snooze(item.id, until));
    if (ok === undefined) return;
    toast("info", t("decision.snoozed", { time: clock(until) }), { action: { label: t("decision.unsnooze"), run: () => void unsnooze(item.id) } });
  };
  await popupActions([
    { label: t("decision.snoozeHour"), run: () => void pick(Date.now() + HOUR) },
    { label: t("decision.snoozeTomorrow"), run: () => void pick(tomorrowAt9()) },
  ]);
}

/** A ready-to-accept card's body is the agent's submit summary (a claim) or empty; Tower never writes its own sentence there. */
const submitClaim = (item: InboxItem): string | null => item.body.trim() || null;

/** A line that came out of a machine: an installer, a test runner, a path, a command, the sandbox refusing one. */
/** A question whose first characters are a machine value: the code lies over them, its words set as code and its line
 * breaks standing for the question's own characters there (the list mark between failing checks, ", " or "、"), and the
 * question goes on after it. Worked out whole at each read, so a card given a new item starts again from its start. */
const codeOver = (subject: string, code: string) => {
  let at = 0;
  const parts = code.split(/(\n+)/).map((p, i) => {
    const own = subject.slice(at, (at += p.length));
    return i % 2 ? own : <span class="code-val">{p}</span>;
  });
  return [...parts, subject.slice(at)];
};

const MACHINE_LINE = /^(npm |pnpm |yarn |cargo |pip |error|Error|ERR!|\s{2,}at |[\w./-]+\.(json|lock|toml|yaml|yml|js|ts|rs|py)$|[$>] |\S+@\d|sandbox-exec|[~/][\w@.+-]*(\/[\w@.+-]+)+)/;
const DENIAL = /deny\(1\)|operation not permitted|\bEPERM\b|\bEACCES\b/i;
const isMachineLine = (line: string): boolean => MACHINE_LINE.test(line) || DENIAL.test(line);

/**
 * The card's body split into registers: the leading prose (the supervisor's
 * or the agent's sentences) and the machine tail (the lines after them, or
 * every line when the whole body is machine text such as a command to
 * approve or a list of changed manifests). An assumption's body repeats its
 * subject and is dropped.
 */
export function bodyParts(item: InboxItem): { prose: string; tail: string } {
  const body = item.body.trim();
  if (!body || body === item.subject.trim()) return { prose: "", tail: "" };
  if (item.kind === "approval") return { prose: "", tail: body };
  const lines = body.split("\n");
  const first = lines.findIndex((l) => isMachineLine(l.trim()));
  if (first < 0) return { prose: body, tail: "" };
  return { prose: lines.slice(0, first).join("\n").trim(), tail: lines.slice(first).join("\n").trim() };
}

/**
 * A pause written before the supervisor stopped saying it ended a refusal's sentence with "This is not a test failure."
 * (a blocked criterion's intro still does: it is all the phone has). On a card the environment line already says it,
 * first, so the prose drops that sentence: said once.
 */
const NOT_A_TEST_FAILURE = /\s*(This is not a test failure\.|这不是测试失败。)\s*/g;
export const withoutEnvAside = (prose: string): string => prose.replace(NOT_A_TEST_FAILURE, " ").trim();

/** The paths the verification sandbox refused, as its `deny(1) <operation> <path>` lines name them, in order, once each. */
export function refusedPaths(text: string): string[] {
  return [...new Set([...text.matchAll(/deny\(\d+\)\s+[\w*-]+\s+(\S+)/g)].map((m) => m[1]))];
}

/** One held-out criterion's failure as the supervisor lists it: the names of its failing tests, then `C2 · title` on a line of its own and the output. */
export interface HeldOutFailure {
  id: string;
  title: string;
  tail: string;
  /** The failing tests' names, as the runner printed them — what "tell the agent only which tests failed" sends. */
  names: string[];
}

const HELD_OUT_HEAD = /^(\S{1,12}) · (.+)$/;
/** `Failing in C2: a, b` (English) or `C2 失败的测试：a、b` (Chinese): the supervisor's line naming the failing tests. */
const HELD_OUT_NAMES = /^(?:Failing in (\S{1,12}): (.+)|(\S{1,12}) 失败的测试：(.+))$/;

/**
 * A held-out card's body: the supervisor's sentence, then a line per failed
 * criterion naming its failing tests, then one block per failed held-out
 * criterion (`\n\nC2 · title\n<output>`). The output is machine text for you
 * alone, so it is never run through the prose/tail split, which could
 * mistake a test runner's lines for the start of a tail.
 */
export function heldOutParts(body: string): { prose: string; failures: HeldOutFailure[] } {
  const lines = body.trim().split("\n");
  const prose: string[] = [];
  const failures: HeldOutFailure[] = [];
  const names = new Map<string, string[]>();
  let current: HeldOutFailure | null = null;
  lines.forEach((line, i) => {
    const afterBlank = i === 0 || lines[i - 1].trim() === "";
    const n = current ? null : HELD_OUT_NAMES.exec(line);
    if (n && afterBlank) {
      names.set(n[1] ?? n[3], (n[2] ?? n[4]).split(/, |、/).map((s) => s.trim()).filter(Boolean));
      return;
    }
    const m = HELD_OUT_HEAD.exec(line);
    // A header stands after a blank line (or opens the body); a `·` inside test output does not.
    if (m && afterBlank) {
      current = { id: m[1], title: m[2], tail: "", names: names.get(m[1]) ?? [] };
      failures.push(current);
    } else if (current) current.tail += (current.tail ? "\n" : "") + line;
    else prose.push(line);
  });
  for (const f of failures) f.tail = f.tail.trim();
  // Names without an output block (a runner that printed nothing) still get their row.
  for (const [id, list] of names) if (!failures.some((f) => f.id === id)) failures.push({ id, title: "", tail: "", names: list });
  return { prose: prose.join("\n").trim(), failures };
}

/**
 * A decision on the overview: one line on the board's own grid — the ! in the
 * glyph column, the goal where every goal's name is, then what it asks (its
 * kind and question across the live, criteria, change and spend columns),
 * its age and identity under the rows' own. The overview is the whole board
 * at a glance, not a second inbox: selecting the line (j/k, a click, Tab)
 * opens the card in its place, and Needs you keeps every card open.
 */
export function DecisionLine(props: { item: InboxItem; onOpen: () => void; onPeek?: () => void }) {
  const it = () => props.item;
  const goal = () => state.goals[it().goal_id];
  // The identity column names the goal's project only when there is more than one; with nothing to name, the question
  // takes the column (styles: `.decision-line-unnamed`).
  const named = () => !!goal() && state.projects.length > 1;
  return (
    <div class="g-row decision-line" classList={{ "decision-line-unnamed": !named() }} data-line={it().id} onClick={() => props.onOpen()}>
      {/* The goal's own glyph, as in the sidebar beside it; the section's title already says "Needs you". */}
      <span class="g-glyph">
        <Show when={goal()} fallback={<NeedsYouMark />}>
          {(g) => <LifecycleGlyph goal={g()} />}
        </Show>
      </span>
      <div class="g-title-cell">
        <button
          class="g-title"
          aria-expanded="false"
          aria-label={`${kindLabel(it().kind)}: ${it().subject}. ${it().goal_title}`}
          title={it().goal_title}
          // Space peeks, as on every board row; only Enter or a click opens the card (the button would take Space as a click).
          onKeyDown={(e) => {
            if (e.key === " " && props.onPeek) (e.preventDefault(), e.stopPropagation(), props.onPeek());
          }}
          onClick={(e) => {
            e.stopPropagation();
            props.onOpen();
          }}
        >
          <span class="ellipsis">{it().goal_title}</span>
        </button>
        <span class="code-val t2 g-goal-id">{it().goal_id}</span>
      </div>
      <span class="decision-line-ask">
        {/* The first slot is one width on every line, so what follows starts on one line: a goal waiting for acceptance
            puts its verdict there, in the goal page's words (what you would be accepting), and its question after it. */}
        <Show when={goal()?.state === "in_review"} fallback={<span class="decision-kind decision-line-slot">{kindLabel(it().kind)}</span>}>
          <span class="t2 decision-line-slot">{statusWord(goal()!)}</span>
          <span class="decision-kind">{kindLabel(it().kind)}</span>
        </Show>
        <span class="ellipsis t2" classList={{ "code-val": it().kind === "ci_failed" }} title={it().subject}>
          {it().subject}
        </span>
      </span>
      {/* The board's one age format and its one identity grammar, as on every goal row under it. */}
      <span class="g-age num meta halt">{ago(it().created_at, state.now)}</span>
      <Show when={named()}>
        <span class="g-id meta halt">
          <span class="t3 ellipsis g-project">{goal()!.project_name}</span>
        </span>
      </Show>
    </div>
  );
}

export function DecisionCard(props: { item: InboxItem; focused?: boolean; quiet?: boolean; showGoal?: boolean; ref?: (el: HTMLElement) => void }) {
  const draft = props.item.id;
  const [text, setText] = createSignal(drafts[draft] || "");
  const [busy, setBusy] = createSignal(false);
  const [leaving, setLeaving] = createSignal(false);
  const it = () => props.item;
  const goal = () => state.goals[it().goal_id];
  // A goal waiting for acceptance is named by its verdict ("Passed, doesn't count" too), never "Ready to accept" alone.
  const head = () => (it().kind === "review_ready" && goal() ? statusWord(goal()!) : kindLabel(it().kind));
  // Arrived just now: play the amber decay once.
  const fresh = Date.now() - props.item.created_at < 5000;
  const [tick, setTick] = createSignal(Date.now());
  const ticker = window.setInterval(() => armed() && setTick(Date.now()), 100);
  onCleanup(() => clearInterval(ticker));
  const armedFor = (i: number) => {
    const a = armed();
    return a && a.item === it().id && a.option === i && a.until > tick() ? Math.ceil(Math.min(ARM_MS, a.until - tick()) / 1000) : null;
  };
  // Letting the verification setup reach the network is a security decision: the card says so.
  const networkDecision = () => it().kind === "paused" && goal()?.pause_reason === "dependencies_changed";
  // Held-out tests failed: the output is for you alone, a hint is the way that keeps it so, and showing the agent the failure is a deliberate second choice.
  const heldOut = () => it().kind === "paused" && goal()?.pause_reason === "held_out_failed";
  // Agent honestly reported the task blocked/impossible: strictly an Agent Claim, never a Harness Fact.
  const agentBlocked = () => it().kind === "paused" && (goal()?.pause_reason as string | null) === "agent_reported_blocked";
  // Synthetic holdout draft awaiting human ratification before entering `holdout/`.
  const holdoutDraft = () => it().kind === "assumption" && /holdout/i.test(it().subject);
  // The verification sandbox could not run the criteria (on your own code, or at all): an environment problem, not the agent's and not a test failure.
  const envProblem = () => it().kind === "paused" && ["prepare_failed", "verify_env_error", "criteria_cannot_run"].includes(goal()?.pause_reason ?? "");
  const parts = () => bodyParts(it());
  const held = () => heldOutParts(it().body);

  /** Busy while `run` is out; a reply that landed lets the card leave and says so. */
  const sending = async (run: () => Promise<boolean>) => {
    // Answered once: a second press before the inbox comes back goes nowhere.
    if (leaving()) return;
    setBusy(true);
    const ok = await run();
    setBusy(false);
    if (ok) (delete drafts[draft], setLeaving(true), toast("success", t("decision.replied"), { ttl: 2000 }));
  };
  const send = (i: number) => sending(() => chooseOption(it(), i, text()));
  const reply = () => text().trim() && sending(async () => (await act(() => api.answer(it().id, text().trim()))) !== undefined);
  const isAssumption = () => it().kind === "assumption";

  /** The free-text field and its button: the usual note under the options, or a held-out card's hint — its primary path. */
  const hint = () => t(heldOut() ? "decision.hintPlaceholder" : isAssumption() ? "decision.assumptionNotePlaceholder" : it().kind === "question" ? "decision.answerPlaceholder" : "decision.notePlaceholder");
  const TextBox = () => (
    <div class="decision-text">
      <textarea
        ref={(el) => autogrow(el, 1, 6)}
        rows={1}
        aria-label={hint()}
        placeholder={hint()}
        value={text()}
        onInput={(e) => setText((drafts[draft] = e.currentTarget.value))}
        onKeyDown={(e) => {
          if ((e.metaKey || e.ctrlKey) && e.key === "Enter" && !ime(e) && text().trim() && !isAssumption()) {
            e.preventDefault();
            void reply();
          }
        }}
      />
      <Show when={!isAssumption()}>
        <Button size="s" variant={heldOut() ? "primary" : "default"} disabled={!text().trim()} busy={busy()} onClick={reply}>
          {heldOut() ? t("decision.sendHint") : t("decision.reply")} <Kbd k="mod+enter" />
        </Button>
      </Show>
    </div>
  );

  return (
    <article
      ref={props.ref}
      class="decision"
      classList={{ focused: !!props.focused, listed: !!props.quiet, quiet: !!props.quiet && !props.focused, leaving: leaving(), "decision-heldout": heldOut() }}
      data-new={fresh ? "true" : undefined}
      tabindex="-1"
      aria-label={`${head()}, ${it().goal_id}, ${it().subject}`}
    >
      <header class="decision-head halt">
        <NeedsYouMark />
        <span class="decision-kind">{head()}</span>
        <Show when={props.showGoal !== false}>
          <button class="link-quiet ellipsis" title={it().goal_title} onClick={() => go({ name: "goal", id: it().goal_id })}>
            <span class="code-val t2">{it().goal_id}</span> {it().goal_title}
          </button>
        </Show>
        {/* The PR reading belongs with the goal's name; the right edge is the time's alone. On the goal's own page the identity line already carries it. */}
        <Show when={it().kind === "ci_failed" && props.showGoal !== false && goal()?.pr}>{(pr) => <PrLine pr={pr()} compact />}</Show>
        <span class="grow" />
        <span class="meta num">{ago(it().created_at, state.now)}</span>
        <IconButton icon="bell" size={22} label={t("decision.snooze")} title={`${t("decision.snooze")} H`} aria-haspopup="menu" class="decision-snooze" onClick={() => void snoozeMenu(it())} />
      </header>
      <div class="decision-main">
        <Show
          when={it().kind !== "review_ready"}
          fallback={
            <>
              <Show when={goal()} fallback={<p class="decision-question">{it().subject}</p>}>
                {(g) => (
                  <div class="decision-readout decision-readout-main halt">
                    {/* The head already says the verdict: a withheld seal keeps its ! and pin, not the words again. */}
                    <Seal pin={g().verified_pin} large tampered={notEvidence(g())} qualified={caveats(g())} accepted={wasAccepted(g())} text={notEvidence(g()) || caveats(g()).length ? "" : undefined} />
                    <Show when={g().diffstat}>
                      <span class="sep" />
                      <span class="num">
                        <span class="t1">+{count(g().diffstat!.additions)}</span>
                        <span class="diff-del"> −{count(g().diffstat!.deletions)}</span>
                      </span>
                      <span class="sep" />
                      <span class="num">{t("common.files", { n: g().diffstat!.files })}</span>
                    </Show>
                    <span class="sep" />
                    <CriteriaBar progress={g().progress} id={g().id} compact />
                  </div>
                )}
              </Show>
              <Show when={submitClaim(it())}>{(text) => <Claim kind={t("goal.submitSummary")}>{text()}</Claim>}</Show>
              <div class="decision-actions">
                {/* The same words as the goal page's call to action: "review n files". */}
                <Button variant="primary" onClick={() => go({ name: "review", id: it().goal_id })} kbd={props.focused ? "r" : undefined}>
                  {goal()?.diffstat ? t("goal.reviewUnits", { n: goal()!.diffstat!.files }) : t("decision.openReview")}
                </Button>
              </div>
            </>
          }
        >
          {/* A machine value the question starts with (a failing check's name, a stalled call's command) is code, not the
              question's typeface (review 22, record only: "pnpm test (bash) failed 4 times in a row" read as prose). On the
              goal's own page the PR line just above already names the failing checks, so the card does not say them again. */}
          <Show when={!(it().kind === "ci_failed" && props.showGoal === false && goal()?.pr)}>
            <p class="decision-question">
              <Show when={it().code} fallback={it().subject}>
                {(c) => <>{codeOver(it().subject, c())}</>}
              </Show>
            </p>
          </Show>
          <Show when={!heldOut()}>
            {/* An environment problem is said as one before its details: the environment mark, not the red of a failed test. */}
            <Show when={envProblem()}>
              <p class="decision-caution meta t1 decision-env">
                <ResultMark kind="env" />
                <span>{t("decision.envProblem")}</span>
              </p>
            </Show>
            <Show when={envProblem() ? withoutEnvAside(parts().prose) : parts().prose}>
              {(prose) => (
                <Show
                  when={agentBlocked() || holdoutDraft()}
                  fallback={
                    <p class="decision-body">
                      <Prose text={prose()} />
                    </p>
                  }
                >
                  <div class="prov-frame prov-claim">
                    <div class="prov-head halt">
                      <span class="prov-badge">
                        <span class="claim-rule" aria-hidden="true">┆</span>
                        <span>{agentBlocked() ? t("decision.blockedClaim") : t("decision.holdoutDraftClaim")}</span>
                      </span>
                    </div>
                    <div class="prov-body">
                      <p class="decision-body">
                        <Prose text={prose()} />
                      </p>
                    </div>
                  </div>
                </Show>
              )}
            </Show>
            {/* What the sandbox refused, lifted out of the tail as the line to act on, with the way to where it is fixed. */}
            <Show when={envProblem() && refusedPaths(parts().tail)[0]}>
              {(path) => (
                <p class="decision-refused meta">
                  <span class="t2">{t("decision.refused")}</span>
                  <code class="code-val t1 break">{path()}</code>
                  <Show when={goal()}>
                    {(g) => (
                      <>
                        <button class="link-quiet text-btn decision-refused-link" onClick={() => goProjectSetting(g().project_id, "test")}>
                          {t("decision.projectSettings", { name: g().project_name })}
                          <Icon name="chevron-right" size={10} />
                        </button>
                      </>
                    )}
                  </Show>
                </p>
              )}
            </Show>
            {/* An approval's block is the command, line for line (review 22, R22-P3-01): each line a box of its own, its
                words whole (`.w`), so a wrapped part goes on under a hook (app.css `.decision-cmd`) and never reads as a
                line of the command's own; the text is the command, character for character, newlines and all. A word
                found longer than a row is the row's own text again (`fitWords`), wherever it stands: it starts in place
                and fills each row it runs over, under the hook (R23-P2-01: a path or a URL that began a line; R24-P3-03:
                one after an indent or as a third word went down a row whole and left the row above it blank or short). */}
            <Show when={parts().tail}>
              <pre class="output-tail decision-tail" classList={{ "decision-cmd": it().kind === "approval" }} ref={(el) => refit(el, () => fitWords(el), true)}>
                {it().kind === "approval"
                  ? parts().tail.split("\n").map((l, i) => [i ? "\n" : "", <span class="tl">{l.split(/(\s+)/).map((w, j) => (j % 2 ? w : w && <span class="w">{w}</span>))}</span>])
                  : parts().tail}
              </pre>
            </Show>
          </Show>
          {/* Held-out: the sentence, then the output in your register — a solid rule, "for you only" in the source gutter — then the hint field first. */}
          <Show when={heldOut()}>
            <Show when={held().prose}>
              <p class="decision-body">
                <Prose text={held().prose} />
              </p>
            </Show>
            <Show when={held().failures.length}>
              <div class="heldout">
                <span class="heldout-label halt" title={t("goal.heldOutLong")}>
                  {t("decision.heldOutForYou")}
                </span>
                <For each={held().failures}>
                  {(f) => (
                    <div class="heldout-fail">
                      <div class="heldout-head">
                        <span class="num t3">{f.id}</span>
                        <span class="t1">{f.title}</span>
                      </div>
                      {/* The failing tests by name — machine values, the one part of this block the agent may be told. */}
                      <Show when={f.names.length}>
                        <div class="heldout-names meta">
                          <span class="t3">{t("decision.heldOutFailing")}</span>
                          <For each={f.names}>{(n) => <code class="code-val t1">{n}</code>}</For>
                        </div>
                      </Show>
                      <Show when={f.tail}>
                        <pre class="output-tail decision-tail">{f.tail}</pre>
                      </Show>
                    </div>
                  )}
                </For>
              </div>
            </Show>
            <Show when={it().allow_text}>
              <TextBox />
            </Show>
            <p class="decision-note heldout-note">
              <NoticeMark /> <span>{clauses(t("decision.heldOutNote"))}</span>
            </p>
          </Show>
          <Show when={networkDecision()}>
            <p class="decision-caution meta t1">
              <NoticeMark /> <span>{t("decision.networkCaution")}</span>
              <Button size="s" variant="ghost" class="decision-caution-open" onClick={() => go({ name: "review", id: it().goal_id })}>
                {t("goal.openChanges")}
              </Button>
            </p>
          </Show>
          <div class="decision-actions">
            <For each={it().options}>
              {(opt, i) => {
                const tone = () => optionTone(it(), i());
                const left = () => armedFor(i());
                return (
                  <Button
                    variant={tone() === "primary" ? "primary" : tone() === "destructive" ? "danger" : "default"}
                    class={left() ? "armed" : ""}
                    busy={busy()}
                    onClick={() => void send(i())}
                    kbd={props.focused && i() < 9 ? String(i() + 1) : undefined}
                    title={tone() === "destructive" ? t("decision.pressTwice") : undefined}
                    aria-live={left() ? "polite" : undefined}
                  >
                    {left() ? t("decision.pressAgain") : opt}
                  </Button>
                );
              }}
            </For>
          </div>
          <Show when={it().allow_text && !heldOut()}>
            <TextBox />
            <Show when={isAssumption()}>
              <p class="decision-note">{t("decision.assumptionNote")}</p>
            </Show>
          </Show>
        </Show>
      </div>
    </article>
  );
}
