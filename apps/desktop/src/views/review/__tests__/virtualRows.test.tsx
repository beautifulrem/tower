import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { DiffFile } from "../../../gen/DiffFile";
import { DEFAULT_HEIGHTS } from "../../../lib/virtualDiff";
import type { Composing } from "../types";

vi.mock("../../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state] = createStore({ settings: { language: "en" }, goals: {}, inbox: [], now: Date.now() });
  return { state, toast: vi.fn(), act: async <T,>(fn: () => Promise<T>) => fn() };
});
vi.mock("../../../lib/highlight", () => ({ highlight: async () => null, languageOf: () => null }));

const { FileDiff } = await import("../FileDiff");
const { createSignal } = await import("solid-js");

const ROWS = 600;
const file: DiffFile = {
  path: "long.ts", old_path: null, status: "added", additions: ROWS, deletions: 0, binary: false,
  hunks: [{ header: `@@ -0,0 +1,${ROWS} @@`, lines: Array.from({ length: ROWS }, (_, i) => ({ kind: "add" as const, old_no: null, new_no: i + 1, text: `line ${i + 1}` })) }],
};

function mount() {
  const [composer, setComposer] = createSignal<Composing>(null);
  const { container } = render(() => (
    <div class="review-diff">
      <FileDiff
        file={file} split={false} lines={undefined} reveals={{}} whole={false} onReveal={() => {}} onWhole={() => {}}
        viewed={false} onViewed={() => {}} onOpen={() => {}} comments={[]} composer={composer()} onAnchor={setComposer}
        onSave={() => {}} onCancel={() => setComposer(null)} onEdit={() => {}} onRemove={() => {}}
      />
    </div>
  ));
  const pane = container.querySelector<HTMLElement>(".review-diff")!;
  // jsdom lays nothing out: the table moves up as the pane scrolls.
  container.querySelector("table")!.getBoundingClientRect = () => ({ top: -pane.scrollTop, height: 0 }) as DOMRect;
  const scrollTo = (top: number) => ((pane.scrollTop = top), fireEvent.scroll(pane));
  return { container, scrollTo };
}
const numbered = (n: number) => screen.getByLabelText(`Line ${n}: comment`, { selector: "td:nth-child(2) button" }).closest("tr")!;
/** The height of all rows, drawn or stood for: those drawn count as the default heights of lib/virtualDiff. */
const total = (container: HTMLElement) =>
  [...container.querySelectorAll<HTMLTableRowElement>("tbody > tr")]
    .map((tr) => (tr.classList.contains("vdiff-spacer") ? parseInt(tr.querySelector("td")!.style.height) : DEFAULT_HEIGHTS[tr.querySelector("textarea") ? "composer" : tr.classList.contains("hunk-head") ? "head" : "code"]))
    .reduce((a, b) => a + b, 0);

describe("rows of a long file", () => {
  it("are the same elements after a scroll", () => {
    const { scrollTo } = mount();
    const before = numbered(10);
    scrollTo(1);
    expect(numbered(10)).toBe(before);
    scrollTo(200);
    expect(numbered(10)).toBe(before);
  });

  it("the row you write a note in stays, focused, wherever you scroll, and the height adds up", () => {
    const { container, scrollTo } = mount();
    fireEvent.click(numbered(10).querySelector("td:nth-child(2) button")!);
    const box = screen.getByRole("textbox") as HTMLTextAreaElement;
    box.focus();
    fireEvent.input(box, { target: { value: "half a note" } });
    box.setSelectionRange(4, 4);
    const blurred = vi.fn();
    box.addEventListener("blur", blurred);
    const height = total(container);
    for (const top of [1, 300, 6000, ROWS * 20, 6000, 300, 0]) {
      scrollTo(top);
      expect(screen.getByRole("textbox")).toBe(box);
      expect(total(container)).toBe(height);
    }
    expect([box.value, box.selectionStart, document.activeElement === box, blurred.mock.calls.length]).toEqual(["half a note", 4, true, 0]);
    // Still under its line.
    expect(numbered(10).nextElementSibling!.contains(box)).toBe(true);
  });
});
