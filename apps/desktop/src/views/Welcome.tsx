/**
 * First run, as a setup page rather than a pitch: the environment check
 * that says how to fix each problem, adding a repository, and under them
 * how a goal ends — Tower's own route of glyphs and a sample card, with the
 * one rule that matters (only the verifier turns anything green). One
 * column at a page's measure, like Settings.
 *
 * While a check is red, fixing it is the one primary action (copy its
 * command, or open Pi to log in; then check again); with everything in
 * order, adding a repository is. The demo is always one quiet click away.
 */
import { For, type JSX, Show, createResource, createSignal } from "solid-js";

import { DemoButton, demoMissing, openPiLogin, pickProject } from "../components/Demo";
import { GitIdentityForm } from "../components/GitIdentity";
import { DangerMark, Icon, LifecycleGlyph, NoticeMark, Seal } from "../components/Glyph";
import { Claim, CriteriaBar } from "../components/Honesty";
import { Button, Wordmark } from "../components/ui";
import type { EnvIssue } from "../gen/EnvIssue";
import type { LifecycleState } from "../gen/LifecycleState";
import { api } from "../data/api";
import { t } from "../lib/i18n";
import { effectiveEngine, engineHealth, engineLabel, envIssueLabel, hasIssue, installHint, stateLabel } from "../lib/labels";
import { act, state, toast } from "../data/store";

/**
 * A check row. Tower's own self-tests are facts, not verifier verdicts, so a
 * passing check is a quiet mark — green stays with the verifier. A fix (a
 * command to copy, or an action) always takes its own line under the text.
 */
function Check(props: { ok: boolean | null; blocking?: boolean; title: string; detail?: JSX.Element; fix?: string | null; action?: JSX.Element }) {
  return (
    <div class="check-row">
      <span class="check-mark" classList={{ pending: props.ok === null }}>
        <Show when={props.ok !== null} fallback={<Icon name="dot" size={10} />}>
          <Show when={props.ok} fallback={props.blocking === false ? <NoticeMark /> : <DangerMark />}>
            <Icon name="check" size={10} />
          </Show>
        </Show>
      </span>
      <div class="col grow">
        <span class="t1">{props.title}</span>
        <Show when={props.detail}>
          <span class="meta">{props.detail}</span>
        </Show>
      </div>
      {/* The action first (a form, a button), the command after it as the way for a terminal. */}
      <Show when={props.action}>
        <div class="check-action">{props.action}</div>
      </Show>
      <Show when={props.fix}>
        <button
          class="fix code-val"
          title={t("welcome.clickToCopy")}
          onClick={() => {
            void navigator.clipboard.writeText(props.fix!);
            toast("success", t("welcome.copied"));
          }}
        >
          {props.fix}
        </button>
      </Show>
    </div>
  );
}

/**
 * The six stations of a goal's life, in the order the board shows them, all in the neutral chain: a station is a step,
 * not a verifier's result, and accepting does not need a verified pass. The sample seal under the line is where green
 * is shown, on the verifier's word.
 */
const LIFE: LifecycleState[] = ["draft", "running", "claimed", "verifying", "in_review", "accepted"];

/**
 * A goal's life in Tower's own glyphs: ring, turning arc, dashed claim, the
 * verifier filling it in, the check, the seal — each with its word, joined
 * by hairlines like a route. The one picture that says what Tower does
 * without a sentence: the agent's "done" is the dashed station in the
 * middle, and the verifier comes after it.
 */
function LifeLine() {
  return (
    <ol class="welcome-life" aria-label={t("welcome.life")}>
      <For each={LIFE}>
        {(s) => (
          <li class="welcome-station">
            <LifecycleGlyph goal={{ state: s, progress: { verified: 0, observed: 0, machine: 1, human: 0, human_done: 0 }, verified_pin: null }} size={14} />
            <span class="welcome-station-word">{stateLabel(s)}</span>
          </li>
        )}
      </For>
    </ol>
  );
}

/** The honesty grammar on one static card: facts, a claim and the seal. */
function SampleCard() {
  return (
    <div class="welcome-sample" aria-hidden="true">
      <div class="row">
        <Seal pin="a4a90b2" />
        <span class="sep" />
        <CriteriaBar progress={{ verified: 2, observed: 1, machine: 2, human: 0, human_done: 0 }} compact />
      </div>
      <Claim kind={t("claimKind.cause")}>{t("welcome.sampleClaim")}</Claim>
    </div>
  );
}

export function Welcome() {
  const [models, { refetch }] = createResource(() => api.models().catch(() => null));
  const env = () => state.desk.env;
  const engine = () => effectiveEngine("", state.settings?.engine);
  const issues = () => env()?.issues ?? [];
  const piIssue = () => issues().find((i) => i.kind === "pi_missing" || i.kind === "pi_broken" || i.kind === "pi_too_old");
  const piNote = () => issues().find((i) => i.kind === "pi_untested");
  const piOk = () => (env() ? !piIssue() && !!env()!.pi_version : null);
  const claudeIssue = () => issues().find((i) => i.kind === "claude_missing");
  const noModels = () => engineHealth("pi") === "no_models";
  const modelCount = () => (models.loading ? null : (models() ?? []).filter((m) => m.provider !== "claude-code").length);
  const sandbox = () => (env() ? !hasIssue(env(), "no_sandbox") : null);
  const other = () => issues().filter((i) => !["pi_missing", "pi_broken", "pi_too_old", "pi_untested", "git_missing", "no_sandbox", "claude_missing"].includes(i.kind));
  const fixFor = (i: EnvIssue | undefined) => i?.fix ?? undefined;
  /**
   * The first red check's way out, when there is one: its command to copy, or its action (Pi's login). While a red
   * check stands, fixing it is the screen's one primary action — the first screen never points at a path past a
   * problem. Copied, the primary becomes Check again: the next step after running the fix.
   */
  const redFix = (): { cmd: string } | { login: true } | null => {
    if (piOk() === false && engine() === "pi") return { cmd: fixFor(piIssue()) ?? "npm i -g @earendil-works/pi-coding-agent" };
    if (piOk() === true && engine() === "pi" && noModels()) return { login: true };
    if (env() && !env()!.git_version) return { cmd: fixFor(issues().find((i) => i.kind === "git_missing")) ?? "xcode-select --install" };
    if (claudeIssue()?.fix) return { cmd: claudeIssue()!.fix! };
    const blocking = other().find((i) => i.blocking && i.fix);
    return blocking ? { cmd: blocking.fix! } : null;
  };
  const [copied, setCopied] = createSignal(false);
  const recheck = async () => {
    setCopied(false);
    await act(api.environment);
    await refetch();
  };
  const copyFix = (cmd: string) => {
    void navigator.clipboard.writeText(cmd);
    toast("success", t("welcome.copied"));
    setCopied(true);
  };

  return (
    <div class="welcome">
      <Wordmark />
      <h1 class="welcome-title">{t("welcome.title")}</h1>
      <section class="checks">
        <h2 class="section-title">{t("welcome.envCheck")}</h2>
        <Show when={env()} fallback={<Check ok={null} title={t("settings.testCheckRunning")} />}>
          <Check
            ok={piOk()}
            title={piOk() ? `Pi ${env()?.pi_version ?? ""}` : piIssue() ? envIssueLabel(piIssue()!, env()) : t("envIssue.pi_missing")}
            detail={piOk() ? (piNote() ? envIssueLabel(piNote()!, env()) : env()?.pi_path ?? undefined) : engine() === "pi" ? t("welcome.piWhat") : t("welcome.piNotEngine", { engine: engineLabel(engine()) })}
            fix={piOk() === false ? (fixFor(piIssue()) ?? "npm i -g @earendil-works/pi-coding-agent") : undefined}
          />
          {/* Pi that could not be asked for its models says nothing about them. */}
          <Show when={piOk() && engineHealth("pi") !== "unknown"}>
            <Check
              ok={noModels() ? false : modelCount() === null ? null : true}
              title={noModels() ? t("welcome.noModels") : modelCount() === null ? t("welcome.modelsLoading") : t("welcome.models", { n: modelCount()! })}
              detail={noModels() ? t("welcome.noModelsHint") : undefined}
              action={
                noModels() ? (
                  <>
                    <Button size="s" onClick={openPiLogin}>
                      {t("welcome.openPiLogin")}
                    </Button>
                    <span>{t("welcome.openPiLoginHint")}</span>
                  </>
                ) : undefined
              }
            />
          </Show>
          {/* Claude Code as the chosen engine: its own check, with the trust model in one line. */}
          <Show when={engine() === "claude-code"}>
            <Check
              ok={env() ? !claudeIssue() : null}
              title={claudeIssue() ? envIssueLabel(claudeIssue()!, env()) : t("welcome.claudeOk")}
              detail={t("settings.engineTrust")}
              fix={claudeIssue()?.fix ?? undefined}
            />
          </Show>
          <Check
            ok={env() ? !!env()!.git_version : null}
            title={env()?.git_version ?? t("envIssue.git_missing")}
            fix={env() && !env()!.git_version ? (fixFor(issues().find((i) => i.kind === "git_missing")) ?? "xcode-select --install") : undefined}
          />
          <Check
            ok={sandbox()}
            blocking={false}
            title={sandbox() ? t("welcome.sandboxOk") : t("welcome.sandboxMissing")}
            detail={sandbox() ? t("welcome.sandboxOkDetail") : t("welcome.sandboxMissingDetail")}
          />
          {/* A missing git identity can be set right here; every other issue keeps its command. */}
          <For each={other()}>
            {(i) => <Check ok={false} blocking={i.blocking} title={envIssueLabel(i, env())} fix={i.fix} action={i.kind === "git_identity_missing" ? <GitIdentityForm /> : undefined} />}
          </For>
          <Show when={demoMissing().length}>
            <Check
              ok={false}
              blocking={false}
              title={t("welcome.demoNeeds", { tools: demoMissing().join(", ") })}
              fix={demoMissing().map(installHint).join(" && ")}
            />
          </Show>
        </Show>
      </section>
      <div class="welcome-actions">
        <Show when={!(redFix() && copied())}>
          <Button variant="ghost" onClick={() => void recheck()}>
            {t("welcome.recheck")}
          </Button>
        </Show>
        <span class="row">
          <Show
            when={redFix()}
            fallback={
              <>
                <DemoButton variant="ghost" />
                <Button variant="primary" onClick={pickProject}>
                  {t("welcome.addRepo")}
                </Button>
              </>
            }
          >
            {(fix) => (
              <>
                <DemoButton variant="ghost" />
                <Button variant="ghost" onClick={pickProject}>
                  {t("welcome.addRepo")}
                </Button>
                <Show
                  when={copied()}
                  fallback={
                    "login" in fix() ? (
                      <Button variant="primary" onClick={() => (openPiLogin(), setCopied(true))}>
                        {t("welcome.openPiLogin")}
                      </Button>
                    ) : (
                      <Button variant="primary" title={(fix() as { cmd: string }).cmd} onClick={() => copyFix((fix() as { cmd: string }).cmd)}>
                        {t("welcome.copyFix")}
                      </Button>
                    )
                  }
                >
                  <Button variant="primary" onClick={() => void recheck()}>
                    {t("welcome.recheck")}
                  </Button>
                </Show>
              </>
            )}
          </Show>
        </span>
      </div>
      <p class="meta welcome-note">{t("welcome.repoBody")}</p>
      <section class="welcome-how">
        <h2 class="section-title">{t("welcome.howTitle")}</h2>
        <LifeLine />
        <SampleCard />
        <p class="meta welcome-note">{t("welcome.factsBody")}</p>
      </section>
    </div>
  );
}
