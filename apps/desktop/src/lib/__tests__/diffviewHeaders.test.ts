import { expect, it } from "vitest";

import type { DiffFile } from "../../gen/DiffFile";
import { gapsOf } from "../diffview";

const file = (over: Partial<DiffFile>): DiffFile => ({ path: "a.sh", old_path: null, status: "modified", additions: 0, deletions: 0, binary: false, hunks: [], ...over });

// As `tower_git::parse_diff` reads git's headers when no line of the file changed.
it.each([
  ["only renamed", file({ status: "renamed", old_path: "b.sh" })],
  ["only its mode", file({})],
  ["binary", file({ binary: true })],
  ["empty and new", file({ status: "added" })],
])("a file without hunks hides nothing between them: %s", (_, f) => {
  expect(gapsOf(f, null)).toEqual([]);
  expect(gapsOf(f, 12)).toEqual([]);
});
