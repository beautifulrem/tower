/**
 * The goal after `current` among those `waiting` (one entry for each thing one waits for, so a goal can be there
 * twice), and round again. A goal that has just left the list keeps its place in `before`, the list it was last in.
 */
export function nextGoal(waiting: string[], current: string | undefined, before: string[]): string | undefined {
  const order = [...new Set(current !== undefined && !waiting.includes(current) && before.includes(current) ? before : waiting)];
  const from = order.findIndex((id) => id === current) + 1;
  return [...order.slice(from), ...order.slice(0, from)].find((id) => waiting.includes(id));
}
