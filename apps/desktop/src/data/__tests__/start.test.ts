// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { describe, expect, it, vi } from "vitest";

import type { InboxItem } from "../../gen/InboxItem";
import { emptySnapshot } from "../../test/snapshot";

const card: InboxItem = {
  id: "I-9",
  goal_id: "G-0002",
  goal_title: "Add a coupon field",
  kind: "question",
  title: "Which currency?",
  subject: "Which currency?",
  body: "",
  options: ["EUR", "USD"],
  tones: ["primary", "primary"],
  allow_text: false,
  created_at: 5000,
  urgency: 2,
  snoozed_until: null,
};

const asked: string[] = [];

describe("the first load", () => {
  it("keeps a decision card that arrived live while the snapshot was loading", async () => {
    const handlers: Record<string, (e: { payload: unknown }) => void> = {};
    vi.mocked(listen).mockImplementation(async (name, cb) => {
      handlers[name] = cb as (e: { payload: unknown }) => void;
      return () => {};
    });
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      asked.push(cmd);
      if (cmd !== "snapshot") return null;
      await gate;
      return emptySnapshot();
    });
    const { init, state } = await import("../store");
    const loading = init();
    // The snapshot has been read (no cards); while it is on its way, a card arrives.
    await vi.waitFor(() => expect(handlers["tower://update"]).toBeDefined());
    await new Promise((r) => setTimeout(r, 0));
    handlers["tower://update"]({ payload: { rev: 1, update: { type: "inbox", items: [card], snoozed: [] } } });
    release();
    await loading;
    expect(state.loaded).toBe(true);
    expect(state.inbox.map((i) => i.id)).toEqual(["I-9"]);
    expect(asked.sort(), "one request holds all the interface starts from").toEqual(["snapshot", "startup_route"]);
  });
});
