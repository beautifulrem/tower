import { describe, expect, it } from "vitest";

import { nextGoal } from "../nextItem";

describe("the next goal that needs you", () => {
  it("goes to each goal once and round again, however many things one waits for", () => {
    const waiting = ["A", "B", "A"];
    expect(nextGoal(waiting, "A", [])).toBe("B");
    expect(nextGoal(waiting, "B", [])).toBe("A");
    expect(nextGoal(["A", "A", "B"], "A", [])).toBe("B");
    expect(nextGoal(waiting, undefined, [])).toBe("A");
    expect(nextGoal([], "A", ["A"])).toBeUndefined();
  });

  it("goes on after the goal in view when that has just left the list", () => {
    expect(nextGoal(["A", "C"], "B", ["A", "B", "C"])).toBe("C");
    expect(nextGoal(["A", "D"], "B", ["A", "B", "C", "D"])).toBe("D");
    expect(nextGoal(["A", "B"], "C", ["A", "B", "C"])).toBe("A");
    expect(nextGoal(["B", "A"], "X", ["A", "B"]), "never listed: from the start").toBe("B");
  });
});
