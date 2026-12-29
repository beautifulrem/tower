/** Choosing a candidate in an input method uses ↩, Esc and ⌘↩ too: those keys are its own, in every field (WebKit marks them with key code 229). */
import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { DiffFile } from "../../gen/DiffFile";
import type { InboxItem } from "../../gen/InboxItem";
import { invoked } from "../../test/setup";

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state] = createStore({
    settings: { language: "en", muted_goals: [] as string[], quiet_until: null },
    goals: {},
    projects: [{ id: "p1", name: "shop", test_command: "pnpm test" }],
    inbox: [],
    snoozed: [],
    desk: { env: { issues: [] }, engines: [] },
  });
  return { state, drafts: {}, toast: vi.fn(), goalList: () => [], patchSettings: vi.fn(), quietNow: () => false, act: async <T,>(fn: () => Promise<T>) => fn() };
});
vi.mock("../../lib/highlight", () => ({ highlight: async () => null, languageOf: () => null }));

const { CommandPalette } = await import("../Palette");
const { DecisionCard } = await import("../DecisionCard");
const { LookStepsEdit } = await import("../LookSteps");
const { Overview } = await import("../../views/Overview");
const { SteerBox } = await import("../../views/goal/SteerBox");
const { FileDiff } = await import("../../views/review/FileDiff");
const { ChangesPanel } = await import("../../views/review/panels");
const { PathPalette } = await import("../../views/review/sidebar");
const { openPalette, paletteOpen } = await import("../../lib/layers");

const file: DiffFile = {
  path: "src/total.ts",
  old_path: null,
  status: "modified",
  additions: 1,
  deletions: 0,
  binary: false,
  hunks: [{ header: "@@ -1 +1,2 @@", lines: [{ kind: "add", old_no: null, new_no: 2, text: "let sum = 0;" }] }],
};
const card: InboxItem = {
  id: "i1", goal_id: "G-1", goal_title: "Goal", kind: "question", title: "Q", subject: "Q", body: "", options: ["Yes"], tones: ["primary"],
  allow_text: true, created_at: 0, urgency: 2, snoozed_until: null,
};

const CHORD = { key: "Enter", metaKey: true };
const ENTER = { key: "Enter" };
const ESC = { key: "Escape" };
const sent = (cmd: string) => () => invoked.filter((i) => i.cmd === cmd).length;

/** One field: how to show it, the keys it answers, and how many times something came of them. */
type Field = { name: string; keys: { key: string; metaKey?: boolean }[]; show: () => { field: HTMLInputElement | HTMLTextAreaElement; done: () => number } };

const diff = (over: object, field: () => HTMLElement, done: () => number) => {
  render(() => (
    <FileDiff
      file={file} split={false} lines={undefined} reveals={{}} whole={false} onReveal={() => {}} onWhole={() => {}} viewed={false} onViewed={() => {}} onOpen={() => {}}
      comments={[]} composer={null} onAnchor={() => {}} onSave={() => {}} onCancel={() => {}} onEdit={() => {}} onRemove={() => {}} {...over}
    />
  ));
  return { field: field() as HTMLTextAreaElement, done };
};

const FIELDS: Field[] = [
  {
    name: "a new goal in one line",
    keys: [ENTER],
    show: () => (render(() => <Overview />), { field: document.querySelector<HTMLInputElement>(".quick input")!, done: sent("quick_goal") }),
  },
  {
    name: "the command palette",
    keys: [ENTER, ESC],
    show: () => {
      openPalette();
      render(() => <CommandPalette />);
      return { field: screen.getByRole("combobox"), done: () => (paletteOpen() ? 0 : 1) };
    },
  },
  {
    name: "the steps of a look criterion",
    keys: [ENTER],
    show: () => {
      const [steps, setSteps] = createSignal(["click #a"]);
      render(() => <LookStepsEdit id="C1" steps={steps()} issues={[]} onChange={setSteps} />);
      return { field: screen.getAllByRole<HTMLInputElement>("textbox")[0], done: () => steps().length - 1 };
    },
  },
  {
    name: "go to a file",
    keys: [ENTER, ESC],
    show: () => {
      const done = vi.fn();
      render(() => <PathPalette paths={["src/a.ts"]} fileOf={() => undefined} onClose={done} onPick={done} />);
      return { field: screen.getByRole("combobox"), done: () => done.mock.calls.length };
    },
  },
  {
    name: "words for the agent",
    keys: [CHORD],
    show: () => (render(() => <SteerBox id="G-1" running files={[]} />), { field: screen.getByRole("textbox"), done: sent("steer") }),
  },
  {
    name: "a line comment",
    keys: [CHORD, ESC],
    show: () => {
      const done = vi.fn();
      return diff({ composer: { path: file.path, line: 2, old: null }, onSave: done, onCancel: done }, () => screen.getByRole("textbox"), () => done.mock.calls.length);
    },
  },
  {
    name: "a file edited in review",
    keys: [CHORD, ESC],
    show: () => {
      const done = vi.fn();
      return diff({ text: "let sum = 0;\n", editing: true, onSaveFile: done, onCancelEdit: done }, () => screen.getByLabelText<HTMLTextAreaElement>("Edit this file"), () => done.mock.calls.length);
    },
  },
  {
    name: "the note that sends work back",
    keys: [CHORD],
    show: () => (render(() => <ChangesPanel id="G-1" comments={[]} onClose={() => {}} onSent={() => {}} onRemove={() => {}} />), { field: screen.getByRole("textbox"), done: sent("request_changes") }),
  },
  {
    name: "the answer on a decision card",
    keys: [CHORD],
    show: () => (render(() => <DecisionCard item={card} />), { field: screen.getByRole("textbox"), done: sent("answer") }),
  },
];

describe("keys pressed while choosing a candidate", () => {
  beforeEach(() => void invoked.splice(0));

  for (const f of FIELDS)
    for (const k of f.keys)
      it(`${k.metaKey ? "⌘" : ""}${k.key} in ${f.name}: only the input method's`, async () => {
        const { field, done } = f.show();
        const words = f.name === "the command palette" ? "" : f.name === "go to a file" ? "a" : "click #ni";
        fireEvent.input(field, { target: { value: words } });
        fireEvent.keyDown(field, { ...k, keyCode: 229 });
        await Promise.resolve();
        expect(done()).toBe(0);
        expect(field.isConnected).toBe(true);
        expect(field.value).toBe(words);

        fireEvent.keyDown(field, { ...k, keyCode: k.key === "Escape" ? 27 : 13 });
        await Promise.resolve();
        expect(done()).toBe(1);
      });

  it("the @ list picks no file and stays open", () => {
    render(() => <SteerBox id="G-1" running files={["src/cart.ts"]} />);
    const field = screen.getByRole<HTMLTextAreaElement>("textbox");
    fireEvent.input(field, { target: { value: "@car", selectionStart: 4 } });
    for (const k of [ENTER, ESC]) {
      fireEvent.keyDown(field, { ...k, keyCode: 229 });
      expect(field.value).toBe("@car");
      expect(screen.getAllByRole("option")).toHaveLength(1);
    }
    fireEvent.keyDown(field, { ...ENTER, keyCode: 13 });
    expect(field.value).toContain("@src/cart.ts");
  });
});
