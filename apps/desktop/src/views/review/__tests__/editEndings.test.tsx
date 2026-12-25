import { fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { DiffFile } from "../../../gen/DiffFile";

vi.mock("../../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state] = createStore({ settings: { language: "en" }, goals: { "G-1": { state: "in_review", progress: {} } }, projects: [], inbox: [], now: Date.now() });
  return { state, toast: vi.fn(), goalList: () => [], onTrace: () => () => {}, act: async <T,>(fn: () => Promise<T>) => (await fn()) ?? null };
});
vi.mock("../../../lib/highlight", () => ({ highlight: async () => null, languageOf: () => null }));
// Menus are native: the test picks from what was offered last.
let menu: { label: string; run: () => void }[] = [];
vi.mock("../../../lib/native", async (original) => ({ ...(await original<object>()), popupActions: async (items: typeof menu) => void (menu = items) }));

const { Review } = await import("../../Review");

const file = (over: Partial<DiffFile> = {}): DiffFile => ({
  path: "a.txt",
  old_path: null,
  status: "modified",
  additions: 1,
  deletions: 0,
  binary: false,
  hunks: [{ header: "@@ -1,1 +1,2 @@", lines: [{ kind: "context", old_no: 1, new_no: 1, text: "one" }, { kind: "add", old_no: null, new_no: 2, text: "two" }] }],
  ...over,
});

let replies: Record<string, unknown> = {};
const written: unknown[] = [];

async function open(text: string, f = file()) {
  const stat = { files: 1, additions: 1, deletions: 0 };
  replies = {
    ui_state: { drafts: JSON.stringify([{ path: "a.txt", line: 2, old: null, text: "```suggestion\nTWO\n```" }]) },
    goal: { summary: { id: "G-1", state: "in_review", progress: {} }, criteria: [], claims: [], runs: [], sentinels: [], contract: { criteria: [], scope: {} } },
    review: { goal_id: "G-1", base_commit: "b", from: "b", pin: "p", stat, units: [{ id: "u", title: "Unit", files: ["a.txt"], lines: 1, risk: 0, risk_reasons: [] }], files: [f], snapshots: [], moved_hunks: {}, formatting_hunks: {} },
    file_text: text,
  };
  render(() => <Review id="G-1" />);
  await screen.findAllByRole("button", { name: "More file actions" });
}
async function offered() {
  menu = [];
  fireEvent.click(screen.getAllByRole("button", { name: "More file actions" })[0]);
  await waitFor(() => expect(menu.length).toBeGreaterThan(0));
  return menu;
}
async function editor() {
  (await offered()).find((i) => i.label === "Edit this file")!.run();
  return (await screen.findByRole("textbox", { name: "Edit this file" })) as HTMLTextAreaElement;
}

describe("a file edited in the review keeps how it ends", () => {
  beforeEach(() => {
    written.length = 0;
    vi.mocked(invoke).mockImplementation((async (cmd: string, args: { text?: string }) => {
      if (cmd === "write_file") written.push(args.text);
      return replies[cmd] ?? null;
    }) as typeof invoke);
  });

  for (const [name, text, shown, edited] of [
    ["no newline at the end", "one\ntwo", "one\ntwo", "one\n2"],
    ["a newline at the end", "one\ntwo\n", "one\ntwo\n", "one\n2\n"],
    ["Windows line endings", "one\r\ntwo\r\n", "one\ntwo\n", "one\n2\n"],
  ] as const) {
    it(`${name}: the box shows the text as it is and sends it so`, async () => {
      await open(text);
      const box = await editor();
      expect(box.value).toBe(shown);
      fireEvent.input(box, { target: { value: edited } });
      fireEvent.click(screen.getByRole("button", { name: /^Save/ }));
      await waitFor(() => expect(written).toEqual([edited]));
    });
  }

  it("typing a change and taking it back leaves nothing to save", async () => {
    await open("one\r\ntwo\r\n");
    const box = await editor();
    fireEvent.input(box, { target: { value: "one\n2\n" } });
    fireEvent.input(box, { target: { value: "one\ntwo\n" } });
    expect((screen.getByRole("button", { name: /^Save/ }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("applying a suggestion adds no newline at the end", async () => {
    await open("one\ntwo");
    fireEvent.click(await screen.findByRole("button", { name: /^Apply/ }));
    await waitFor(() => expect(written).toEqual(["one\nTWO"]));
  });

  it("asks for a text it can write back", async () => {
    await open("one\ntwo");
    await editor();
    expect(vi.mocked(invoke).mock.calls.filter(([c]) => c === "file_text").map(([, a]) => (a as { edit: boolean }).edit)).toEqual([true]);
  });

  it("offers no edit for a binary file", async () => {
    await open("", file({ binary: true, hunks: [] }));
    expect((await offered()).map((i) => i.label)).not.toContain("Edit this file");
  });
});
