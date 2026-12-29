/** Human-Approved Synthetic Holdout Drafts (lazy-loaded out of ContractEditor). Strictly Claim until human ratifies. */
import { For, Show, createEffect, createSignal, on, onCleanup, untrack } from "solid-js";

import { Icon } from "../../components/Glyph";
import { Button, IconButton, Loading } from "../../components/ui";
import { api, errorText } from "../../data/api";
import { useLatestLoad } from "../../lib/async";
import { t } from "../../lib/i18n";
import { toast } from "../../data/store";
import type { HoldoutDraft } from "../../gen/HoldoutDraft";

export function HoldoutDrafts(props: { projectId: string; intent: string; onClose: () => void }) {
  const [drafts, setDrafts] = createSignal<HoldoutDraft[]>([]);
  const [ratified, setRatified] = createSignal<Record<string, { filename: string; code: string }>>({});
  const [busy, setBusy] = createSignal<string | null>(null);
  let projectEpoch = 0;
  let alive = true;
  onCleanup(() => {
    alive = false;
    projectEpoch += 1;
  });

  // Only what the supervisor proposed: on failure, no stand-in draft a click could ratify into the held-out tests.
  // What to say when there is no draft: why (the error), or that none came back.
  const [none, setNone] = createSignal<string | null>(null);
  const loader = useLatestLoad(
    () => api.generateHoldoutDrafts(props.projectId, untrack(() => props.intent)),
    {
      onStart: () => setNone(null),
      onSuccess: (res) => {
        setDrafts(res ?? []);
        setNone(res?.length ? null : t("contract.holdoutNone"));
      },
      onError: (e) => {
        setDrafts([]);
        setNone(errorText(e));
      },
    },
  );
  createEffect(
    on(
      () => props.projectId,
      () => {
        projectEpoch += 1;
        setDrafts([]);
        setRatified({});
        setBusy(null);
        setNone(null);
        void loader.load();
      },
    ),
  );

  const patch = (id: string, p: Partial<HoldoutDraft>) => setDrafts((l) => l.map((d) => (d.id === id ? { ...d, ...p } : d)));
  const ratify = async (d: HoldoutDraft) => {
    const pid = props.projectId;
    const epoch = projectEpoch;
    setBusy(d.id);
    try {
      const out = await api.ratifyHoldoutDraft(pid, d.filename, d.code);
      if (!alive || epoch !== projectEpoch) return;
      setRatified((m) => ({ ...m, [d.id]: { filename: d.filename, code: d.code } }));
      toast("success", t("contract.holdoutRatified", { file: out || d.filename }));
    } catch (e) {
      if (!alive || epoch !== projectEpoch) return;
      toast("error", errorText(e));
    } finally {
      if (alive && epoch === projectEpoch) setBusy(null);
    }
  };

  return (
    <div class="holdout-panel" role="region" aria-label={t("contract.synthHoldout")}>
      <div class="row">
        <span class="unit-claim-tag">{t("contract.holdoutDraftTag")}</span>
        <span class="grow" />
        <Button size="s" variant="ghost" busy={loader.loading()} onClick={() => void loader.load()}>{t("contract.regenerate")}</Button>
        <IconButton type="button" icon="cross" size={24} label={t("common.close")} onClick={props.onClose} />
      </div>
      <Show when={loader.loading()}>
        <Loading text={t("contract.holdoutLoading")} />
      </Show>
      <Show when={!loader.loading() && none()}>{(why) => <span class="meta t3">{why()}</span>}</Show>
      <For each={drafts()}>
        {(d) => {
          const ok = () => {
            const r = ratified()[d.id];
            return r !== undefined && r.filename === d.filename && r.code === d.code;
          };
          return (
            <div class="holdout-draft" classList={{ ratified: ok() }}>
              <div class="row" style={{ gap: "8px" }}>
                <input class="mono grow" aria-label={t("contract.holdoutFilename")} value={d.filename} disabled={ok()} onInput={(e) => patch(d.id, { filename: e.currentTarget.value })} />
                <Show when={!ok()} fallback={<span class="human-stamp meta"><Icon name="check" size={10} />{t("contract.holdoutRatifiedStamp")}</span>}>
                  <Button size="s" variant="primary" busy={busy() === d.id} onClick={() => void ratify(d)}>{t("contract.holdoutRatify")}</Button>
                  <IconButton type="button" icon="cross" size={24} label={t("common.remove")} onClick={() => setDrafts((l) => l.filter((x) => x.id !== d.id))} />
                </Show>
              </div>
              <span class="meta t3">{d.rationale}</span>
              <textarea class="holdout-code" rows={3} spellcheck={false} disabled={ok()} aria-label={d.filename} value={d.code} onInput={(e) => patch(d.id, { code: e.currentTarget.value })} />
            </div>
          );
        }}
      </For>
    </div>
  );
}
