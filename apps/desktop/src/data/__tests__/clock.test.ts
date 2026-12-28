// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";

import { now } from "../clock";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("goes once a second, stands still while the window is hidden, and is right as soon as it can be seen", () => {
  vi.useFakeTimers({ now: 0, shouldClearNativeTimers: true });
  const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(false);
  const hide = (is: boolean) => (hidden.mockReturnValue(is), document.dispatchEvent(new Event("visibilitychange")));
  hide(false);
  vi.advanceTimersByTime(3000);
  expect(now()).toBe(3000);
  hide(true);
  vi.advanceTimersByTime(60_000);
  expect(now()).toBe(3000);
  hide(false);
  expect(now()).toBe(63_000);
  vi.advanceTimersByTime(1000);
  expect(now()).toBe(64_000);
});
