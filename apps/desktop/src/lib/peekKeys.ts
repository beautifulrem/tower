import type { GoalSummary } from "../gen/GoalSummary";
import { api } from "../data/api";
import { act, state } from "../data/store";
import { t } from "./i18n";
import { useKeys } from "./keys";
import { go } from "./nav";
import { reviewEach } from "./reviewQueue";

/** The same commands while the first drawer loads and once it opens. */
export function usePeekKeys(props: { goalId: string; onClose: () => void }) {
  const g = (): GoalSummary | undefined => state.goals[props.goalId];
  const canPause = () => g()?.state === "running";
  const canToggle = () => g()?.state === "running" || g()?.state === "paused";
  const canReview = () => !!g()?.diffstat?.files;
  const toggleRun = () => { const s = g(); if (s) void act(() => (s.state === "running" ? api.pause(s.id) : api.resume(s.id))); };
  // The id first: closing unmounts the drawer, and its props die with it.
  const openTo = (name: "goal" | "review") => {
    const id = props.goalId;
    props.onClose();
    go({ name, id });
  };

  useKeys(
    [
      { key: "escape", run: props.onClose, inInputs: true },
      { key: "space", run: props.onClose, desc: () => t("common.close") },
      { key: "p", run: toggleRun, when: canToggle, desc: () => t(canPause() ? "goal.pause" : "goal.purposeResume") },
      { key: "r", run: () => canReview() && openTo("review"), when: canReview, desc: () => t("goal.review") },
      { key: "enter", run: () => openTo("goal"), desc: () => t("review.openGoal") },
      // The board's ⇧R, from inside the peek too: close it and start the review queue.
      { key: "shift+r", run: () => (props.onClose(), reviewEach()), desc: () => t("inbox.reviewAll") },
    ],
    () => t("peek.scope"),
    { modal: true },
  );

  return { canPause, canToggle, canReview, toggleRun, openTo };
}
