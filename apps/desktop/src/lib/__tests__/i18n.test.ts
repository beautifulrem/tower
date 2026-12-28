import { describe, expect, it, vi } from "vitest";

vi.mock("../../data/store", () => ({ state: { settings: { language: "en" } } }));

const { en } = await import("../locales/en");
const { zh } = await import("../locales/zh-CN");
const { enLater } = await import("../locales/en.later");
const { zhLater } = await import("../locales/zh-CN.later");
const { t, registerDict, loaders, ensureLater } = await import("../i18n");
registerDict("en", en);
registerDict("zh-CN", zh);
registerDict("en", enLater);
registerDict("zh-CN", zhLater);

/** Every source file of the interface, as text, keyed by its path from `src/` (the glob names `lib/` files from here, `../x.ts`). */
const sources = Object.fromEntries(
  Object.entries(import.meta.glob<string>(["../../**/*.ts", "../../**/*.tsx", "!../../**/__tests__/**", "!../../gen/**"], { query: "?raw", import: "default", eager: true })).map(([k, v]) => [
    k.startsWith("../../") ? k.slice(6) : `lib/${k.slice(3)}`,
    v,
  ]),
);

type Tree = { [k: string]: string | ((p: never) => string) | Tree };

function leaves(tree: Tree, prefix = ""): [string, unknown][] {
  return Object.entries(tree).flatMap(([k, v]) =>
    typeof v === "object" ? leaves(v as Tree, `${prefix}${k}.`) : [[`${prefix}${k}`, v] as [string, unknown]],
  );
}

const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

/** `spec` imported from the file at `from` (paths from `src/`), as a key of `sources`. */
function resolveImport(from: string, spec: string): string | undefined {
  const parts = from.split("/").slice(0, -1);
  for (const p of spec.split("/")) {
    if (p === "..") parts.pop();
    else if (p !== ".") parts.push(p);
  }
  const base = parts.join("/");
  return [base, `${base}.ts`, `${base}.tsx`].find((f) => f in sources);
}

describe("loading the words", () => {
  it("tries again after a failed load: a dictionary that could not be read once is not refused forever", async () => {
    const real = loaders.en.later;
    let calls = 0;
    loaders.en.later = () => (++calls === 1 ? Promise.reject(new Error("offline")) : real());
    try {
      await expect(ensureLater()).rejects.toThrow("offline");
      await expect(ensureLater()).resolves.toBeUndefined();
      expect(calls).toBe(2);
    } finally {
      loaders.en.later = real;
    }
  });
});

describe("interface text", () => {
  const halves = {
    now: { zh: new Map(leaves(zh as unknown as Tree)), en: new Map(leaves(en as unknown as Tree)) },
    later: { zh: new Map(leaves(zhLater as unknown as Tree)), en: new Map(leaves(enLater as unknown as Tree)) },
  };

  it("has the same keys in both languages, half by half, and no key in both halves", () => {
    for (const h of Object.values(halves)) expect([...h.zh.keys()].sort()).toEqual([...h.en.keys()].sort());
    expect([...halves.now.zh.keys()].filter((k) => halves.later.zh.has(k))).toEqual([]);
  });

  it("uses the same placeholders in both languages, and no empty text", () => {
    for (const h of Object.values(halves))
      for (const [key, z] of h.zh) {
        const e = h.en.get(key);
        if (typeof z !== "string" || typeof e !== "string") continue;
        expect(z.trim(), key).not.toBe("");
        expect(e.trim(), key).not.toBe("");
        expect(placeholders(z), key).toEqual(placeholders(e));
      }
  });

  it("fills placeholders, and reads both halves of a namespace once both are in", () => {
    expect(t("format.hoursAgo", { n: 3 })).toMatch(/3/);
    expect(t("settings.gaugeReady")).not.toBe("settings.gaugeReady");
    expect(t("settings.environment")).not.toBe("settings.environment");
  });

  // The first paint has only the first half: a module the start-up bundle carries (what main.tsx reaches by static
  // imports) may name only words from it, and a key it builds at run time (`state.${s}`) only from a namespace
  // with nothing in the second half. On-demand views load through `withLater`, which brings the second half first.
  /** The modules the start-up bundle carries: what main.tsx reaches by static imports. */
  function startupModules(): string[] {
    const seen = new Set<string>();
    const visit = (f: string) => {
      if (seen.has(f)) return;
      seen.add(f);
      for (const m of sources[f].matchAll(/^(?:import|export)\s+(?!type\b)[^;]*?from\s+"(\.[^"]+)"/gms)) {
        const next = resolveImport(f, m[1]);
        if (next) visit(next);
      }
    };
    visit("main.tsx");
    return [...seen].filter((f) => !f.includes("/locales/"));
  }

  it("start-up modules say only what the first half holds", () => {
    const modules = startupModules();
    // The walk reaches the views the first paint draws, and not the ones loaded on demand.
    expect(modules).toEqual(expect.arrayContaining(["views/Overview.tsx", "views/Inbox.tsx", "components/DecisionCard.tsx", "lib/i18n.ts"]));
    expect(modules).not.toContain("views/Review.tsx");
    expect(modules).not.toContain("views/Settings.tsx");
    expect(modules).not.toContain("views/GoalPage.tsx");
    expect(modules).not.toContain("components/Honesty.tsx");
    const later = halves.later.zh;
    const laterNamespaces = new Set([...later.keys()].map((k) => k.split(".")[0]));
    const wrong: string[] = [];
    for (const f of modules) {
      for (const m of sources[f].matchAll(/["'`]([a-zA-Z]+\.[a-zA-Z]+)["'`]/g)) if (later.has(m[1])) wrong.push(`${f}: ${m[1]}`);
      for (const m of sources[f].matchAll(/\bt\(`([a-zA-Z]+)\.\$\{/g)) if (laterNamespaces.has(m[1])) wrong.push(`${f}: ${m[1]}.\${…}`);
    }
    expect(wrong).toEqual([]);
  });

  // The other way round: a word in the first half that no start-up module says only makes the first paint wait for
  // it (the goal page's words stayed there once after the page left start-up). A namespace a start-up module builds
  // keys in at run time stays whole.
  it("the first half holds only what start-up modules say", () => {
    const named = new Set<string>();
    const built = new Set<string>();
    for (const f of startupModules()) {
      for (const m of sources[f].matchAll(/["'`]([a-zA-Z]+\.[a-zA-Z]+)["'`]/g)) named.add(m[1]);
      for (const m of sources[f].matchAll(/["'`]([a-zA-Z]+)\.[a-zA-Z]*\$\{/g)) built.add(m[1]);
    }
    const idle = [...halves.now.zh.keys()].filter((k) => !named.has(k) && !built.has(k.split(".")[0]));
    expect(idle).toEqual([]);
  });
});
