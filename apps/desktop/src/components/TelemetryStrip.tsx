/**
 * Title bar instrument strip (docs/19 §19.2):
 * Borderless Airbus/Linear lights-out readings — blocking Needs-You count,
 * the running mark (its arc turning), heartbeat, spend, sandbox posture (framed only on warning),
 * quiet hours, remote phone posture, and active engine.
 */
import { createMemo, Show } from "solid-js";

import { clock } from "../lib/format";
import { t } from "../lib/i18n";
import { engineLabel, hasIssue, isBlocking, moving, spent } from "../lib/labels";
import { openActivity } from "../lib/layers";
import { go } from "../lib/nav";
import { now } from "../data/clock";
import { goalList, quietNow, quietUntil, state } from "../data/store";
import { Heartbeat, pickQuiet } from "./Chrome";
import { DangerMark, Icon, NeedsYouMark, NoticeMark, Spinner } from "./Glyph";

export function TelemetryStrip() {
  const runningGoals = createMemo(() => goalList().filter((g) => g.state === "running"));
  const running = createMemo(() => runningGoals().length);
  // The gauge's arc turns while some running goal moves; when every one waits on you or has gone quiet it holds still.
  const moves = createMemo(() => runningGoals().some((g) => moving(g, now())));
  const total = createMemo(() => {
    let cost_usd = 0;
    let cost_unmeasured = false;
    for (const g of goalList()) {
      cost_usd += g.cost_usd;
      if (g.cost_unmeasured) cost_unmeasured = true;
    }
    return spent({ cost_usd, cost_unmeasured });
  });
  const max = () => state.settings?.max_concurrent ?? 3;
  const blocking = () => state.inbox.filter(isBlocking).length;
  const engine = () => state.settings?.engine || "pi";
  const engineOk = () => {
    const e = engine();
    if (e === "claude-code") return !hasIssue(state.env, "claude_missing");
    if (e === "pi") return !!state.env?.pi_version;
    return state.engines.find((d) => d.id === e)?.available ?? true;
  };
  const noSandbox = () => hasIssue(state.env, "no_sandbox");
  const sandboxWarn = () => noSandbox() || (state.sandboxPosture?.warnings.length ?? 0) > 0;
  const sandboxLabel = () => {
    const raw = state.sandboxPosture?.backend_name;
    if (raw) return raw.replace(/^macOS\s+Seatbelt\s*\(S2\)$/i, "Seatbelt S2");
    return noSandbox() ? t("chrome.sandboxOff") : t("chrome.sandboxOn");
  };
  const engineMeta = () => {
    const e = engine();
    if (e === "claude-code") {
      const cmd = state.settings?.claude_acp_command || "claude-agent-acp";
      return { title: `${t("chrome.engine")}: Claude Code, ${cmd}`, label: "Claude Code" };
    }
    if (e === "pi") {
      const v = state.env?.pi_version ?? "";
      return { title: `${t("chrome.engine")}: Pi ${v}, ${state.env?.pi_path ?? ""}`, label: "Pi" };
    }
    const lbl = engineLabel(e);
    return { title: `${t("chrome.engine")}: ${lbl}`, label: lbl };
  };

  return (
    <div class="titlebar-gauges num" data-tauri-drag-region>
      <Show when={state.unseenActivity > 0}>
        <button
          class="gauge gauge-errors link-plain"
          onClick={() => openActivity()}
          aria-label={t("chrome.unseenErrors", { n: state.unseenActivity })}
          title={t("chrome.unseenErrors", { n: state.unseenActivity })}
        >
          <DangerMark />
          {t("chrome.errorsShort", { n: state.unseenActivity })}
        </button>
      </Show>
      <Show when={blocking() > 0}>
        <button class="tel-blocking" onClick={() => go({ name: "inbox" })} title={t("chrome.openInbox")}>
          {/* Said in words: the count is what is in Needs you, not every amber ! on the board (a pass that doesn't count wears one too). */}
          <NeedsYouMark />
          <span>{t("chrome.needYou", { n: blocking() })}</span>
        </button>
      </Show>
      <Show when={running() > 0}>
        <span class="gauge gauge-active" title={t("chrome.running", { n: running(), max: max() })}>
          <Spinner class="gauge-runs" size={12} still={!moves()} />
          {t("chrome.runningShort", { n: running(), max: max() })}
        </span>
      </Show>
      <Heartbeat running={running()} />
      <span class="gauge" title={t("chrome.spent", { usd: total() })}>{total()}</span>
      <button
        class="gauge gauge-sandbox link-plain"
        classList={{ warn: sandboxWarn() }}
        onClick={() => go({ name: "operations" })}
        title={t("chrome.sandboxTitle")}
      >
        {/* S0 is a real risk but no decision of yours (docs/12 §12.6.6): ink words and the uncoloured hint mark. The amber
            ! is for the S0 grant card, the one place it asks you (review 15). */}
        <Show when={sandboxWarn()}>
          <NoticeMark />
        </Show>
        <span>{sandboxLabel()}</span>
      </button>
      <button
        class="gauge gauge-quiet link-plain"
        onClick={() => void pickQuiet()}
        aria-haspopup="menu"
        aria-label={quietNow() ? t("quiet.until", { time: clock(quietUntil()!) }) : t("quiet.menuTitle")}
        title={quietNow() ? t("quiet.until", { time: clock(quietUntil()!) }) : t("quiet.hint")}
      >
        <Icon name="bell" size={12} />
        <Show when={quietNow()}>{t("quiet.until", { time: clock(quietUntil()!) })}</Show>
      </button>
      <Show when={state.remoteProblem}>
        {(p) => (
          <button class="gauge gauge-down gauge-phone link-plain" onClick={() => go({ name: "settings" })} title={p()}>
            <NeedsYouMark />
            {t("chrome.phoneOff")}
          </button>
        )}
      </Show>
      <Show when={state.settings?.remote_enabled && !state.remoteProblem}>
        <button class="gauge gauge-phone-ok link-plain" onClick={() => go({ name: "settings" })} title={t("chrome.phoneOn")} aria-label={t("chrome.phoneOn")}>
          <Icon name="network" size={12} />
        </button>
      </Show>
      <Show
        when={engineOk()}
        fallback={
          <button class="gauge gauge-down link-plain" onClick={() => go({ name: "settings" })}>
            <DangerMark />
            {engine() === "claude-code" ? t("chrome.claudeNotReady") : t("chrome.piNotReady")}
          </button>
        }
      >
        {/* The engine's name alone: a grey dot before it said nothing (review 16); a problem is the red × above. */}
        <span class="gauge gauge-engine" title={engineMeta().title}>
          <span>{engineMeta().label}</span>
        </span>
      </Show>
    </div>
  );
}
