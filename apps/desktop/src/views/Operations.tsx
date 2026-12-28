/**
 * Operations console (docs/18 P1.3, P2.2, P2.3, docs/19 §19.5):
 * Single-layer Scheduled Goals, tabular Merge Queue, and Storage & Sandbox ledger.
 */
import { For, Show, createMemo, createResource, createSignal } from "solid-js";

import { ALL, DataTable, MeterCell, ProjectFilter, SecHead, SmBtn, inPlace } from "../components/Console";
import { Icon, LifecycleGlyph, NoticeMark } from "../components/Glyph";
import { Field, Select, Toggle, settled } from "../components/ui";
import type { Contract } from "../gen/Contract";
import type { ContractIssue } from "../gen/ContractIssue";
import type { MergeQueueEntry } from "../gen/MergeQueueEntry";
import type { ScheduledGoal } from "../gen/ScheduledGoal";
import type { StorageInventory } from "../gen/StorageInventory";
import { api } from "../lib/api";
import { notEvidence } from "../lib/discounted";
import { bytes, dayClock } from "../lib/format";
import { cronPreview, cronWords } from "../lib/cron";
import { t } from "../lib/i18n";
import { stateLabel, statusWord } from "../lib/labels";
import { ask, toldFirst } from "../lib/native";
import { go } from "../lib/nav";
import { act, goalList, refreshConsoleMeta, state, toast } from "../lib/store";
import { blankContract } from "./ContractEditor";

const ZERO_P = { verified: 0, observed: 0, machine: 0, human: 0, human_done: 0 };

export function Operations() {
  const [schedules, { refetch: rfSched }] = createResource(() => api.scheduledGoals(), { storage: inPlace() });
  const [mqProj, setMqProj] = createSignal(ALL);
  const [queue, { refetch: rfQueue }] = createResource(mqProj, (p) => api.mergeQueue(p === ALL ? null : p), { storage: inPlace("goal_id") });
  const [storage, { refetch: rfStore }] = createResource(() => api.storageInventory(), { storage: inPlace("goal_id") });

  const [newProj, setNewProj] = createSignal(state.projects[0]?.id ?? "");
  const [newTitle, setNewTitle] = createSignal("");
  const [newCron, setNewCron] = createSignal("0 2 * * 1-5");
  const [busy, setBusy] = createSignal(false);

  const [editingId, setEditingId] = createSignal<string | null>(null);
  const [editTitle, setEditTitle] = createSignal("");
  const [editCron, setEditCron] = createSignal("");
  const [editStrict, setEditStrict] = createSignal(true);
  const [editContract, setEditContract] = createSignal<Contract | null>(null);
  const [editIssues, setEditIssues] = createSignal<ContractIssue[]>([]);
  const [editBusy, setEditBusy] = createSignal(false);
  let valSeq = 0;

  // A failed read shows as a failure with Retry in its section, not as an empty list.
  const schedList = () => settled(schedules) ?? [];
  const mqList = () => settled(queue) ?? [];
  const inv = (): StorageInventory => settled(storage) ?? { total_bytes: 0, reclaimable_bytes: 0, goals: [] };
  const projName = (id: string) => state.projects.find((p) => p.id === id)?.name ?? id;
  const run = async (fn: () => Promise<unknown>, rf: () => unknown, msg?: string) => {
    if ((await act(fn, msg)) !== undefined) (void rf(), void refreshConsoleMeta());
  };
  // A schedule's Run and Delete: one at a time per row, so a second press can't start a goal twice.
  const [rowBusy, setRowBusy] = createSignal<string[]>([]);
  const once = async (id: string, fn: () => Promise<unknown>) => {
    if (rowBusy().includes(id)) return;
    setRowBusy((b) => [...b, id]);
    await fn().finally(() => setRowBusy((b) => b.filter((x) => x !== id)));
  };
  // A Run now that fails may still have made a draft (one that would not start): the row's last run moved either way.
  const runNow = async (id: string) => {
    await act(() => api.runScheduledGoalNow(id), t("ops.runNow"));
    void rfSched();
    void refreshConsoleMeta();
  };
  const remove = (s: ScheduledGoal) =>
    once(s.id, async () => {
      if (await ask(t("ops.deleteConfirm", { title: s.title }), { ok: t("ops.deleteSchedule"), cancel: t("common.cancel"), kind: "warning" })) {
        if (editingId() === s.id) setEditingId(null);
        await run(() => api.deleteScheduledGoal(s.id), rfSched);
      }
    });

  const acceptedNotQueued = createMemo(() => {
    const q = new Set(mqList().map((e) => e.goal_id));
    const proj = mqProj();
    return goalList().filter((g) => g.state === "accepted" && !q.has(g.id) && (proj === ALL || g.project_id === proj));
  });

  const newCronPreview = createMemo(() => cronPreview(newCron()));
  const editCronPreview = createMemo(() => cronPreview(editCron()));
  const editErrors = createMemo(() => editIssues().filter((i) => i.level === "error"));

  const validateDraft = async (contract: Contract) => {
    const seq = ++valSeq;
    const issues = await api.validateContract(contract).catch(() => [] as ContractIssue[]);
    if (seq === valSeq) setEditIssues(issues);
    return issues;
  };

  const patchContract = (fn: (c: Contract) => Contract) => {
    const cur = editContract();
    if (!cur) return;
    const next = fn(cur);
    setEditContract(next);
    void validateDraft(next);
  };

  const openEdit = (s: ScheduledGoal) => {
    if (editingId() === s.id) {
      setEditingId(null);
      return;
    }
    const clone = JSON.parse(JSON.stringify(s.contract_template)) as Contract;
    setEditingId(s.id);
    setEditTitle(s.title);
    setEditCron(s.cron_expr);
    setEditStrict(s.unattended_strict);
    setEditContract(clone);
    setEditIssues([]);
    void validateDraft(clone);
  };

  const addEditCriterion = () =>
    patchContract((c) => {
      let id = `C${c.criteria.length + 1}`;
      while (c.criteria.some((x) => x.id === id)) id = `C${Number(id.slice(1)) + 1}`;
      return { ...c, criteria: [...c.criteria, { id, title: "", kind: { type: "exec", command: "", timeout_secs: 600 } }] };
    });

  const saveEdit = async (e: Event, id: string) => {
    e.preventDefault();
    const contract = editContract(), title = editTitle().trim(), cron = editCron().trim();
    if (!contract || !title || !cron || editCronPreview()?.kind === "invalid" || editBusy()) return;
    setEditBusy(true);
    try {
      const issues = await validateDraft(contract);
      if (issues.some((i) => i.level === "error")) return;
      const ok = await act(
        () => api.updateScheduledGoal(id, { title, cron_expr: cron, contract_template: contract, unattended_strict: editStrict() }),
        t("ops.scheduleSaved"),
      );
      if (ok) (setEditingId(null), void rfSched(), void refreshConsoleMeta());
    } finally {
      setEditBusy(false);
    }
  };

  const addSchedule = async (e: Event) => {
    e.preventDefault();
    const pid = newProj() || state.projects[0]?.id, title = newTitle().trim(), cron = newCron().trim();
    if (!pid || !title || !cron || newCronPreview()?.kind === "invalid") return;
    setBusy(true);
    const ok = await act(() => api.createScheduledGoal({ project_id: pid, title, cron_expr: cron, contract_template: blankContract(title, state.projects.find((p) => p.id === pid)?.test_command ?? null) as Contract, enabled: true, unattended_strict: true }), t("ops.addSchedule"));
    setBusy(false);
    if (ok) (setNewTitle(""), void rfSched(), void refreshConsoleMeta());
  };

  const checkConflicts = async () => {
    const pid = mqProj() === ALL ? null : mqProj();
    const res = await act(() => api.checkMergeQueue(pid));
    if (!res) return;
    void rfQueue();
    void refreshConsoleMeta();
    if (res.errors.length > 0) {
      const detail = res.errors.map((e) => `${e.project_name}: ${e.error}`).join("; ");
      toast(
        res.checked_projects > 0 ? "warning" : "error",
        res.checked_projects > 0
          ? t("ops.checkPartial", { ok: res.checked_projects, failed: res.errors.length, detail })
          : t("ops.checkFailed", { failed: res.errors.length, detail }),
      );
    } else if (res.checked_projects === 0) {
      toast("info", t("ops.checkNone"));
    } else if (pid === null) {
      toast("success", t("ops.checkedProjects", { n: res.checked_projects }));
    } else {
      toast("success", t("chrome.checked"));
    }
  };

  const moveQueue = (entry: MergeQueueEntry, dir: -1 | 1) => {
    const ids = mqList().filter((x) => x.project_id === entry.project_id).map((x) => x.goal_id);
    const i = ids.indexOf(entry.goal_id), j = i + dir;
    if (i < 0 || j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    void run(() => api.reorderMergeQueue(entry.project_id, ids), rfQueue);
  };

  const cleanGoals = async (ids: string[]) => {
    if (ids.length && (await ask(t("ops.reclaimConfirm", { n: ids.length }), { title: t("ops.storageTitle"), ok: t("ops.clean"), cancel: t("common.cancel"), kind: "warning" }))) {
      await run(() => api.reclaimStorage(ids), rfStore);
    }
  };

  // The only copy of work you have not accepted: "Clean all" leaves it, and alone it goes once you were told.
  const cleanUnaccepted = (id: string) => run(() => toldFirst((u) => api.removeWorkspace(id, u), { ok: t("ops.clean"), cancel: t("common.cancel") }), rfStore);

  // Each bar is the goal's share of everything Tower keeps, so two equal goals are two half bars, not two full ones.
  const maxBytes = createMemo(() => Math.max(1, inv().total_bytes));
  const reclaimIds = createMemo(() => inv().goals.filter((g) => g.reclaimable).map((g) => g.goal_id));

  return (
    <div class="console-page ops-page">
      <div class="ops-grid">
        <section class="console-sec">
          <SecHead
            title={t("ops.schedulesTitle")}
            meta={
              <>
                <span class="meta num t2">{schedList().filter((s) => s.enabled).length}</span>
                <span class="meta t3">{t("ops.schedulesNote")}</span>
                <span class="meta t3">{t("ops.cronUtc")}</span>
              </>
            }
          />
          <Show when={state.projects.length > 0}>
            <form class="schedule-form" onSubmit={(e) => void addSchedule(e)}>
              <Select label={t("contract.project")} value={newProj() || state.projects[0]?.id || ""} options={state.projects.map((p) => ({ value: p.id, label: p.name }))} onChange={setNewProj} />
              <input aria-label={t("ops.schedulesTitle")} placeholder={t("ops.schedulePlaceholder")} value={newTitle()} onInput={(e) => setNewTitle(e.currentTarget.value)} />
              <input class="mono" aria-label={t("ops.cronUtc")} placeholder="0 2 * * 1-5" value={newCron()} onInput={(e) => setNewCron(e.currentTarget.value)} />
              <SmBtn type="submit" variant="primary" disabled={busy() || !newTitle().trim() || !newCron().trim() || newCronPreview()?.kind === "invalid"}>{t("ops.addSchedule")}</SmBtn>
              <Show when={newCronPreview()}>
                {(p) => (
                  <span class="cron-preview meta" classList={{ "field-error": p().kind === "invalid", t2: p().kind === "words", t3: p().kind === "custom" }}>
                    {p().text}
                  </span>
                )}
              </Show>
            </form>
          </Show>
          <DataTable
            headers={[[t("ops.schedulesTitle")], [t("ops.colWhen")], [t("ops.colPosture")], [t("ops.colNextRun")], ["", true]]}
            empty={t("ops.schedulesEmpty")}
            items={schedList()}
            error={schedules.error}
            onRetry={rfSched}
            row={(s) => (
              <>
                <tr>
                  <td>
                    <div class="row row-g6">
                      <span class="t1">{s.title}</span>
                      <span class="meta t3" hidden={state.projects.length <= 1}>{projName(s.project_id)}</span>
                    </div>
                  </td>
                  <td class="ops-when">
                    {/* The words for a common shape, and always the expression as written (it is what you type and edit). */}
                    <Show when={cronWords(s.cron_expr)}>{(w) => <><span class="t1">{w()}</span>{" "}</>}</Show>
                    <code class="code-val" classList={{ t3: !!cronWords(s.cron_expr) }}>{s.cron_expr}</code>
                  </td>
                  <td class="meta t2">{t(s.unattended_strict ? "ops.unattendedStrict" : "contract.standard")}</td>
                  <td class="meta t2">
                    {s.next_run_at ? dayClock(s.next_run_at) : "—"}
                    <button type="button" class="link-quiet code-val ml-8" hidden={!s.last_goal_id} onClick={() => s.last_goal_id && go({ name: "goal", id: s.last_goal_id })}>{s.last_goal_id}</button>
                  </td>
                  <td class="col-r">
                    <div class="row row-end">
                      <Toggle checked={s.enabled} onChange={(v) => void run(() => api.toggleScheduledGoal(s.id, v), rfSched)} label={t(s.enabled ? "quiet.on" : "settings.escalationOff")} />
                      <SmBtn onClick={() => openEdit(s)}>{editingId() === s.id ? t("common.close") : t("common.edit")}</SmBtn>
                      <SmBtn disabled={rowBusy().includes(s.id)} onClick={() => void once(s.id, () => runNow(s.id))}>{t("ops.runNow")}</SmBtn>
                      <SmBtn disabled={rowBusy().includes(s.id)} onClick={() => void remove(s)}>{t("common.delete")}</SmBtn>
                    </div>
                  </td>
                </tr>
                <Show when={editingId() === s.id && editContract()}>
                  {(c) => (
                    <tr class="schedule-edit-row">
                      <td colSpan={5}>
                        <form class="schedule-edit-form" onSubmit={(e) => void saveEdit(e, s.id)}>
                          <div class="schedule-edit-grid">
                            <Field label={t("contract.title")}>
                              <input value={editTitle()} onInput={(e) => setEditTitle(e.currentTarget.value)} />
                            </Field>
                            <Field label={t("ops.cronUtc")} error={editCronPreview()?.kind === "invalid" ? editCronPreview()!.text : null}>
                              <input class="mono" value={editCron()} onInput={(e) => setEditCron(e.currentTarget.value)} />
                              <Show when={editCronPreview() && editCronPreview()!.kind !== "invalid"}>
                                <span class="field-hint">{editCronPreview()!.text}</span>
                              </Show>
                            </Field>
                          </div>
                          <Toggle checked={editStrict()} onChange={setEditStrict} label={t("ops.unattendedStrict")} hint={t("ops.unattendedStrictHint")} />
                          <Field label={t("contract.intent")} error={editIssues().find((i) => i.field === "intent" && i.level === "error")?.message ?? null}>
                            <textarea rows={2} value={c().intent} onInput={(e) => patchContract((x) => ({ ...x, intent: e.currentTarget.value }))} />
                          </Field>
                          <Field label={t("contract.doneWhen")}>
                            <input value={c().done_when} onInput={(e) => patchContract((x) => ({ ...x, done_when: e.currentTarget.value }))} />
                          </Field>
                          <div class="field">
                            <div class="row row-g6">
                              <span class="field-label">{t("contract.criteriaBlock")}</span>
                              <SmBtn onClick={addEditCriterion}>+ {t("contract.addCommand")}</SmBtn>
                            </div>
                            <For each={c().criteria}>
                              {(cr, i) => (
                                <div class="schedule-edit-crit">
                                  <span class="num meta t3">{cr.id}</span>
                                  <input aria-label={`${cr.id} ${t("contract.criterionTitle")}`} value={cr.title} placeholder={t("contract.criterionTitle")} onInput={(e) => patchContract((x) => ({ ...x, criteria: x.criteria.map((it, j) => (j === i() ? { ...it, title: e.currentTarget.value } : it)) }))} />
                                  <Show when={cr.kind.type === "exec"} fallback={<span class="meta t3">{cr.kind.type}</span>}>
                                    <input class="mono" aria-label={`${cr.id} ${t("contract.addCommand")}`} value={(cr.kind as { command: string }).command} placeholder={t("common.eg", { x: "pnpm test" })} onInput={(e) => patchContract((x) => ({ ...x, criteria: x.criteria.map((it, j) => (j === i() && it.kind.type === "exec" ? { ...it, kind: { ...it.kind, command: e.currentTarget.value } } : it)) }))} />
                                  </Show>
                                  <SmBtn onClick={() => patchContract((x) => ({ ...x, criteria: x.criteria.filter((_, j) => j !== i()) }))}>{t("common.remove")}</SmBtn>
                                </div>
                              )}
                            </For>
                            <For each={editErrors().filter((i) => i.field !== "intent")}>
                              {(err) => <p class="field-error">{err.message}</p>}
                            </For>
                          </div>
                          <div class="schedule-edit-foot">
                            <SmBtn onClick={() => setEditingId(null)}>{t("common.cancel")}</SmBtn>
                            <SmBtn type="submit" variant="primary" disabled={editBusy() || !editTitle().trim() || !editCron().trim() || editCronPreview()?.kind === "invalid" || editErrors().length > 0}>{t("common.save")}</SmBtn>
                          </div>
                        </form>
                      </td>
                    </tr>
                  )}
                </Show>
              </>
            )}
          />
        </section>

        <section class="console-sec">
          <SecHead title={t("ops.mergeQueueTitle")} meta={<span class="meta num t2">{mqList().length}</span>}>
            <ProjectFilter value={mqProj()} onChange={setMqProj} min={1} />
            <SmBtn onClick={() => void checkConflicts()}>
              {t("ops.checkConflicts")}
            </SmBtn>
          </SecHead>
          <div class="row meta row-wrap" hidden={!acceptedNotQueued().length}>
            <span class="t3">{t("ops.enqueueReady")}</span>
            <For each={acceptedNotQueued()}>{(g) => <SmBtn onClick={() => void run(() => api.enqueueMerge(g.id), rfQueue)}>+ {g.id}</SmBtn>}</For>
          </div>
          <DataTable
            headers={[["#"], [t("overview.colGoal")], [t("ops.colMerge")], ["", true]]}
            empty={t("ops.mergeQueueEmpty")}
            items={mqList()}
            error={queue.error}
            onRetry={rfQueue}
            row={(entry) => (
              <tr class="mq-row" classList={{ "mq-conflict": entry.status === "conflict", "mq-ready": entry.status === "ready" }}>
                <td class="mq-pos">#{entry.position}</td>
                <td>
                  <div class="col">
                    <div class="row">
                      <button type="button" class="link-quiet code-val t2" onClick={() => go({ name: "goal", id: entry.goal_id })}>{entry.goal_id}</button>
                      <span class="t1 ellipsis" title={entry.goal_title}>{entry.goal_title}</span>
                      <code class="code-val meta t3" hidden={!entry.branch} title={entry.branch ?? undefined}>{entry.branch}</code>
                    </div>
                    <div class="mq-conflicts meta t3" hidden={!entry.conflict_files.length}>
                      <code class="code-val t2">{entry.conflict_files.join(", ")}</code>
                    </div>
                  </div>
                </td>
                <td>
                  <span class="mq-status meta" classList={{ t1: entry.status === "conflict", t2: entry.status !== "conflict" }}>
                    {/* git's word on the merge, observed: ink and a cross, never the verifier's red (docs/12 §12.4.3, review 18). */}
                    {entry.status === "conflict" && <Icon name="cross" size={10} />}
                    <span>{t(`ops.mq_${entry.status}` as Parameters<typeof t>[0])}</span>
                  </span>
                  {/* Merging cleanly is git's word; whether the pass counts is the verifier's, said beside it. */}
                  <Show when={notEvidence(state.goals[entry.goal_id]) && state.goals[entry.goal_id]}>
                    {(g) => (
                      <span class="mq-status meta t1">
                        <LifecycleGlyph goal={g()} />
                        <span>{statusWord(g())}</span>
                      </span>
                    )}
                  </Show>
                </td>
                <td class="col-r">
                  <div class="row row-end">
                    <SmBtn label={t("ops.moveUp")} onClick={() => moveQueue(entry, -1)}><Icon name="arrow-up" size={10} /></SmBtn>
                    <SmBtn label={t("ops.moveDown")} onClick={() => moveQueue(entry, 1)}><Icon name="arrow-down" size={10} /></SmBtn>
                    <SmBtn variant="default" onClick={() => void run(() => api.reverifyMergeQueueEntry(entry.goal_id), rfQueue, t("goal.reverify"))}>{t("goal.reverify")}</SmBtn>
                    <SmBtn onClick={() => void run(() => api.removeFromMergeQueue(entry.goal_id), rfQueue)}>{t("common.remove")}</SmBtn>
                  </div>
                </td>
              </tr>
            )}
          />
        </section>

        <section class="console-sec">
          <SecHead
            title={t("ops.storageTitle")}
            meta={
              <>
                <span class="meta num t2">{bytes(inv().total_bytes)}</span>
                <span class="meta num t2" hidden={!inv().reclaimable_bytes}>{t("ops.reclaimable", { size: bytes(inv().reclaimable_bytes) })}</span>
                <span class="ops-posture-line meta-inline meta">
                  <span>{state.sandboxPosture?.backend_name ?? t("chrome.sandboxOn")}</span>
                  <For each={state.sandboxPosture?.warnings ?? []}>
                    {(w) => <span class="row row-g4 t1"><NoticeMark /><span>{w}</span></span>}
                  </For>
                </span>
              </>
            }
          >
            <SmBtn variant="default" hidden={!reclaimIds().length} onClick={() => void cleanGoals(reclaimIds())}>{t("ops.cleanAll", { size: bytes(inv().reclaimable_bytes) })}</SmBtn>
          </SecHead>
          <DataTable
            headers={[[t("overview.colGoal")], [t("ops.colWorkspace"), true], [t("ops.colVerify"), true], [t("ops.colCache"), true], [t("ops.colTotal"), true], ["", true]]}
            empty={t("ops.storageEmpty")}
            items={inv().goals}
            error={storage.error}
            onRetry={rfStore}
            row={(g) => (
              <tr>
                <td>
                  <div class="row">
                    <LifecycleGlyph goal={state.goals[g.goal_id] ?? { state: g.state, progress: ZERO_P, verified_pin: null }} />
                    <code class="code-val t2">{g.goal_id}</code>
                    <span class="ellipsis t1" title={g.title}>{g.title}</span>
                    <span class="meta t3">{state.goals[g.goal_id] ? statusWord(state.goals[g.goal_id]) : stateLabel(g.state)}</span>
                  </div>
                </td>
                <td class="col-r meta">{bytes(g.workspace_bytes)}</td>
                <td class="col-r meta">{bytes(g.verify_bytes)}</td>
                <td class="col-r meta">{bytes(g.cache_bytes)}</td>
                <td class="col-r"><MeterCell wrapCls="storage-bar-cell" label={bytes(g.total_bytes)} width={`${Math.round((g.total_bytes / maxBytes()) * 100)}%`} /></td>
                <td class="col-r">{g.reclaimable || g.unaccepted ? <SmBtn onClick={() => void (g.unaccepted ? cleanUnaccepted(g.goal_id) : cleanGoals([g.goal_id]))}>{t("ops.clean")}</SmBtn> : <span class="meta t3">{t("ops.protected")}</span>}</td>
              </tr>
            )}
          />
        </section>
      </div>
    </div>
  );
}
