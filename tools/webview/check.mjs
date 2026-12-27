// check.mjs <scene> <what the host printed>: each value with its limit (docs/redesign/5-architecture.md §5.12).
// Exit code: 0 all within, 3 one is over, 1 a value is missing. LIMIT=<n> replaces every limit.
import { readFileSync } from "node:fs";

const LIMITS = {
  list: { firstPaint: ["≤", 150], "openSheet.max": ["≤", 150], "closeSheet.max": ["≤", 150], "update.otherRows": ["≤", 0] },
  diff: { firstPaint: ["≤", 150], mountedMax: ["≤", 1500], blankFrames: ["≤", 0], "frames.over50 / frames.n": ["<", 0.01], movedPx: ["<", 1] },
  trace: { pageCpuPercent: ["<", 20], "reading.movedPx": ["<", 1] },
  idle: { pageCpuPercent: ["≤", 1], gpuCpuPercent: ["≤", 1] },
  text: { cut: ["≤", 0], weightsPx: ["≤", 0.01] },
};

const [scene, file] = process.argv.slice(2);
const got = Object.assign({}, ...readFileSync(file, "utf8").trim().split("\n").map((line) => JSON.parse(line).body));
const read = (path) => path.split(" / ").map((p) => p.split(".").reduce((o, key) => o?.[key], got)).reduce((a, b) => a / b);
let code = 0;
for (const [name, [sign, usual]] of Object.entries(LIMITS[scene])) {
  const value = Math.abs(read(name)), limit = Number(process.env.LIMIT ?? usual);
  if (Number.isNaN(value)) {
    console.error(`${scene}: ${name} was not measured`);
    process.exit(1);
  }
  const over = sign === "<" ? value >= limit : value > limit;
  if (over) code = 3;
  console.log(`${over ? "OVER" : "ok  "}  ${scene}  ${name}  ${Math.round(value * 10_000) / 10_000}  (${sign} ${limit})`);
}
console.log(`      ${scene}  pageMb  ${got.pageMb}  (no limit)`);
for (const line of got.which ?? []) console.log(`      ${line}`);
process.exit(code);
