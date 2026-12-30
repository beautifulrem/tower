/**
 * Contract Studio: 5-clause editorial contract document:
 *   01 Intent (+ pasted/dropped image attachments, the optional "done when")
 *   02 Acceptance & visual criteria (+ lazy Synthetic Holdout Drafts) — second, so the clause Tower executes is in the
 *      first screen, not under three optional text boxes
 *   03 Scope fence & limits (include/exclude/readonly, stop conditions, constraints)
 *   04 Engine, escalation & sandbox (trust tier, escalation_model, sandbox_tier, autonomy)
 *   05 Budget & dependencies (caps, wall clock, rework limit, depends_on picker)
 */
import { For, Show, Suspense, createEffect, createMemo, createResource, createSignal, on, onCleanup, onMount, untrack } from "solid-js";

import { Icon, LifecycleGlyph } from "../components/Glyph";
import { LookStepsEdit as LookSteps } from "../components/LookSteps";
import { ContractSkeleton } from "../components/ContractSkeleton";
import { BaseTestsNotice } from "../components/TestCheck";
import { Button, ClauseHead, Failed, Field, IconButton, LinesBox, Select, Toggle, fitUnit } from "../components/ui";
import type { BeforeStart } from "../gen/BeforeStart";
import type { Contract } from "../gen/Contract";
import type { ContractIssue } from "../gen/ContractIssue";
import type { Criterion } from "../gen/Criterion";
import { api, errorText } from "../data/api";
import { t } from "../lib/i18n";
import { useKeys } from "../lib/keys";
import { effectiveEngine, engineLabel, engineTrustTier, hasIssue, modelsFor } from "../lib/labels";
import { ask } from "../lib/native";
import { back, go, guardLeave } from "../lib/nav";
import { createStore, produce, unwrap } from "../data/solid";
import { act, goalList, state, toast } from "../data/store";
import { engineOptions, thinkingOptions } from "./Settings";
import { HoldoutDrafts } from "./goal/HoldoutDrafts";
import { AttachChips, collectImages, extractImages } from "./goal/SteerBox";
import type { PreviewedAttachment } from "./goal/ext";

export function blankContract(intent = "", testCommand: string | null = null): Contract {
  return {
    version: 1,
    intent,
    done_when: "",
    constraints: [],
    criteria: testCommand ? [{ id: "C1", title: t("contract.defaultCriterion"), kind: { type: "exec", command: testCommand, timeout_secs: 600 } }] : [],
    scope: { include: [], exclude: [], readonly: [] },
    budget: { soft_usd: 5, hard_usd: 8, wall_minutes: 90 },
    autonomy: "standard",
    max_rework: 3,
    setup: "",
    model: state.settings?.default_model ?? "",
    thinking: state.settings?.default_thinking ?? "",
    stop_conditions: [],
    network: false,
    ports: [],
    loopback_open: false,
    engine: "",
    escalation_model: "",
    escalation_after_reworks: 2,
    attachments: [],
    sandbox_tier: "default",
    depends_on: [],
  };
}

export const parsePorts = (s: string): number[] => [
  ...new Set(s.split(/[\s,]+/).map(Number).filter((n) => Number.isInteger(n) && n > 0 && n < 65536)),
];

/** A title made from the purpose: its first line, cut at a word (or, in Chinese, any character) near 60, with "…" when cut. */
export const titleFrom = (intent: string): string => {
  const line = intent.trim().split("\n")[0];
  return line.length > 60 ? `${line.slice(0, 60).replace(/^(.{31,})\s.*/, "$1").replace(/[\s,.;:，。；：]+$/, "")}…` : line;
};

export function ContractEditor(props: { projectId?: string; draftId?: string; amendId?: string }) {
  const editingId = props.draftId ?? props.amendId;
  const [projectId, setProjectId] = createSignal(props.projectId ?? state.projects[0]?.id ?? "");
  const [title, setTitle] = createSignal("");
  const [c, setC] = createStore<Contract>(blankContract());
  const [issues, setIssues] = createSignal<ContractIssue[]>([]);
  const [notes, setNotes] = createSignal<string[]>([]);
  const [valErr, setValErr] = createSignal<string | null>(null);
  const [ratifyErr, setRatifyErr] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [touched, setTouched] = createSignal(!!editingId);
  const [dragOver, setDragOver] = createSignal(false);
  const [holdoutOpen, setHoldoutOpen] = createSignal(false);
  const [models] = createResource(() => api.models().catch(() => []));
  let fileInput!: HTMLInputElement;

  const engine = () => effectiveEngine(c.engine, state.settings?.engine);
  const sandbox = () => !state.desk.env ? t("settings.testCheckRunning") : t(hasIssue(state.desk.env, "no_sandbox") ? "chrome.sandboxOff" : "contract.sandboxDefault");
  const defaultModel = () => ({ value: "", label: t("common.engineDefault", { engine: engineLabel(engine()) }) });
  const mappedModels = () => modelsFor(models() ?? [], engine()).map((m) => ({ value: `${m.provider}/${m.id}`, label: engine() === "claude-code" ? m.name : `${m.provider}/${m.id}` }));
  const modelOptions = Object.assign(() => [defaultModel(), ...mappedModels()], { base: () => [defaultModel()] });
  const escOptions = () => [{ value: "", label: t("settings.escalationOff") }, ...mappedModels()];
  const projectGoals = createMemo(() => goalList().filter((g) => g.project_id === projectId() && g.id !== editingId && !["archived", "abandoned"].includes(g.state)));

  let initialized = false;
  let syncing = false;
  let c1SeededCmd: string | null = null;
  // A draft or contract that could not be read is not this blank form: nothing may be saved over it.
  const [loadFailed, setLoadFailed] = createSignal<unknown>(null);
  // Nor is it while it is still being read: until then the skeleton stands in, and nothing saves.
  const [ready, setReady] = createSignal(!editingId);
  // The contract as it was read (or first drawn): leaving with anything else asks first. A save leaves without asking.
  let base: string | null = null;
  let saved = false;
  const now = () => untrack(() => JSON.stringify([title(), projectId(), c]));
  // While a save is in flight there is nothing to ask: the move is refused, and the save itself leaves (or stays).
  onCleanup(guardLeave(() => saved || (!busy() && (base === null || now() === base || ask(t("contract.leaveConfirm"), { ok: t("contract.discard"), cancel: t("contract.keepEditing"), kind: "warning" })))));
  const load = async () => {
    setLoadFailed(null);
    const d = await api.goal(editingId!).catch((e) => (setLoadFailed(e ?? "error"), null));
    if (!d) return;
    setTitle(d.summary.title);
    setProjectId(d.summary.project_id);
    setC({ ...structuredClone(d.contract), escalation_model: d.contract.escalation_model ?? "", escalation_after_reworks: d.contract.escalation_after_reworks ?? 2, attachments: d.contract.attachments ?? [], sandbox_tier: d.contract.sandbox_tier ?? "default", depends_on: d.contract.depends_on ?? [] });
    setReady(true);
    base = now();
    initialized = true;
  };
  onMount(async () => {
    if (editingId) await load();
    else {
      const project = state.projects.find((p) => p.id === projectId());
      const intent = sessionStorage.getItem("tower.draftIntent") ?? "";
      sessionStorage.removeItem("tower.draftIntent");
      c1SeededCmd = project?.test_command || null;
      setC(blankContract("", c1SeededCmd));
      setTitle("");
      // Words carried in from the board are yours too: the blank form is the baseline, so leaving with them asks.
      base = now();
      if (intent) (setC("intent", intent), setTitle(titleFrom(intent)));
      initialized = true;
      // A new contract starts where you write: the intent (the title is optional, made from it), caret after any carried words.
      queueMicrotask(() => intentEl && (intentEl.focus(), intentEl.setSelectionRange(intentEl.value.length, intentEl.value.length)));
    }
  });

  let vt: number | undefined;
  let valSeq = 0;
  let valKey: string | null = null;
  const snap = (): Contract => {
    const contract = structuredClone(unwrap(c));
    if (contract.attachments?.length) contract.attachments = contract.attachments.map((a) => { const { preview: _, ...rest } = a as PreviewedAttachment; return rest; });
    return contract;
  };
  const vKey = (x: Contract, pid = projectId()) => JSON.stringify([pid, x.intent, x.criteria, x.budget, x.scope, x.depends_on ?? []]);
  const runValidation = async (contract = snap(), pid = projectId(), key = vKey(contract, pid)): Promise<BeforeStart | string> => {
    clearTimeout(vt);
    const seq = ++valSeq;
    try {
      const preflight = pid ? await api.beforeStart(pid, editingId ?? null, contract) : null;
      const res: BeforeStart = preflight && typeof preflight === "object"
        ? { errors: preflight.errors ?? [], notes: preflight.notes ?? [] }
        : { errors: await api.validateContract(contract), notes: [] };
      if (seq === valSeq) (valKey = key, setValErr(null), setIssues(res.errors), setNotes(res.notes));
      return res;
    } catch (e) {
      const msg = errorText(e) || "error";
      if (seq === valSeq) (valKey = null, setValErr(msg), setNotes([]));
      return msg;
    }
  };
  onCleanup(() => clearTimeout(vt));
  createEffect(
    on(
      () => [projectId(), JSON.stringify(c)] as const,
      () => {
        const ran = valSeq > 0;
        if (ran && initialized && !syncing) setTouched(true);
        setRatifyErr(null);
        if (valKey === untrack(() => vKey(c))) return;
        ++valSeq;
        valKey = null;
        setValErr(null);
        clearTimeout(vt);
        if (!ran || !initialized) void runValidation();
        else vt = window.setTimeout(() => void runValidation(), 200);
      },
    ),
  );

  const inField = (issue: ContractIssue, field: string) => issue.field === field || issue.field.startsWith(field + ".");
  const issueFor = (field: string) => (touched() ? (issues().find((i) => inField(i, field))?.message ?? null) : null);

  let intentEl: HTMLTextAreaElement | undefined;
  const focusInvalid = (field: string, s: Contract) => {
    const nth = (p: ParentNode | null | undefined, sel: string, i = 0) => p?.querySelectorAll<HTMLElement>(sel)[i];
    const ed = intentEl?.closest(".editor");
    const [part, name = "", what = "", line = "1"] = field.split(".");
    let el: HTMLElement | undefined;
    if (part === "criteria") {
      const ids = s.criteria.map((c) => c.id);
      const row = nth(ed, ".criterion-edit", what === "id" ? ids.lastIndexOf(name) : ids.indexOf(name));
      if (what === "steps") el = nth(row, ".look-step input", +line - 1);
      else if (what === "timeout_secs") el = nth(row, ".timeout input");
      else if (what === "command") el = nth(row, ".criterion-cmd-row");
      else if (what === "start" || what === "url") el = nth(row, ".look-fields input", what === "url" ? 1 : 0);
      el ??= nth(row, "input");
    } else if (part === "budget") el = nth(ed, ".editor-grid2 input", name === "hard_usd" ? 1 : 0);
    else if (part === "scope") el = nth(ed, ".editor-grid3 textarea", ["include", "exclude", "readonly"].indexOf(name));
    else if (part === "depends_on") el = nth(ed, ".dep-pick-btn.active") ?? nth(ed, ".dep-pick-btn");
    (el ?? intentEl)?.focus();
  };
  // A criterion you add is one you are about to name: its title takes the focus.
  let focusId: string | null = null;
  const addCriterion = (kind: Criterion["kind"]["type"]) => {
    let id = `C${c.criteria.length + 1}`;
    while (c.criteria.some((x) => x.id === id)) id = `C${Number(id.slice(1)) + 1}`;
    const k: Criterion["kind"] =
      kind === "exec" ? { type: "exec", command: "", timeout_secs: 600 } : kind === "look" ? { type: "look", start: "", url: "http://localhost:3000/", timeout_secs: 60 } : { type: "human" };
    focusId = id;
    setC("criteria", (l) => [...l, { id, title: "", kind: k }]);
  };
  const setKind = (i: number, fn: (k: Criterion["kind"]) => void) => setC("criteria", i, "kind", produce(fn));

  // A saved draft's or contract's images change with the save, not before: one removed here is deleted once the
  // contract without it is saved, and one added here is deleted if you leave without saving.
  const removed: PreviewedAttachment[] = [];
  const added: PreviewedAttachment[] = [];
  // An upload that lands after the editor saved or closed is in no contract: its file goes at once.
  let closed = false;
  const addImages = (files: File[]) =>
    void collectImages(files, editingId, (ref) => {
      if (saved || closed) return drop([ref]);
      added.push(ref);
      setC("attachments", (l) => [...(l ?? []), ref]);
    });
  const removeAtt = (att: PreviewedAttachment) => {
    setC("attachments", (l) => (l ?? []).filter((x) => x.id !== att.id));
    if (editingId) removed.push(att);
  };
  const drop = (atts: PreviewedAttachment[]) => {
    if (editingId) for (const a of atts.splice(0)) void api.deleteAttachment?.(editingId, a.id).catch(() => {});
  };
  const markSaved = () => {
    saved = true;
    added.length = 0;
    drop(removed);
  };
  onCleanup(() => ((closed = true), saved || drop(added)));
  const toggleDep = (id: string) => setC("depends_on", (l) => ((l ?? []).includes(id) ? (l ?? []).filter((x) => x !== id) : [...(l ?? []), id]));
  const switchProject = (nextId: string) => {
    if (nextId === projectId()) return;
    const nextCmd = state.projects.find((p) => p.id === nextId)?.test_command || null;
    const i = c.criteria.findIndex((x) => x.id === "C1");
    const c1 = c.criteria[i];
    const pristine = c1SeededCmd && JSON.stringify(c1) === JSON.stringify(blankContract("", c1SeededCmd).criteria[0]);
    syncing = true;
    setProjectId(nextId);
    if (pristine) (nextCmd ? setKind(i, (k) => k.type === "exec" && (k.command = nextCmd)) : setC("criteria", (l) => l.filter((_, j) => j !== i)), (c1SeededCmd = nextCmd));
    else if (!c.criteria.length && nextCmd) (setC("criteria", blankContract("", nextCmd).criteria), (c1SeededCmd = nextCmd));
    else c1SeededCmd = null;
    const prev = c.depends_on ?? [];
    const next = prev.filter((id) => projectGoals().some((g) => g.id === id));
    const removed = prev.length - next.length;
    if (removed) setC("depends_on", next);
    syncing = false;
    setHoldoutOpen(false);
    if (removed) toast("info", t("contract.dependsOnCleared", { n: removed }));
  };

  const save = async (ratify: boolean) => {
    // ⌘↩ is not a button: a second press while the first save is in flight must not create the goal twice.
    if (busy() || !ready() || loadFailed()) return;
    setBusy(true);
    setRatifyErr(null);
    try {
      const contract = snap();
      const formAtStart = now();
      if (ratify) {
        const pid = projectId();
        const key = vKey(contract, pid);
        const out = valKey === key && !valErr() ? { errors: issues(), notes: notes() } : await runValidation(contract, pid, key);
        if (closed || now() !== formAtStart) return;
        if (typeof out === "string") {
          clearTimeout(vt);
          valKey = null;
          setValErr(out);
          setTouched(true);
          return;
        }
        if (valKey !== key) (clearTimeout(vt), valKey = key, setValErr(null), setIssues(out.errors), setNotes(out.notes));
        const err = out.errors.find((i) => i.level === "error");
        if (err) {
          setTouched(true);
          focusInvalid(err.field, contract);
          return;
        }
      }
      if (props.amendId) {
        if ((await act(() => api.amendContract(props.amendId!, contract), t("contract.amended"))) !== undefined) markSaved(), back();
      } else if (props.draftId) {
        // A draft that failed to save must not be ratified as its old version, nor left behind with your edits.
        let errMsg: string | null = null;
        const savedDraft = await act(async () => {
          try {
            await api.updateDraft(props.draftId!, title(), contract);
            return true;
          } catch (e) {
            errMsg = errorText(e) || "error";
            throw e;
          }
        });
        if (!savedDraft) {
          setRatifyErr(errMsg ?? "error");
          setTouched(true);
          return;
        }
        if (ratify) {
          const ratified = await act(async () => {
            try {
              await api.ratify(props.draftId!);
              return true;
            } catch (e) {
              errMsg = errorText(e) || "error";
              throw e;
            }
          }, t("trace.evContractRatified"));
          if (!ratified) {
            setRatifyErr(errMsg ?? "error");
            setTouched(true);
            return;
          }
        }
        markSaved();
        go({ name: "goal", id: props.draftId });
      } else {
        const g = await act(() => api.createGoal({ project_id: projectId(), title: title().trim() || titleFrom(contract.intent), contract, ratify }));
        if (g) markSaved(), go({ name: "goal", id: g.id });
      }
    } finally {
      setBusy(false);
    }
  };

  useKeys([{ key: "mod+enter", run: () => !busy() && void save(true), inInputs: true }]);

  const projectName = () => state.projects.find((p) => p.id === projectId())?.name ?? "";
  const mastState = () => (props.amendId ? t("contract.mastAmend", { v: c.version }) : props.draftId ? t("contract.mastDraft") : t("contract.mastNew"));
  const footerError = () => (touched() ? (ratifyErr() ?? valErr() ?? issues().find((i) => i.level === "error")?.message ?? "") : "");
  const canRetry = () => touched() && !!(ratifyErr() || valErr());

  return (
    <Show when={!loadFailed()} fallback={<div class="page-loading"><Failed error={loadFailed()} onRetry={() => void load()} /></div>}>
      <Show when={ready()} fallback={<ContractSkeleton />}>
        <div class="editor">
          <div class="editor-main">
            {/* What this is, then where: "New contract  shop", told apart by a gap and the project's weight (no dot: docs/12). */}
            <div class="contract-mast">
              <span class="contract-mast-word">{mastState()}</span>
              <Show when={projectName()}>
                <span class="sep" />
                <span class="contract-mast-project">{projectName()}</span>
              </Show>
            </div>

            <div class="editor-block">
              <ClauseHead n={1} title={t("contract.intentBlock")} />
              <Show when={!editingId && state.projects.length > 1}>
                <Field label={t("contract.project")}>
                  <Select value={projectId()} options={state.projects.map((p) => ({ value: p.id, label: p.name }))} onChange={switchProject} />
                </Field>
              </Show>
              <Field label={t("contract.title")}>
                <input value={title()} onInput={(e) => setTitle(e.currentTarget.value)} placeholder={t("contract.titlePlaceholder")} disabled={!!props.amendId} />
              </Field>
              <Show when={!editingId}><BaseTestsNotice projectId={projectId()} /></Show>
              <Field label={t("contract.intent")} error={issueFor("intent")} class="field-intent">
                <textarea
                  ref={intentEl}
                  rows={2}
                  class="reading"
                  value={c.intent}
                  onInput={(e) => setC("intent", e.currentTarget.value)}
                  onDragOver={(e) => (e.preventDefault(), setDragOver(true))}
                  onDragLeave={() => setDragOver(false)}
                  onDrop={(e) => (e.preventDefault(), setDragOver(false), void addImages(extractImages(e.dataTransfer)))}
                  onPaste={(e) => {
                    const imgs = extractImages(e.clipboardData);
                    if (imgs.length) (e.preventDefault(), void addImages(imgs));
                  }}
                  placeholder={t("contract.intentPlaceholder")}
                />
              </Field>
              <div
                class="intent-attach"
                classList={{ "drag-over": dragOver() }}
                onDragOver={(e) => (e.preventDefault(), setDragOver(true))}
                onDragLeave={() => setDragOver(false)}
                onDrop={(e) => (e.preventDefault(), setDragOver(false), void addImages(extractImages(e.dataTransfer)))}
              >
                <input ref={fileInput} type="file" accept="image/*" multiple hidden onChange={(e) => (e.currentTarget.files?.length && void addImages(Array.from(e.currentTarget.files)), (e.currentTarget.value = ""))} />
                <button type="button" class="link-quiet text-btn intent-attach-btn" onClick={() => fileInput.click()}>
                  <Icon name="plus" size={10} /> {t("contract.attachShot")}
                </button>
                <span>{t("contract.attachHint")}</span>
              </div>
              <AttachChips items={c.attachments ?? []} onRemove={removeAtt} />
              <Field label={t("contract.doneWhen")}>
                <textarea rows={2} value={c.done_when} onInput={(e) => setC("done_when", e.currentTarget.value)} />
              </Field>
            </div>

            <div class="editor-block">
              <ClauseHead n={2} title={t("contract.criteriaBlock")}>
                <Button size="s" variant="ghost" onClick={() => addCriterion("exec")}><Icon name="plus" size={10} />{t("contract.addCommand")}</Button>
                <Button size="s" variant="ghost" onClick={() => addCriterion("look")} title={t("contract.lookHint")}><Icon name="plus" size={10} />{t("contract.addLook")}</Button>
                <Button size="s" variant="ghost" onClick={() => addCriterion("human")}><Icon name="plus" size={10} />{t("contract.addHuman")}</Button>
              </ClauseHead>
              <p class="field-hint" style={{ "margin-bottom": "12px" }}>{t("contract.criteriaHint")}</p>
              <For each={c.criteria}>
                {(cr, i) => (
                  <div class="criterion-edit" classList={{ "criterion-edit-look": cr.kind.type === "look" }}>
                    <span class="num">{cr.id}</span>
                    <input
                      ref={(el) => cr.id === focusId && ((focusId = null), queueMicrotask(() => el.focus()))}
                      value={cr.title}
                      aria-label={`${cr.id} ${t("contract.criterionTitle")}`}
                      placeholder={cr.kind.type === "look" ? t("contract.lookTitlePlaceholder") : t("contract.criterionTitle")}
                      onInput={(e) => setC("criteria", i(), "title", e.currentTarget.value)}
                    />
                    <Show when={cr.kind.type !== "human"} fallback={<span class="meta">{t("contract.humanCheck")}</span>}>
                      <span class="unit-wrap timeout" classList={{ "timeout-look": cr.kind.type === "look" }} ref={fitUnit}>
                        <input class="num" type="number" min="1" value={(cr.kind as { timeout_secs: number }).timeout_secs} title={t("contract.timeout")} aria-label={`${cr.id} ${t("contract.timeout")}`} onInput={(e) => setKind(i(), (k) => k.type !== "human" && (k.timeout_secs = Number(e.currentTarget.value) || 1))} />
                        <span class="field-unit">{cr.kind.type === "look" ? t("contract.secondsReachable") : t("contract.seconds")}</span>
                      </span>
                    </Show>
                    <IconButton icon="cross" size={24} label={t("common.delete")} onClick={() => setC("criteria", (l) => l.filter((_, j) => j !== i()))} />
                    <Show when={cr.kind.type === "exec"}>
                      <input class="mono criterion-cmd-row" aria-label={`${cr.id} ${t("contract.addCommand")}`} value={(cr.kind as { command: string }).command} placeholder={t("common.eg", { x: "pnpm test -- checkout" })} onInput={(e) => setKind(i(), (k) => k.type === "exec" && (k.command = e.currentTarget.value))} />
                    </Show>
                    <Show when={cr.kind.type === "look"}>
                      <div class="criterion-cmd-row look-fields">
                        <input class="mono" aria-label={`${cr.id} ${t("contract.lookStart")}`} value={(cr.kind as { start: string }).start} placeholder={t("contract.lookStartPlaceholder")} onInput={(e) => setKind(i(), (k) => k.type === "look" && (k.start = e.currentTarget.value))} />
                        <input class="mono" aria-label={`${cr.id} ${t("contract.lookUrl")}`} value={(cr.kind as { url: string }).url} placeholder={t("common.eg", { x: "http://localhost:3000/checkout" })} onInput={(e) => setKind(i(), (k) => k.type === "look" && (k.url = e.currentTarget.value))} />
                      </div>
                      <span class="criterion-cmd-row field-hint">{t("contract.lookHint")}</span>
                      <LookSteps id={cr.id} steps={(cr.kind as { steps?: string[] }).steps ?? []} issues={touched() ? issues().filter((x) => inField(x, `criteria.${cr.id}.steps`)).map((x) => x.message) : []} onChange={(steps) => setKind(i(), (k) => k.type === "look" && (steps.length ? (k.steps = steps) : delete k.steps))} />
                    </Show>
                  </div>
                )}
              </For>
              <Show when={issueFor("criteria")}><p class="field-warn">{issueFor("criteria")}</p></Show>
              <Field label={t("contract.setup")}>
                <input class="mono" value={c.setup} onInput={(e) => setC("setup", e.currentTarget.value)} placeholder={t("common.eg", { x: "pnpm install --frozen-lockfile" })} />
              </Field>
              <div class="row" style={{ "margin-top": "4px" }}>
                <Button size="s" variant="ghost" aria-expanded={holdoutOpen()} onClick={() => setHoldoutOpen((o) => !o)}>
                  <Icon name="harness" size={10} /> {t("contract.synthHoldout")}
                </Button>
              </div>
              <Show when={holdoutOpen()}><HoldoutDrafts projectId={projectId()} intent={c.intent} onClose={() => setHoldoutOpen(false)} /></Show>
            </div>

            <div class="editor-block">
              <ClauseHead n={3} title={t("contract.scopeBlock")} />
              <p class="field-hint" style={{ "margin-bottom": "12px" }}>{t("contract.scopeHint")}</p>
              <div class="editor-grid3">
                <Field label={t("contract.include")}><LinesBox class="mono" value={c.scope.include} onLines={(l) => setC("scope", "include", l)} placeholder={t("contract.includePlaceholder")} /></Field>
                <Field label={t("contract.exclude")}><LinesBox class="mono" value={c.scope.exclude} onLines={(l) => setC("scope", "exclude", l)} /></Field>
                <Field label={t("contract.readonly")}><LinesBox class="mono" value={c.scope.readonly} onLines={(l) => setC("scope", "readonly", l)} placeholder={t("common.eg", { x: "**/__snapshots__/**" })} /></Field>
              </div>
              <Show when={issueFor("scope.include") ?? issueFor("scope.exclude") ?? issueFor("scope.readonly")}>
                {(err) => <p class="field-error">{err()}</p>}
              </Show>
              <Field label={t("contract.stopConditions")}>
                <LinesBox value={c.stop_conditions} onLines={(l) => setC("stop_conditions", l)} placeholder={t("contract.stopConditionsPlaceholder")} />
              </Field>
              <Field label={t("contract.constraints")}>
                <LinesBox value={c.constraints} onLines={(l) => setC("constraints", l)} placeholder={t("contract.constraintsPlaceholder")} />
              </Field>
            </div>

            <Show when={notes().length > 0}>
              <section
                class="before-start-notes"
                aria-label={t("contract.beforeStartTitle")}
                style={{
                  "margin-top": "var(--sp-4)",
                  padding: "10px 12px",
                  border: "1px solid var(--border-subtle)",
                  "border-radius": "var(--radius-s, 6px)",
                }}
              >
                <div class="field-label">{t("contract.beforeStartTitle")}</div>
                <ul class="meta t2" style={{ margin: "4px 0 0", "padding-left": "18px", display: "grid", gap: "4px" }}>
                  <For each={notes()}>{(note) => <li>{note}</li>}</For>
                </ul>
              </section>
            </Show>

            <div class="editor-foot">
              <Button variant="ghost" onClick={back}>{t("common.cancel")}</Button>
              <span class="reason" role={footerError() ? "alert" : undefined}>{footerError()}</span>
              <Show when={canRetry()}>
                <Button size="s" variant="ghost" busy={busy()} onClick={() => void save(true)}>{t("contract.retry")}</Button>
              </Show>
              <Show
                when={props.amendId}
                fallback={
                  <>
                    <Button busy={busy()} onClick={() => save(false)}>{t("contract.saveDraft")}</Button>
                    <Button variant="primary" busy={busy()} onClick={() => save(true)} kbd="mod+enter">{t("contract.ratifyStart")}</Button>
                  </>
                }
              >
                <Button variant="primary" busy={busy()} onClick={() => save(true)} kbd="mod+enter">{t("contract.ratifyAmend")}</Button>
              </Show>
            </div>
          </div>

          <aside class="editor-side">
            <div class="editor-block">
              <ClauseHead n={4} title={t("contract.engineBlock")} />
              {/* Folded to one line of what is set, the security-relevant settings (sandbox, network, autonomy) among them:
                  a new goal rarely changes these, and the line still says them, with every setting that is not the default
                  (a thinking level, an escalation model, ports on this Mac, an open loopback): an amendment folds nothing away. */}
              <details class="clause-fold" open={!!props.amendId}>
                <summary class="clause-summary">
                  <Icon name="chevron-right" size={10} />
                  {/* Each setting whole; in the side column's width they wrap as settings, under the first. */}
                  <span class="clause-summary-items">
                    <span>{engineLabel(engine())}</span>
                    <Show when={c.model}>
                      <span class="mono">{c.model}</span>
                    </Show>
                    <span>{sandbox()}</span>
                    <Show when={engine() !== "claude-code" && c.thinking && c.thinking !== (state.settings?.default_thinking ?? "")}>
                      <span>
                        {t("contract.thinking")} {thinkingOptions().find((o) => o.value === c.thinking)?.label ?? c.thinking}
                      </span>
                    </Show>
                    <Show when={c.escalation_model}>
                      <span>
                        {t("contract.escalatesTo")} <span class="mono">{c.escalation_model}</span>
                      </span>
                    </Show>
                    <span>{t(c.network ? "goal.networkOn" : "goal.networkOff")}</span>
                    <Show when={!c.network && c.ports?.length}>
                      <span>
                        {t("contract.portsShort")} <span class="mono">{c.ports!.join(", ")}</span>
                      </span>
                    </Show>
                    <Show when={!c.network && c.loopback_open}>
                      <span>{t("contract.loopbackShort")}</span>
                    </Show>
                    <span>
                      {t("contract.autonomy")} {t(`contract.${c.autonomy}`)}
                    </span>
                  </span>
                </summary>
                <Field label={t("chrome.engine")} hint={t(`trust.${engineTrustTier(engine())}`)}>
                  <Select value={c.engine} options={[{ value: "", label: t("contract.engineDefault", { engine: engineLabel(effectiveEngine("", state.settings?.engine)) }) }, ...engineOptions()]} onChange={(v) => (setC("engine", v), setC("model", ""), setC("escalation_model", ""))} />
                </Field>
                <Field label={t("contract.model")}>
                  <Suspense fallback={<Select value={c.model} options={modelOptions.base()} onChange={(v) => setC("model", v)} />}>
                    <Select value={c.model} options={modelOptions()} onChange={(v) => setC("model", v)} />
                  </Suspense>
                </Field>
                <Show when={engine() !== "claude-code"}>
                  <Field label={t("contract.thinking")}><Select value={c.thinking} options={thinkingOptions()} onChange={(v) => setC("thinking", v)} /></Field>
                </Show>
                <Field label={t("settings.escalationModel")}>
                  <Suspense fallback={<Select value={c.escalation_model ?? ""} options={[{ value: "", label: t("settings.escalationOff") }]} onChange={(v) => setC("escalation_model", v)} />}>
                    <Select value={c.escalation_model ?? ""} options={escOptions()} onChange={(v) => setC("escalation_model", v)} />
                  </Suspense>
                </Field>
                <Show when={c.escalation_model}>
                  <Field label={t("contract.escalateAfter")} unit={t("contract.times")}>
                    <input class="num" type="number" min="1" max="10" value={c.escalation_after_reworks ?? 2} onInput={(e) => setC("escalation_after_reworks", Number(e.currentTarget.value) || 1)} />
                  </Field>
                </Show>
                {/* Stated, not chosen: no run reads `sandbox_tier`, so a contract stored with the old MicroVM tier
                    reads as what it runs under too. */}
                <div class="field">
                  <span class="field-label">{t("settings.sandboxBackend")}</span>
                  <span>{sandbox()}</span>
                  <Show when={state.desk.env}><span class="field-hint">{t(hasIssue(state.desk.env, "no_sandbox") ? "envIssue.no_sandbox" : "settings.sandboxBackendHint")}</span></Show>
                </div>
                <Toggle checked={c.network} onChange={(v) => setC("network", v)} label={t("contract.network")} hint={t("contract.networkHint")} />
                <Show when={!c.network}>
                  <Field label={t("contract.ports")}>
                    <input class="mono" inputmode="numeric" placeholder={t("common.eg", { x: "5432, 6379" })} value={(c.ports ?? []).join(", ")} onChange={(e) => setC("ports", parsePorts(e.currentTarget.value))} />
                  </Field>
                  <Toggle checked={c.loopback_open ?? false} onChange={(v) => setC("loopback_open", v)} label={t("contract.loopbackOpen")} hint={t("contract.loopbackOpenHint")} />
                </Show>
                <div class="field">
                  <span class="field-label">{t("contract.autonomy")}</span>
                  <div class="autonomy-choices" role="radiogroup" aria-label={t("contract.autonomy")}>
                    <For each={["cautious", "standard", "autonomous"] as const}>
                      {(v) => (
                        <label class="radio" title={t(`contract.${v}Desc`)}>
                          <input type="radio" name="autonomy" checked={c.autonomy === v} onChange={() => setC("autonomy", v)} />
                          <b>{t(`contract.${v}`)}</b>
                          <span class="radio-desc">{t(`contract.${v}Desc`)}</span>
                        </label>
                      )}
                    </For>
                  </div>
                  <p class="field-hint autonomy-current">{t(`contract.${c.autonomy}Desc`)}</p>
                  <p class="field-hint">{t("contract.oneWayNote")}</p>
                </div>
              </details>
            </div>

            <div class="editor-block">
              <ClauseHead n={5} title={t("contract.budgetBlock")} />
              <div class="editor-grid2">
                <Field label={t("contract.softCap")} error={issueFor("budget")} unit="$" unitLeft><input class="num" type="number" step="0.5" min="0" value={c.budget.soft_usd} onInput={(e) => setC("budget", "soft_usd", Number(e.currentTarget.value))} /></Field>
                <Field label={t("contract.hardCap")} unit="$" unitLeft><input class="num" type="number" step="0.5" min="0" value={c.budget.hard_usd} onInput={(e) => setC("budget", "hard_usd", Number(e.currentTarget.value))} /></Field>
                <Field label={t("contract.wallClock")} unit={t("contract.minutes")}><input class="num" type="number" min="1" value={c.budget.wall_minutes} onInput={(e) => setC("budget", "wall_minutes", Number(e.currentTarget.value) || 1)} /></Field>
                <Field label={t("contract.maxRework")} unit={t("contract.times")}><input class="num" type="number" min="0" max="10" value={c.max_rework} onInput={(e) => setC("max_rework", Number(e.currentTarget.value) || 0)} /></Field>
              </div>
              <div class="field">
                <span class="field-label">{t("contract.dependsOn")}</span>
                <Show when={projectGoals().length > 0} fallback={<span class="meta t4">{t("contract.noneActive")}</span>}>
                  <div class="dep-pick-list">
                    <For each={projectGoals()}>
                      {(g) => (
                        <button type="button" class="dep-pick-btn" classList={{ active: (c.depends_on ?? []).includes(g.id) }} aria-pressed={(c.depends_on ?? []).includes(g.id)} onClick={() => toggleDep(g.id)} title={g.title}>
                          <LifecycleGlyph goal={g} size={9} />
                          <span class="mono">{g.id}</span>
                          <span class="ellipsis" style={{ "max-width": "120px" }}>{g.title}</span>
                        </button>
                      )}
                    </For>
                  </div>
                </Show>
                <Show when={issueFor("depends_on")}>{(err) => <p class="field-error" role="alert">{err()}</p>}</Show>
              </div>
            </div>
          </aside>
        </div>
      </Show>
    </Show>
  );
}
