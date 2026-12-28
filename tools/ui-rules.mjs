#!/usr/bin/env node
// How the interface may be written, where no compiler looks:
//   classes     a class name an end-to-end test looks for exists in the source: a "there is none of these" that names a
//               class nobody draws passes for ever
//   important   `!important` is used as often as counted below; fewer, and the count goes down with it
//   links       a relative link in docs/ or in a root document leads to a file, and to a heading, that exists
//   imports     the new folders of src/ depend on each other one way only, and Solid's other packages come from data/solid.ts
//   solid       the new folders use nothing of Solid that Solid 2 has no more: createResource, classList, use:
// Usage: node tools/ui-rules.mjs
import fs from "node:fs";
import path from "node:path";

const IMPORTANT = 43;

const root = path.resolve(import.meta.dirname, "..");

const TAGS = new Set(
  ("a article aside b body button canvas circle code col colgroup dd del details dialog div dl dt em fieldset figcaption figure footer form g h1 h2 h3 h4 h5 h6 " +
    "header hr html i iframe img input ins kbd label legend li main mark menu nav ol optgroup option output p path pre rect s section select small span strong " +
    "sub summary sup svg table tbody td textarea tfoot th thead time tr u ul video").split(" "),
);

/** The strings of a script or a page, a template's `${…}` as "\0", and all of its text but the comments. */
export function scan(text) {
  const strings = [];
  let code = "";
  let i = 0;
  const string = (quote) => {
    let value = "";
    for (i++; i < text.length && text[i] !== quote; i++) {
      if (text[i] === "\\") value += text[++i];
      else if (quote === "`" && text.startsWith("${", i)) {
        code += `${value}\${`;
        i += 2;
        script("}");
        value += "\0";
      } else value += text[i];
    }
    i++;
    strings.push(value);
    return value.slice(value.lastIndexOf("\0") + 1);
  };
  const script = (end) => {
    for (let depth = 0; i < text.length; ) {
      const c = text[i];
      if (c === end && depth === 0) return;
      if (text.startsWith("/*", i) || text.startsWith("<!--", i)) {
        const close = c === "/" ? "*/" : "-->";
        i = (text.indexOf(close, i + 2) + 1 || text.length) + close.length - 1;
      } else if (text.startsWith("//", i)) i = text.indexOf("\n", i) + 1 || text.length;
      else if (c === "/" && /(^|[(,=:[!&|?{};>\n]|return)[ ]*$/.test(code.slice(-12)) && /^\/(\[(\\.|[^\]\n])*\]|\\.|[^/\n[])+\//.test(text.slice(i, i + 400))) {
        const regex = /^\/(\[(\\.|[^\]\n])*\]|\\.|[^/\n[])+\//.exec(text.slice(i, i + 400))[0];
        code += regex;
        i += regex.length;
      } else if (c === "`" || ((c === '"' || c === "'") && new RegExp(`^${c}(\\\\.|[^${c}\\\\\\n])*${c}`).test(text.slice(i, i + 4000)))) {
        const tail = string(c);
        code += c + tail + c;
      } else {
        depth += (c === "{") - (c === "}");
        code += c;
        i++;
      }
    }
  };
  script();
  return { strings, code };
}

/** The classes a string names, if all of it is a CSS selector; "cart.js" and "e.g. this" are none. */
export function selectorClasses(string) {
  const words = string
    .replace(/"[^"]*"|'[^']*'/g, "")
    .replace(/>>\s*(nth|visible)=\S+/g, "")
    .replace(/\[[^\]]*\]/g, "")
    .replace(/::?[a-z-]+/g, "")
    .replace(/[()>+~,]/g, " ")
    .split(/\s+/)
    .filter((w) => w && !/^[\dn-]+$/.test(w));
  const classes = [];
  for (const word of words) {
    const m = /^(\*|[a-z][a-z0-9]*)?((?:[.#][\w\0-]+)*)$/i.exec(word);
    if (!m || (m[1] && m[1] !== "*" && !TAGS.has(m[1]))) return [];
    classes.push(...[...m[2].matchAll(/\.([\w\0-]+)/g)].map((c) => c[1]).filter((c) => !c.includes("\0")));
  }
  return classes;
}

/** The classes a spec looks for: in its selectors, and in `toHaveClass(/…/)`. */
export function usedClasses(spec) {
  const { strings, code } = scan(spec);
  const used = strings.flatMap(selectorClasses);
  for (const [, regex, string] of code.matchAll(/toHaveClass\(\s*(?:\/((?:\\.|[^/])+)\/|["'`]([^"'`]*)["'`])/g))
    used.push(...((regex ?? string).replace(/\\[a-z]/g, " ").match(/[a-z][\w-]+/gi) ?? []));
  return [...new Set(used)];
}

/** Which of `used` nothing in `source` (comments apart) can draw: as a word, or put together as in `btn-${kind}`. */
export function missingClasses(used, source) {
  const { code } = scan(source);
  const words = new Set(code.match(/[\w-]+/g));
  const values = new Set([...code.matchAll(/["'`]([\w-]+)["'`]|([\w-]+)["']?\s*:/g)].map((m) => m[1] ?? m[2]));
  const made = new Set([...code.matchAll(/([\w-]+)\$\{/g)].map((m) => m[1]));
  return used.filter((c) => !words.has(c) && ![...c].some((_, at) => made.has(c.slice(0, at)) && values.has(c.slice(at))));
}

export const countImportant = (css) => css.match(/!important/g)?.length ?? 0;

/** A heading's anchor, as GitHub makes it. */
const anchor = (heading) =>
  heading
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, "")
    .replace(/ /g, "-");

function anchors(markdown) {
  const seen = new Map();
  const all = [...markdown.matchAll(/<a (?:id|name)="([^"]+)"/g)].map((m) => m[1]);
  for (const [, heading] of markdown.replace(/^(```|~~~)[\s\S]*?^\1/gm, "").matchAll(/^#{1,6} +(.+?) *#*$/gm)) {
    const a = anchor(heading);
    all.push(seen.has(a) ? `${a}-${seen.get(a)}` : a);
    seen.set(a, (seen.get(a) ?? 0) + 1);
  }
  return new Set(all);
}

/** The relative links of a document that lead nowhere. `read` gives a file's text ("" for a folder), or null. */
export function brokenLinks(file, markdown, read) {
  const text = markdown.replace(/^(```|~~~)[\s\S]*?^\1/gm, "").replace(/`[^`\n]*`/g, "");
  const targets = [...text.matchAll(/\]\(<?([^)\s>]+)>?(?: "[^"]*")?\)|^\[[^\]]+\]: *(\S+)|<[^>]* (?:href|src)="([^"]+)"/gm)].map((m) => m[1] ?? m[2] ?? m[3]);
  return targets.filter((target) => {
    if (/^([a-z][a-z+.-]*:|\/\/)/i.test(target)) return false;
    const [to, hash] = decodeURIComponent(target).split("#");
    const found = to ? read(path.join(path.dirname(file), to)) : markdown;
    return found === null || (hash && /\.md$/.test(to || file) && !anchors(found).has(hash));
  });
}

/** Which folders of src/ each may import, besides itself. The older folders (components, views, lib) are not judged. */
const MAY = {
  rules: ["gen"],
  data: ["gen", "rules", "locales"],
  kit: ["gen", "rules", "locales"],
  commands: ["gen", "rules", "locales", "data", "kit"],
  parts: ["gen", "rules", "locales", "data", "kit", "commands"],
  sheets: ["gen", "rules", "locales", "data", "kit", "commands", "parts"],
  floats: ["gen", "rules", "locales", "data", "kit", "commands", "parts"],
  shell: ["gen", "rules", "locales", "data", "kit", "commands", "parts", "sheets", "floats"],
};
const ANYONE = ["data/solid", "commands/ime"];

/** What a source file (its path from src/) imports against the direction, or uses that it may not. */
export function wrongUses(file, source) {
  const { code } = scan(source);
  const from = file.split("/")[0];
  const wrong = [];
  for (const [, name] of code.matchAll(/\b(?:from|import)\s*\(?\s*["']([^"']+)["']/g)) {
    if (/^solid-js\//.test(name) && file !== "data/solid.ts") wrong.push(name);
    const to = name.startsWith(".") ? path.posix.join(path.posix.dirname(file), name).replace(/\.tsx?$/, "") : "";
    const folder = to.split("/")[0];
    if (from in MAY && (folder in MAY || folder === "locales") && folder !== from && !MAY[from].includes(folder) && !ANYONE.includes(to)) wrong.push(to);
  }
  if (from in MAY) wrong.push(...(code.match(/\b(createResource|classList)\b|(?<=\s)use:(?=\w)/g) ?? []));
  return [...new Set(wrong)];
}

function main() {
  const at = (f) => path.join(root, f);
  const text = (f) => fs.readFileSync(at(f), "utf8");
  const list = (dir, wanted) => fs.readdirSync(at(dir), { recursive: true }).map((f) => `${dir}/${f}`).filter((f) => wanted.test(f));
  const problems = [];

  const app = "apps/desktop";
  const sources = list(`${app}/src`, /\.tsx?$/).filter((f) => !/\/(__tests__|gen)\//.test(f));
  for (const f of sources) for (const what of wrongUses(f.slice(`${app}/src/`.length), text(f))) problems.push(`${f}: may not use ${what} (see MAY in tools/ui-rules.mjs)`);
  const desk = sources.map(text).join("\n");
  const phone = text("crates/tower-supervisor/src/remote.html").replace(/<style>[\s\S]*?<\/style>/g, "");
  for (const f of list(`${app}/e2e`, /\.ts$/)) {
    const source = /\/phone\.spec/.test(f) ? phone : /\/(tauri|rich|command)\.ts$/.test(f) ? `${desk}\n${phone}` : desk;
    for (const c of missingClasses(usedClasses(text(f)), source)) problems.push(`${f}: looks for .${c}, which nothing draws`);
  }

  const important = list(`${app}/src`, /\.css$/).reduce((n, f) => n + countImportant(text(f)), 0);
  if (important !== IMPORTANT) problems.push(`!important is used ${important} times, not ${IMPORTANT}: ${important < IMPORTANT ? "set IMPORTANT in tools/ui-rules.mjs to it" : "find another way"}`);

  const read = (f) => (fs.existsSync(at(f)) ? (fs.statSync(at(f)).isDirectory() ? "" : text(f)) : null);
  const documents = [...fs.readdirSync(root).filter((f) => f.endsWith(".md")), ...list("docs", /\.md$/)];
  for (const f of documents) for (const link of brokenLinks(f, text(f), read)) problems.push(`${f}: the link ${link} leads nowhere`);

  for (const p of problems) console.error(p);
  if (problems.length) process.exit(1);
}

if (process.argv[1] === import.meta.filename) main();
