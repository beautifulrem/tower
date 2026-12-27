import { describe, expect, it } from "vitest";

import { ime } from "../keys";

const key = (init: KeyboardEventInit & { keyCode?: number }, at?: number) => {
  const e = new KeyboardEvent("keydown", init);
  if (at !== undefined) Object.defineProperty(e, "timeStamp", { value: at });
  return e;
};
const compositionEndsAt = (at: number) => {
  const e = new CompositionEvent("compositionend", { bubbles: true });
  Object.defineProperty(e, "timeStamp", { value: at });
  document.body.dispatchEvent(e);
};

describe("a key the input method takes", () => {
  it("is any key while text is being composed", () => {
    expect(ime(key({ key: "Enter", isComposing: true }))).toBe(true);
  });

  it("is the key that ends a composition in WebKit: isComposing is false by then, its code still 229", () => {
    expect(ime(key({ key: "Enter", keyCode: 229 }))).toBe(true);
    expect(ime(key({ key: "Escape", keyCode: 229 }))).toBe(true);
  });

  it("is a key within 50 ms of the text landing, and none after", () => {
    compositionEndsAt(1000);
    expect(ime(key({ key: "Enter", keyCode: 13 }, 1049))).toBe(true);
    expect(ime(key({ key: "Enter", keyCode: 13 }, 1050))).toBe(false);
  });

  it("is no ordinary key", () => {
    for (const [k, keyCode] of [["Enter", 13], ["Escape", 27], ["a", 65]] as const) expect(ime(key({ key: k, keyCode }, 9000))).toBe(false);
  });
});
