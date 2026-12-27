import type { Settings } from "../gen/Settings";
import type { Snapshot } from "../gen/Snapshot";

/** The snapshot of a supervisor that has nothing yet. */
export const emptySnapshot = (): Snapshot => ({
  rev: 0,
  goals: [],
  inbox: [],
  snoozed: [],
  projects: [],
  settings: { language: "en" } as Settings,
  desk: { env: null, sandbox: null, engines: [], phone: null, push: null },
  counts: { rev: 0, proposals: 0, conflicts: 0, missed: 0 },
});
