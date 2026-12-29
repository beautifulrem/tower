import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../store", () => ({ state: { settings: { language: "en" }, goals: {}, desk: { engines: [] } } }));
vi.mock("../api", () => ({ api: {} }));

const { cell, keyOf } = await import("../cell");

type Row = { id: string; n: number };
/** A cell on a backend that answers when told to. */
function setup(first: string, options?: Parameters<typeof cell<Row[]>>[3]) {
  const [key, setKey] = createSignal<string | undefined>(first);
  const [rev, setRev] = createSignal(1);
  const asked: { key: string; answer: (rows: Row[]) => Promise<void>; fail: () => Promise<void> }[] = [];
  const fetch = (k: string) =>
    new Promise<Row[]>((yes, no) =>
      asked.push({ key: k, answer: async (rows) => (yes(rows), void (await tick())), fail: async () => (no(new Error("gone")), void (await tick())) }),
    );
  const [c, dispose] = createRoot((d) => [cell(key, rev, fetch, options), d] as const);
  cleanups.push(dispose);
  return { c, setKey, setRev, asked, dispose };
}
const tick = () => new Promise<void>((r) => queueMicrotask(() => queueMicrotask(r)));
const rows = (...n: number[]): Row[] => n.map((x, i) => ({ id: `r${i}`, n: x }));
let cleanups: (() => void)[] = [];

describe("a cell", () => {
  beforeEach(() => void vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] }));
  afterEach(() => (cleanups.splice(0).forEach((f) => f()), vi.useRealTimers()));

  it("has one request on the way for a key, and asks once more when it changed meanwhile", async () => {
    const { c, setRev, asked } = setup("G-1");
    setRev(2);
    setRev(3);
    c.reload();
    expect(asked).toHaveLength(1);
    await asked[0].answer(rows(1));
    expect(c.data()).toEqual(rows(1));
    expect(c.stale()).toBe(true);
    expect(asked).toHaveLength(2);
    await asked[1].answer(rows(2));
    expect(c.data()).toEqual(rows(2));
    expect(c.stale()).toBe(false);
    expect(asked).toHaveLength(2);
  });

  it("cancels a fast read's loading timeout on success and failure", async () => {
    const { c, asked } = setup("G-1");
    expect(vi.getTimerCount()).toBe(1);
    await asked[0].fail();
    expect(vi.getTimerCount()).toBe(0);
    c.reload();
    expect(vi.getTimerCount()).toBe(1);
    await asked[1].answer(rows(1));
    expect(vi.getTimerCount()).toBe(0);
  });

  it("holds the displayed range during a run even if a refresh started earlier", async () => {
    const [running, setRunning] = createSignal(true);
    const { c, setRev, setKey, asked } = setup("G-1", { freeze: running });
    await asked[0].answer(rows(1));
    expect(c.data()).toEqual(rows(1));
    setRunning(false);
    setRev(2);
    setRunning(true);
    await asked[1].answer(rows(2));
    expect(c.data()).toEqual(rows(1));
    setRunning(false);
    setRev(3);
    await asked[2].answer(rows(3));
    expect(c.data()).toEqual(rows(3));
    expect(c.stale()).toBe(false);
    setRunning(true);
    setKey(keyOf("G-1", "other"));
    await asked[3].answer(rows(4));
    expect(c.data()).toEqual(rows(4));
  });

  it("drops the answer to a key it no longer asks for", async () => {
    const { c, setKey, asked } = setup("G-1");
    setKey("G-2");
    await asked[1].answer(rows(2));
    await asked[0].answer(rows(1));
    expect(asked.map((a) => a.key)).toEqual(["G-1", "G-2"]);
    expect(c.data()).toEqual(rows(2));
  });

  it("clears at once for another goal, and keeps what it has, as stale, for another range of the same", async () => {
    const { c, setKey, asked } = setup(keyOf("G-1", "a", "b"));
    await asked[0].answer(rows(1));
    setKey(keyOf("G-1", "a", "c"));
    expect(c.data()).toEqual(rows(1));
    expect(c.stale()).toBe(true);
    await asked[1].answer(rows(2));
    setKey(keyOf("G-2", "a", "c"));
    expect(c.data()).toBeUndefined();
    expect(c.stale()).toBe(true);
  });

  it("keeps what it has when a read fails, says why, and is read again on request", async () => {
    const { c, setRev, asked } = setup("G-1");
    await asked[0].answer(rows(1));
    setRev(2);
    await asked[1].fail();
    expect(c.data()).toEqual(rows(1));
    expect(c.error()).toEqual(new Error("gone"));
    expect(c.stale()).toBe(true);
    c.reload();
    expect(c.error()).toBeUndefined();
    await asked[2].answer(rows(2));
    expect(c.data()).toEqual(rows(2));
    expect(c.stale()).toBe(false);
  });

  it("shows nothing of one range in the name of another that could not be read", async () => {
    const { c, setKey, asked } = setup(keyOf("G-1", "a", "b"));
    await asked[0].answer(rows(1));
    setKey(keyOf("G-1", "a", "gone"));
    await asked[1].fail();
    expect(c.data()).toBeUndefined();
    expect(c.error()).toEqual(new Error("gone"));
  });

  it("does not reload or update a kept answer after leaving the page", async () => {
    const kept = new Map<string, Row[]>();
    const { c, asked, dispose } = setup("G-1", { kept });
    await asked[0].answer(rows(1));
    c.reload();
    dispose();
    c.reload();
    await asked[1].answer(rows(2));
    expect(asked).toHaveLength(2);
    expect([...kept.values()]).toEqual([rows(1)]);
  });

  it("clears errors and loading indicators when there is no longer a key", async () => {
    const { c, setKey, asked } = setup("phone");
    await asked[0].fail();
    setKey(undefined);
    expect(c.error()).toBeUndefined();
    vi.advanceTimersByTime(500);
    expect(c.late()).toBe(false);
    setKey("phone");
    await asked[1].answer(rows(2));
    setKey(undefined);
    vi.advanceTimersByTime(500);
    expect(c.late()).toBe(false);
    expect(c.data()).toBeUndefined();
  });

  it("keeps a row that did not change the same object, and so its element", async () => {
    const { c, setRev, asked } = setup("G-1");
    await asked[0].answer(rows(1, 2));
    const [first, second] = c.data()!;
    setRev(2);
    await asked[1].answer([{ id: "new", n: 0 }, ...rows(1, 3)]);
    expect(c.data()!.map((r) => r.n)).toEqual([0, 1, 3]);
    expect(c.data()![1]).toBe(first);
    expect(c.data()![2]).toBe(second);
  });

  it("says it is being read after 400 ms with nothing to show, and not once it has something or failed", async () => {
    const { c, setKey, asked } = setup("G-1");
    vi.advanceTimersByTime(399);
    expect(c.late()).toBe(false);
    vi.advanceTimersByTime(1);
    expect(c.late()).toBe(true);
    await asked[0].fail();
    expect(c.late()).toBe(false);
    setKey("G-2");
    expect(c.late()).toBe(false);
  });

  it("keeps the two cached ranges of a goal separate", async () => {
    const kept = new Map<string, Row[]>();
    const first = keyOf("G-1", "a");
    const { c, setKey, asked } = setup(first, { kept });
    await asked[0].answer(rows(1));
    setKey(keyOf("G-1", "b"));
    await asked[1].answer(rows(2));
    setKey(first);
    expect(c.data()).toEqual(rows(1));
    expect(c.stale()).toBe(true);
  });

  it("shows the answer it kept when opened again, and still asks", async () => {
    const kept = new Map<string, Row[]>();
    const before = setup("G-1", { kept });
    await before.asked[0].answer(rows(1));
    before.dispose();
    const { c, setKey, asked } = setup("G-1", { kept });
    expect(c.data()).toEqual(rows(1));
    expect(c.stale()).toBe(true);
    await asked[0].answer(rows(2));
    for (const other of ["G-2", "G-3", "G-4"]) (setKey(other), await asked.at(-1)!.answer(rows(9)));
    setKey("G-4");
    setKey("G-3");
    expect(c.data(), "one of the last three").toEqual(rows(9));
    setKey("G-1");
    expect(c.data(), "the fourth is gone").toBeUndefined();
  });
});
