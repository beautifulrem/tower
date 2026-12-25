/** Title bar (breadcrumb and gauges) and toasts. The command palette is `Palette.tsx`, loaded on first open. */
import { For, Show, createSignal, onCleanup } from "solid-js";

import { duration } from "../lib/format";
import { t } from "../lib/i18n";
import { openPalette } from "../lib/layers";
import { back, canGoBack, go, route } from "../lib/nav";
import { popupActions } from "../lib/native";
import { dismissToast, goalList, livenessOf, patchSettings, quietNow, state } from "../data/store";
import { heartbeatState } from "../lib/labels";
import { Icon, NoticeMark } from "./Glyph";
import { TelemetryStrip } from "./TelemetryStrip";
import { IconButton } from "./ui";

const HOUR = 3_600_000;

/** Quiet hours: one hour, until tomorrow 9:00, or off. Shared by the gauge menu and Settings. */
export async function pickQuiet() {
  const tomorrow9 = () => {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    d.setHours(9, 0, 0, 0);
    return d.getTime();
  };
  await popupActions([
    { label: t("quiet.forHour"), run: () => void patchSettings({ quiet_until: Date.now() + HOUR }) },
    { label: t("quiet.untilTomorrow"), run: () => void patchSettings({ quiet_until: tomorrow9() }) },
    { label: t("quiet.off"), run: () => void patchSettings({ quiet_until: null }), separatorBefore: true, enabled: quietNow() },
  ]);
}

/**
 * Engine heartbeat: how long since any running goal's event stream moved
 * (trace entries, streamed text, the summary). The title bar ticks once a
 * second only while something runs. A tool call still in flight is "a tool
 * running for 3m", never silence; silence past two minutes wears the
 * uncoloured hint mark in the reading's ink — worth a look, not a failure — so
 * it is not a second red × beside the error count.
 */
export function Heartbeat(props: { running: number }) {
  const [now, setNow] = createSignal(Date.now());
  const timer = window.setInterval(() => props.running > 0 && setNow(Date.now()), 1000);
  onCleanup(() => clearInterval(timer));
  const live = () => goalList().filter((g) => g.state === "running").map(livenessOf);
  const last = () => Math.max(0, ...live().map((l) => l.at));
  const tool = () => live().map((l) => l.tool).filter((x) => x !== null).sort((a, b) => a!.since - b!.since)[0] ?? null;
  const since = () => Math.max(0, now() - last());
  const hb = () => heartbeatState(since(), tool() !== null);
  const text = () => {
    // The reading's own units: seconds under a minute, minutes from 60 s ("silent for 1m", never "61s").
    const d = duration(since(), false);
    switch (hb()) {
      case "fine":
        return t("chrome.heartbeat", { n: Math.round(since() / 1000) });
      case "busy":
        return t("chrome.toolRunning", { tool: tool()!.name, d: duration(now() - tool()!.since, false) });
      default:
        return t("chrome.silentFor", { d });
    }
  };
  return (
    <Show when={props.running > 0 && last() > 0}>
      <span class="gauge num" classList={{ "gauge-stale": hb() === "quiet" || hb() === "silent", "gauge-busy": hb() === "busy" }} title={t("chrome.heartbeatTitle")}>
        <Show when={hb() === "silent"}>
          <NoticeMark />
        </Show>
        {text()}
      </span>
    </Show>
  );
}

/**
 * Left: where you are. On a goal that is the breadcrumb `project › G-0003`
 * (the title belongs to the H1 below); elsewhere the page name. Right: the
 * gauge cluster — errors, runs, heartbeat, spend, quiet, engine — in one strip.
 */
export function TitleBar(props: { title: string }) {
  const crumbs = () => {
    const r = route();
    if (r.name !== "goal") return null;
    const g = state.goals[r.id];
    return { project: g?.project_name ?? "", id: r.id };
  };
  return (
    <header class="titlebar" data-tauri-drag-region>
      <Show when={canGoBack()}>
        <IconButton icon="chevron-left" label={t("common.back")} onClick={back} />
      </Show>
      <Show when={crumbs()} fallback={<h1 class="titlebar-title ellipsis" data-tauri-drag-region>{props.title}</h1>}>
        {(c) => (
          <nav class="titlebar-crumbs" data-tauri-drag-region aria-label={t("chrome.breadcrumb")}>
            <span class="ellipsis">{c().project}</span>
            <Icon name="chevron-right" size={10} />
            <span class="code-val t2">{c().id}</span>
          </nav>
        )}
      </Show>
      <span class="grow" data-tauri-drag-region />
      <TelemetryStrip />
      <IconButton icon="search" size={26} label={`${t("chrome.search")} ⌘K`} onClick={() => openPalette("mouse")} />
    </header>
  );
}

export function Toasts() {
  const run = (id: number, fn: () => void) => {
    dismissToast(id);
    fn();
  };
  return (
    <div class="toasts">
      <For each={state.toasts}>
        {(toast) => (
          <div class={`toast toast-${toast.level}`} classList={{ leaving: !!toast.leaving }} role={toast.level === "error" ? "alert" : "status"}>
            <Show when={toast.level === "success"}>
              <Icon name="check" size={10} />
            </Show>
            <span class="toast-text">{toast.text}</span>
            <Show when={toast.action}>
              {(a) => (
                <button class="toast-action" onClick={() => run(toast.id, a().run)}>
                  {a().label}
                </button>
              )}
            </Show>
            <Show when={!toast.action && toast.goalId}>
              {(id) => (
                <button class="toast-action" onClick={() => run(toast.id, () => go({ name: "goal", id: id() }))}>
                  {t("common.open")}
                </button>
              )}
            </Show>
            <IconButton icon="cross" size={22} label={t("common.dismiss")} onClick={() => dismissToast(toast.id)} />
          </div>
        )}
      </For>
    </div>
  );
}
