/** A schedule's cron expression in words, for the shapes people write most. */
import { locale, t } from "./i18n";

const num = (s: string) => /^\d+$/.test(s);

/**
 * The expression said in words (in UTC, as it is written), or null for any other shape: those are shown as typed, and
 * the expression always stands beside the words, since it is what the user wrote and edits.
 */
export function cronWords(expr: string): string | null {
  const f = expr.trim().split(/\s+/);
  if (f.length !== 5 || f[3] !== "*") return null;
  const [mi, h, dom, , dow] = f;
  const any = dom === "*" && dow === "*";
  if (h === "*" && any) {
    if (/^\*\/\d+$/.test(mi)) return t("ops.cronEveryMin", { n: mi.slice(2) });
    return num(mi) ? t("ops.cronHourly", { m: mi.padStart(2, "0") }) : null;
  }
  if (!num(mi) || !num(h)) return null;
  const at = `${h.padStart(2, "0")}:${mi.padStart(2, "0")}`;
  if (any) return t("ops.cronDaily", { t: at });
  if (dom !== "*") return num(dom) && dow === "*" ? t("ops.cronMonthly", { d: dom, t: at }) : null;
  if (dow === "1-5") return t("ops.cronWeekdays", { t: at });
  // 1 January 2023 was a Sunday: day n of the week is that date plus n (7 is Sunday again).
  const day = (n: number) => new Intl.DateTimeFormat(locale(), { weekday: "long", timeZone: "UTC" }).format(Date.UTC(2023, 0, 1 + (n % 7)));
  return /^[0-7]$/.test(dow) ? t("ops.cronWeekly", { d: day(+dow), t: at }) : null;
}

const BOUNDS: [number, number][] = [[0, 59], [0, 23], [1, 31], [1, 12], [0, 7]];

function validField(raw: string, min: number, max: number): boolean {
  for (const seg of raw.split(",")) {
    const part = seg.trim();
    if (!part) return false;
    const slash = part.indexOf("/");
    let range = part;
    if (slash >= 0) {
      const stepStr = part.slice(slash + 1);
      if (!num(stepStr) || Number(stepStr) === 0) return false;
      range = part.slice(0, slash);
    }
    if (range === "*") continue;
    const dash = range.indexOf("-");
    if (dash >= 0) {
      const a = range.slice(0, dash), b = range.slice(dash + 1);
      if (!num(a) || !num(b) || +a < min || +b > max || +a > +b) return false;
    } else if (!num(range) || +range < min || +range > max) {
      return false;
    }
  }
  return true;
}

export type CronPreview = { kind: "words" | "custom" | "invalid"; text: string };

/** Live UTC preview for cron inputs: human words for common shapes, a custom note for other valid 5-field shapes, or an error. */
export function cronPreview(expr: string): CronPreview | null {
  const trimmed = expr.trim();
  if (!trimmed) return null;
  const f = trimmed.split(/\s+/);
  if (f.length !== 5 || !f.every((part, i) => validField(part, BOUNDS[i][0], BOUNDS[i][1]))) {
    return { kind: "invalid", text: t("ops.cronInvalid") };
  }
  const words = cronWords(trimmed);
  return words ? { kind: "words", text: words } : { kind: "custom", text: t("ops.cronCustom") };
}
