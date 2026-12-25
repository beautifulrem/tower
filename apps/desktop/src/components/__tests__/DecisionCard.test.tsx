import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { InboxItem } from "../../gen/InboxItem";
import { invoked } from "../../test/setup";

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state] = createStore({
    settings: { language: "en", muted_goals: [] as string[], quiet_until: null },
    goals: {
      "G-0002": {
        id: "G-0002",
        state: "paused",
        pause_reason: "dependencies_changed",
        pr: null,
        verified_pin: null,
        diffstat: null,
        progress: { verified: 0, observed: 0, machine: 0, human: 0, human_done: 0 },
      },
      "G-0003": {
        id: "G-0003",
        state: "paused",
        pause_reason: "held_out_failed",
        pr: null,
        verified_pin: null,
        diffstat: null,
        progress: { verified: 1, observed: 0, machine: 1, human: 0, human_done: 0 },
      },
      "G-0004": {
        id: "G-0004",
        state: "paused",
        pause_reason: "prepare_failed",
        project_id: "p1",
        project_name: "shop",
        pr: null,
        verified_pin: null,
        diffstat: null,
        progress: { verified: 0, observed: 0, machine: 1, human: 0, human_done: 0 },
      },
    } as Record<string, unknown>,
    inbox: [] as InboxItem[],
    now: Date.now(),
  });
  return {
    state,
    drafts: {} as Record<string, string>,
    toast: vi.fn(),
    act: async <T,>(fn: () => Promise<T>) => fn(),
  };
});

const { DecisionCard, ARM_MS, bodyParts, chooseOption, heldOutParts, refusedPaths, withoutEnvAside } = await import("../DecisionCard");
const nav = await import("../../lib/nav");

const HELD_OUT_BODY = [
  "Every visible criterion passed; the held-out tests did not. The agent does not know these tests and has not seen the output below.",
  "",
  "Failing in C2: total rounds half-cents up, applies tax once",
  "",
  "C2 · Rounding edge cases",
  "✖ total rounds half-cents up (0.4ms)",
  "  AssertionError: expected 10.01 to equal 10.02",
  "ℹ fail 1",
].join("\n");

const heldOutItem = (): InboxItem =>
  item({
    id: "H-1",
    goal_id: "G-0003",
    goal_title: "Clean up cart edge cases",
    subject: "Held-out tests failed (the agent cannot see them)",
    body: HELD_OUT_BODY,
    options: ["Tell the agent only which tests failed", "Show the agent the failure (it will see the held-out tests)", "Abandon this goal"],
    tones: ["neutral", "neutral", "destructive"],
    allow_text: true,
  });

const item = (over: Partial<InboxItem> = {}): InboxItem => ({
  id: "I-1",
  goal_id: "G-0002",
  goal_title: "Fix the cart total",
  kind: "paused",
  title: "Paused: stopped without submitting",
  subject: "Stopped without submitting",
  body: "",
  options: ["Resume", "Ask it to summarise", "Abandon"],
  tones: ["primary", "neutral", "destructive"],
  allow_text: true,
  created_at: Date.now() - 60_000,
  urgency: 1,
  snoozed_until: null,
  ...over,
});

describe("DecisionCard", () => {
  beforeEach(() => invoked.splice(0));

  it("shows the kind in the strip and only the subject as the question", () => {
    render(() => <DecisionCard item={item()} />);
    expect(screen.getByText("Paused")).toBeTruthy();
    expect(screen.getByText("Stopped without submitting")).toBeTruthy();
    expect(screen.queryByText(/^Paused:/)).toBeNull();
  });

  // Review 23 (not covered): what you typed went with the card when you opened another view. Review 24 (record only 4):
  // it is the item's, not its words': another item of the same goal, kind and words open beside it has a box of its
  // own (the store hands a replaced item's words to the item that replaced it, `lib/__tests__/drafts.test.ts`).
  it("keeps what you typed and did not send for the card's return, its own and no other item's, until an answer goes", async () => {
    const box = () => screen.getByRole("textbox") as HTMLTextAreaElement;
    const subject = "Stopped twice without submitting";
    const first = render(() => <DecisionCard item={item({ id: "I-7", subject })} />);
    fireEvent.input(box(), { target: { value: "check the tax first" } });
    first.unmount();
    const back = render(() => <DecisionCard item={item({ id: "I-7", subject })} />);
    expect(box().value).toBe("check the tax first");
    back.unmount();
    const twin = render(() => <DecisionCard item={item({ id: "I-8", subject })} />);
    expect(box().value, "another item of the same words has a box of its own").toBe("");
    twin.unmount();
    const other = render(() => <DecisionCard item={item({ id: "I-9", subject: "Another reason" })} />);
    expect(box().value, "another item's box is its own").toBe("");
    other.unmount();
    // A choice sent from the keyboard, the card not in view: the words go with it.
    expect(await chooseOption(item({ id: "I-7", subject }), 0)).toBe(true);
    const chosen = render(() => <DecisionCard item={item({ id: "I-7", subject })} />);
    expect(box().value, "a choice sent, the words are gone").toBe("");
    // A reply sent from the card: its words go too.
    fireEvent.input(box(), { target: { value: "use the order id" } });
    fireEvent.click(screen.getByRole("button", { name: /^Reply/ }));
    await vi.waitFor(() => expect(invoked.map((i) => i.cmd)).toEqual(["answer", "answer"]));
    await new Promise((r) => setTimeout(r, 0));
    chosen.unmount();
    render(() => <DecisionCard item={item({ id: "I-7", subject })} />);
    expect(box().value, "a reply sent, the words are gone").toBe("");
  });

  it("gives each option the tone the supervisor chose", () => {
    render(() => <DecisionCard item={item()} />);
    expect(screen.getByText("Resume").closest("button")!.className).toContain("btn-primary");
    expect(screen.getByText("Ask it to summarise").closest("button")!.className).toContain("btn-default");
    expect(screen.getByText("Abandon").closest("button")!.className).toContain("btn-danger");
  });

  it("sends a plain option on the first press", async () => {
    render(() => <DecisionCard item={item()} />);
    fireEvent.click(screen.getByText("Resume"));
    await Promise.resolve();
    expect(invoked.map((i) => i.cmd)).toEqual(["answer"]);
    expect(invoked[0].args).toEqual({ inboxId: "I-1", response: "Resume", note: "" });
  });

  it("arms a destructive option on the first press and sends on the second", async () => {
    vi.useFakeTimers();
    try {
      render(() => <DecisionCard item={item()} />);
      const abandon = screen.getByText("Abandon").closest("button")!;
      fireEvent.click(abandon);
      await Promise.resolve();
      expect(invoked).toHaveLength(0);
      expect(abandon.textContent).toMatch(/Press again/);
      fireEvent.click(abandon);
      await Promise.resolve();
      expect(invoked.map((i) => i.cmd)).toEqual(["answer"]);
      expect(invoked[0].args).toEqual({ inboxId: "I-1", response: "Abandon", note: "" });
    } finally {
      vi.useRealTimers();
    }
  });

  it("arms and sends the same way when the card has stood for a minute before the press", async () => {
    vi.useFakeTimers();
    try {
      render(() => <DecisionCard item={item({ id: "I-3" })} />);
      vi.setSystemTime(Date.now() + 60_000);
      const abandon = screen.getByText("Abandon").closest("button")!;
      fireEvent.click(abandon);
      await Promise.resolve();
      expect(abandon.classList.contains("armed")).toBe(true);
      expect(invoked).toHaveLength(0);
      fireEvent.click(abandon);
      await Promise.resolve();
      expect(invoked.map((i) => i.cmd)).toEqual(["answer"]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("disarms after two seconds", async () => {
    vi.useFakeTimers();
    try {
      render(() => <DecisionCard item={item({ id: "I-2" })} />);
      const abandon = screen.getByText("Abandon").closest("button")!;
      fireEvent.click(abandon);
      await Promise.resolve();
      vi.advanceTimersByTime(ARM_MS + 100);
      fireEvent.click(abandon);
      await Promise.resolve();
      expect(invoked).toHaveLength(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows the agent's submit summary on a ready-to-accept card as a claim, and nothing when there is none", () => {
    const ready = (body: string) => item({ id: `R-${body.length}`, kind: "review_ready", subject: "Fix the cart total", options: [], tones: [], allow_text: false, body });
    const { unmount } = render(() => <DecisionCard item={ready("Multiply price by quantity in total()")} />);
    expect(screen.getByText("Multiply price by quantity in total()").closest(".claim")).not.toBeNull();
    expect(screen.getByText("Agent claim:")).toBeTruthy();
    unmount();
    const { container } = render(() => <DecisionCard item={ready("  ")} />);
    expect(container.querySelector(".claim")).toBeNull();
  });

  it("marks a dependency-network decision as a security decision and sets its machine tail apart from the prose", () => {
    render(() => (
      <DecisionCard
        item={item({
          kind: "paused",
          subject: "The agent changed dependencies; verification setup needs the network",
          body: "The agent changed package.json. Setup failed offline.\nnpm ERR! code ENOTFOUND",
        })}
      />
    ));
    expect(screen.getByText(/Setup failed offline/).className).toContain("decision-body");
    expect(screen.getByText(/npm ERR!/).className).toContain("output-tail");
    expect(screen.getByText(/security decision/)).toBeTruthy();
    expect(screen.getByText("Open changes")).toBeTruthy();
  });

  it("does not repeat an assumption's subject as its body", () => {
    render(() => <DecisionCard item={item({ kind: "assumption", subject: "quantities are always 1", body: "quantities are always 1", options: ["Approve", "Reject"], tones: ["primary", "neutral"] })} />);
    expect(screen.getAllByText("quantities are always 1")).toHaveLength(1);
  });

  it("sets a failing check's name as a machine value and keeps the explanation as prose", () => {
    // As the supervisor sends it: the machine value the subject starts with, whole here (`code`).
    const subject = "test (ubuntu-latest, node 22)";
    render(() => <DecisionCard item={item({ kind: "ci_failed", subject, code: subject, body: "You can send the failing check to the agent.", options: ["Send to the agent", "Leave it"], tones: ["primary", "neutral"] })} />);
    expect(screen.getByText("test (ubuntu-latest, node 22)").className).toContain("code-val");
    expect(screen.getByText(/send the failing check/).className).not.toContain("code-val");
  });

  // Review 24 (record only 11): two failing checks, as the store sends them in each language: each name its own code, the
  // mark between them the question's own, ", " or "、", standing in the code as as many line breaks.
  it("sets each failing check's name as code and the list mark between them as the question's own, in either language", () => {
    for (const [subject, code] of [
      ["lint, test (ubuntu-latest, node 22)", "lint\n\ntest (ubuntu-latest, node 22)"],
      ["lint、test (ubuntu-latest, node 22)", "lint\ntest (ubuntu-latest, node 22)"],
    ]) {
      const { container, unmount } = render(() => <DecisionCard item={item({ kind: "ci_failed", subject, code, body: "", options: ["Leave it"], tones: ["neutral"] })} />);
      const question = container.querySelector(".decision-question")!;
      expect(question.textContent).toBe(subject);
      expect([...question.querySelectorAll(".code-val")].map((c) => c.textContent)).toEqual(["lint", "test (ubuntu-latest, node 22)"]);
      unmount();
    }
  });

  // The same card given a new item (the language changed; a stall said again of another call) reads the new question
  // from its start: the code's place is worked out whole each time, never carried on from the last.
  it("reads a new item's question from its start when the same card is given it", () => {
    const [shown, show] = createSignal(item({ kind: "ci_failed", subject: "lint, test (ubuntu-latest, node 22)", code: "lint\n\ntest (ubuntu-latest, node 22)", body: "", options: ["Leave it"], tones: ["neutral"] }));
    const { container } = render(() => <DecisionCard item={shown()} />);
    const question = () => container.querySelector(".decision-question")!;
    const codes = () => [...question().querySelectorAll(".code-val")].map((c) => c.textContent);
    show({ ...shown(), subject: "lint、test (ubuntu-latest, node 22)", code: "lint\ntest (ubuntu-latest, node 22)" });
    expect(question().textContent).toBe("lint、test (ubuntu-latest, node 22)");
    expect(codes()).toEqual(["lint", "test (ubuntu-latest, node 22)"]);
    show({ ...shown(), kind: "stalled", subject: "pnpm test (bash) failed 4 times in a row", code: "pnpm test" });
    expect(question().textContent).toBe("pnpm test (bash) failed 4 times in a row");
    expect(codes()).toEqual(["pnpm test"]);
  });

  // Review 22 (record only): "pnpm test (bash) failed 4 times in a row" set the command in the words' face.
  it("sets a stalled call's command as a machine value and the words after it as words", () => {
    const { container } = render(() => (
      <DecisionCard item={item({ kind: "stalled", subject: "pnpm test (bash) failed 4 times in a row", code: "pnpm test", body: "", options: ["Keep waiting", "Pause"], tones: ["neutral", "neutral"] })} />
    ));
    const question = container.querySelector(".decision-question")!;
    expect(question.textContent).toBe("pnpm test (bash) failed 4 times in a row");
    expect([...question.querySelectorAll(".code-val")].map((c) => c.textContent)).toEqual(["pnpm test"]);
    expect(question.className).not.toContain("code-val");
  });

  it("offers to put a decision aside", async () => {
    render(() => <DecisionCard item={item()} />);
    expect(screen.getByLabelText("Remind me later")).toBeTruthy();
  });

  it("splits a held-out body into the sentence, the failing names and one block per failed criterion, output intact", () => {
    const { prose, failures } = heldOutParts(HELD_OUT_BODY);
    expect(prose).toMatch(/^Every visible criterion passed/);
    expect(prose).not.toContain("Failing in");
    expect(failures).toHaveLength(1);
    expect(failures[0]).toMatchObject({ id: "C2", title: "Rounding edge cases", names: ["total rounds half-cents up", "applies tax once"] });
    expect(failures[0].tail).toContain("AssertionError");
    expect(failures[0].tail).not.toContain("Failing in");
    // A middle dot inside the output does not start a new block.
    expect(heldOutParts("Sentence.\n\nC1 · One\nsome · output\n\nC3 · Three\nmore").failures.map((f) => f.id)).toEqual(["C1", "C3"]);
    // The Chinese line is read the same way; names with no output block still get a row.
    expect(heldOutParts("句子。\n\nC2 失败的测试：甲、乙").failures).toEqual([{ id: "C2", title: "", tail: "", names: ["甲", "乙"] }]);
  });

  it("makes the hint the way out of a held-out failure: the field comes first and sends as a note, the output is marked for you only, and showing the agent is a plain second choice", async () => {
    const { container } = render(() => <DecisionCard item={heldOutItem()} />);
    const held = container.querySelector(".heldout")!;
    expect(held).not.toBeNull();
    expect(held.textContent).toContain("For you only");
    expect(held.querySelector(".output-tail")!.textContent).toContain("AssertionError");
    expect(screen.getByText("Rounding edge cases")).toBeTruthy();
    // The failing tests are named as machine values, before the output.
    const names = [...held.querySelectorAll(".heldout-names code")].map((el) => el.textContent);
    expect(names).toEqual(["total rounds half-cents up", "applies tax once"]);
    expect(screen.getByText("Tell the agent only which tests failed").closest("button")!.className).toContain("btn-default");
    // Order: the output, then the hint field, then the agent-facing options.
    const main = container.querySelector(".decision-main")!;
    const order = [...main.children].map((el) => el.className.split(" ")[0]);
    expect(order.indexOf("heldout")).toBeLessThan(order.indexOf("decision-text"));
    expect(order.indexOf("decision-text")).toBeLessThan(order.indexOf("decision-actions"));
    const send = screen.getByText("Send the hint and resume").closest("button")!;
    expect(send.className).toContain("btn-primary");
    expect(send.disabled).toBe(true);
    expect(screen.getByText(/Show the agent the failure/).closest("button")!.className).toContain("btn-default");
    expect(screen.getByText("Abandon this goal").closest("button")!.className).toContain("btn-danger");
    expect(screen.getByText(/only the names of what failed, keeps the tests hidden/)).toBeTruthy();
    const area = screen.getByPlaceholderText(/A hint for the agent/) as HTMLTextAreaElement;
    fireEvent.input(area, { target: { value: "Half-cents round up" } });
    fireEvent.click(send);
    await Promise.resolve();
    expect(invoked.map((i) => i.cmd)).toEqual(["answer"]);
    expect(invoked[0].args).toEqual({ inboxId: "H-1", response: "Half-cents round up", note: "" });
  });

  it("says a sandbox refusal is an environment problem before its details, keeps the sentences as prose and the refused path in the machine tail", () => {
    const body = [
      "Tower tried the acceptance criteria on your own code in the verification sandbox, and they cannot run there, so the agent's work could not be verified either. Fix it, then retry.",
      "",
      "The sandbox refused something the command `npm test` of C1 needed (exit code 255). This is not a test failure: check the refused path below and add it to the project settings if it belongs.",
      "sandbox-exec: deny(1) file-read-data /Users/you/node_modules/.bin",
      "sh: 1: node: Operation not permitted",
    ].join("\n");
    const parts = bodyParts(item({ id: "E-1", goal_id: "G-0004", subject: "Could not prepare the workspace or start the engine", body, options: ["Retry", "Abandon this goal"], tones: ["primary", "destructive"] }));
    expect(parts.prose).toMatch(/This is not a test failure.*if it belongs\.$/s);
    expect(parts.tail).toBe("sandbox-exec: deny(1) file-read-data /Users/you/node_modules/.bin\nsh: 1: node: Operation not permitted");
    const { container } = render(() => <DecisionCard item={item({ id: "E-1", goal_id: "G-0004", subject: "Could not prepare the workspace or start the engine", body, options: ["Retry", "Abandon this goal"], tones: ["primary", "destructive"] })} />);
    const main = container.querySelector(".decision-main")!;
    const order = [...main.children].map((el) => el.className.split(" ").find((c) => c.startsWith("decision-")));
    expect(order.indexOf("decision-caution")).toBeLessThan(order.indexOf("decision-body"));
    expect(container.querySelector(".decision-env .result-env")).not.toBeNull();
    expect(container.querySelector(".decision-env")!.textContent).toContain("not a test failure");
    expect(container.querySelector(".decision-tail")!.textContent).toContain("/Users/you/node_modules/.bin");
    expect(container.querySelector(".mark-danger")).toBeNull();
    // The sentence's `npm test` is a machine value, not backticks in prose.
    const prose = container.querySelector(".decision-body")!;
    expect(prose.textContent).not.toContain("`");
    expect(prose.querySelector("code.code-val")!.textContent).toBe("npm test");
    // The refused path is lifted out as the line to act on, with the way to the project's settings, the command's field in focus.
    const refused = container.querySelector(".decision-refused")!;
    expect(refused.querySelector(".code-val")!.textContent).toBe("/Users/you/node_modules/.bin");
    const link = refused.querySelector("button")!;
    expect(link.textContent).toBe("Settings for shop");
    fireEvent.click(link);
    expect(nav.route()).toEqual({ name: "settings" });
    expect(nav.takeProjectField("p1")).toBe("test");
    expect(nav.takeProjectField("p1")).toBeNull();
  });

  it("reads the refused paths out of the sandbox's lines, once each", () => {
    expect(refusedPaths("npm ERR! code 255\nsandbox-exec: deny(1) file-read-data /a/b\nsandbox-exec: deny(1) file-write-create /c\ndeny(1) file-read-data /a/b")).toEqual(["/a/b", "/c"]);
    expect(refusedPaths("✖ failed")).toEqual([]);
  });

  it("says 'not a test failure' once: the environment line has it, so the supervisor's sentence drops it, in both languages", () => {
    expect(withoutEnvAside("The sandbox refused something the command `npm test` of C1 needed (exit code 1). This is not a test failure.")).toBe(
      "The sandbox refused something the command `npm test` of C1 needed (exit code 1).",
    );
    expect(withoutEnvAside("C1 的命令 `npm test` 在验证沙箱里被拒绝访问了它需要的东西（退出码 1）。这不是测试失败。")).toBe("C1 的命令 `npm test` 在验证沙箱里被拒绝访问了它需要的东西（退出码 1）。");
  });

  it("does not repeat the PR reading on the goal's own page", () => {
    const ci = item({ kind: "ci_failed", subject: "test (ubuntu-latest, node 22)", body: "", options: ["Send to the agent", "Leave it"], tones: ["primary", "neutral"] });
    const { container, unmount } = render(() => <DecisionCard item={ci} />);
    // In a list the strip names the goal; on the goal page (showGoal=false) neither the goal nor its PR is said again.
    expect(container.querySelector(".decision-head .link-quiet")).not.toBeNull();
    unmount();
    const { container: own } = render(() => <DecisionCard item={ci} showGoal={false} />);
    expect(own.querySelector(".decision-head .link-quiet")).toBeNull();
    expect(own.querySelector(".decision-head .pr-line")).toBeNull();
  });
});
