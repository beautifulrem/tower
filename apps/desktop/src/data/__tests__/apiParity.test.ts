// @ts-expect-error -- the app's tsconfig has no Node types; vitest runs on Node.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { api } from "../api";

// Vitest runs from apps/desktop. Collect every non-test source file outside src/data/api.ts.
const files: string[] = [];
const walk = (dir: string) => {
  for (const name of readdirSync(dir) as string[]) {
    const p = `${dir}/${name}`;
    if (statSync(p).isDirectory()) name !== "__tests__" && name !== "test" && name !== "gen" && walk(p);
    else if (/\.tsx?$/.test(name) && p !== "src/data/api.ts") files.push(p);
  }
};
walk("src");

const sources = files.map((f) => readFileSync(f, "utf8") as string);

describe("api bridge parity", () => {
  it("has at least one caller in src/ for every method exported on api", () => {
    const methods = Object.keys(api);
    expect(methods.length).toBeGreaterThanOrEqual(40);
    const unused = methods.filter((name) => {
      const pattern = new RegExp(`\\bapi\\.${name}\\b`);
      return !sources.some((src) => pattern.test(src));
    });
    expect(unused).toEqual([]);
  });
});
