/**
 * Typed bridge to the supervisor. Every call maps to one Tauri command; the
 * renderer never computes authoritative state.
 */
import { invoke as call, type InvokeArgs } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { Contract } from "../gen/Contract";
import type { ContractIssue } from "../gen/ContractIssue";
import type { Envelope } from "../gen/Envelope";
import type { EnvironmentStatus } from "../gen/EnvironmentStatus";
import type { GoalDetail } from "../gen/GoalDetail";
import type { GoalSummary } from "../gen/GoalSummary";
import type { ModelInfo } from "../gen/ModelInfo";
import type { NewGoalInput } from "../gen/NewGoalInput";
import type { OpenTarget } from "../gen/OpenTarget";
import type { ProjectPatch } from "../gen/ProjectPatch";
import type { ProjectView } from "../gen/ProjectView";
import type { RemoteInfo } from "../gen/RemoteInfo";
import type { PushStatus } from "../gen/PushStatus";
import type { AttachmentRef } from "../gen/AttachmentRef";
import type { CalibrationRow } from "../gen/CalibrationRow";
import type { EngineDescriptor } from "../gen/EngineDescriptor";
import type { HoldoutDraft } from "../gen/HoldoutDraft";
import type { MemoryProposal } from "../gen/MemoryProposal";
import type { MergeQueueCheckResult } from "../gen/MergeQueueCheckResult";
import type { MergeQueueEntry } from "../gen/MergeQueueEntry";
import type { NewScheduledGoalInput } from "../gen/NewScheduledGoalInput";
import type { ProposalStatus } from "../gen/ProposalStatus";
import type { SandboxPosture } from "../gen/SandboxPosture";
import type { ScheduledGoal } from "../gen/ScheduledGoal";
import type { Snapshot } from "../gen/Snapshot";
import type { SnapshotPoint } from "../gen/SnapshotPoint";
import type { StorageInventory } from "../gen/StorageInventory";
import type { UpdateCheckResult } from "../gen/UpdateCheckResult";
import type { UpdateScheduledGoalInput } from "../gen/UpdateScheduledGoalInput";
import { noteDetail } from "../lib/discounted";
import type { ReviewComment } from "../gen/ReviewComment";
import type { ReviewView } from "../gen/ReviewView";
import type { Settings } from "../gen/Settings";
import type { TraceEntry } from "../gen/TraceEntry";

let goalGone: (id: string) => void = () => {};
/** `fn` hears of a goal a command named and the supervisor does not have. */
export const onGoalGone = (fn: (id: string) => void) => void (goalGone = fn);

const invoke = <T>(cmd: string, args?: InvokeArgs): Promise<T> =>
  call<T>(cmd, args).catch((e) => {
    // The store's own words (`StoreError::NotFound`): an error has no kind yet.
    const id = /^goal (\S+) not found$/.exec(errorText(e))?.[1];
    if (id) goalGone(id);
    throw e;
  });

export const api = {
  startupRoute: () => invoke<string | null>("startup_route"),
  /** Everything the store keeps, and the number of the latest update in it. */
  snapshot: () => invoke<Snapshot>("snapshot"),
  environment: () => invoke<EnvironmentStatus>("environment"),
  projects: () => invoke<ProjectView[]>("projects"),
  addProject: (path: string) => invoke<ProjectView>("add_project", { path }),
  updateProject: (id: string, patch: ProjectPatch) => invoke<ProjectView>("update_project", { id, patch }),
  setProjectLoopback: (id: string, open: boolean) => invoke<ProjectView>("set_project_loopback", { id, open }),
  push: (id: string, openPr: boolean) => invoke<string | null>("push", { id, openPr }),
  openWorkspace: (id: string, target: OpenTarget) => invoke<void>("open_workspace", { id, target }),
  removeProject: (id: string) => invoke<void>("remove_project", { id }),

  // Read through `noteDetail`, so every glyph of a goal with a pass that is not evidence learns it.
  goal: (id: string) => invoke<GoalDetail>("goal", { id }).then(noteDetail),
  markViewed: (id: string) => invoke<void>("mark_viewed", { id }),
  trace: (id: string, before: number | null, limit: number) =>
    invoke<TraceEntry[]>("trace", { id, before, limit }),
  review: (id: string, since: string | null = null) => invoke<ReviewView>("review", { id, since }),
  openFile: (id: string, path: string, line: number | null) => invoke<void>("open_file", { id, path, line }),
  /** One whole file on the base side (`old`) or in the reviewed snapshot; null when absent on that side. */
  fileText: (id: string, path: string, old: boolean, pin: string | null, edit: boolean) =>
    invoke<string | null>("file_text", { id, path, old, pin, edit }),

  settings: () => invoke<Settings>("settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  /** Opens Terminal running Pi, where `/login` connects a model account. */
  openPiLogin: () => invoke<void>("open_pi_login"),
  /** Re-runs the project's test command on its base branch. */
  checkProject: (id: string) => invoke<void>("check_project", { id }),
  models: () => invoke<ModelInfo[]>("models"),
  validateContract: (contract: Contract) => invoke<ContractIssue[]>("validate_contract", { contract }),

  createGoal: (input: NewGoalInput) => invoke<GoalSummary>("create_goal", { input }),
  /** A demo repository and goal on the bundled demo engine; needs Node.js, no Pi or credentials. */
  startDemo: () => invoke<GoalSummary>("start_demo"),
  quickGoal: (projectId: string, intent: string) => invoke<GoalSummary>("quick_goal", { projectId, intent }),
  updateDraft: (id: string, title: string, contract: Contract) =>
    invoke<void>("update_draft", { id, title, contract }),
  ratify: (id: string) => invoke<void>("ratify", { id }),
  amendContract: (id: string, contract: Contract) => invoke<void>("amend_contract", { id, contract }),

  pause: (id: string) => invoke<void>("pause", { id }),
  resume: (id: string) => invoke<void>("resume", { id }),
  abandon: (id: string) => invoke<void>("abandon", { id }),
  steer: (id: string, text: string, queue?: boolean) =>
    invoke<string>("steer", queue ? { id, text, queue } : { id, text }),
  /** `note` is what you wrote beside the option; the supervisor refuses it where no agent would read it. */
  answer: (inboxId: string, response: string, note = "") => invoke<void>("answer", { inboxId, response, note }),
  /** Approves or rejects an assumption, with a note to the agent either way. */
  answerAssumption: (inboxId: string, approved: boolean, note: string) =>
    invoke<void>("answer_assumption", { inboxId, approved, note }),
  retryVerify: (id: string) => invoke<void>("retry_verify", { id }),
  requestChanges: (id: string, summary: string, comments: ReviewComment[]) =>
    invoke<void>("request_changes", { id, summary, comments }),
  accept: (id: string) => invoke<string>("accept", { id }),
  /** Refused with `{ unaccepted }`, what would be lost, until `unaccepted` says you were told (lib/native `toldFirst`). */
  archive: (id: string, unaccepted: boolean) => invoke<void>("archive", { id, unaccepted }),
  checkIntegration: () => invoke<void>("check_integration"),
  humanCheck: (id: string, criterion: string, checked: boolean) =>
    invoke<void>("human_check", { id, criterion, checked }),
  removeWorkspace: (id: string, unaccepted: boolean) => invoke<void>("remove_workspace", { id, unaccepted }),
  reviewClaim: (id: string, claimId: string, approved: boolean, note: string) =>
    invoke<void>("review_claim", { id, claimId, approved, note }),
  /** Undoes hunk `hunk` (0-based, in ReviewView order) of `path` in the workspace; paused or in review only. */
  revertHunk: (id: string, path: string, hunk: number) => invoke<void>("revert_hunk", { id, path, hunk }),
  /** Puts the workspace back to where run `runNo` started; paused or in review only. */
  rollback: (id: string, runNo: number) => invoke<void>("rollback", { id, runNo }),
  /** Restores the workspace to just before the latest rollback. */
  undoRollback: (id: string) => invoke<void>("undo_rollback", { id }),
  /** Writes one workspace file with your text (an edit in review); paused or in review only. */
  writeFile: (id: string, path: string, text: string) => invoke<void>("write_file", { id, path, text }),
  /** Hides a decision until `until` (ms since the epoch); null brings it back. */
  snooze: (inboxId: string, until: number | null) => invoke<void>("snooze", { inboxId, until }),

  /** How to open the phone page: links (Tailscale first), a QR code, whether the transport is encrypted. */
  remoteInfo: () => invoke<RemoteInfo>("remote_info"),
  /** A new pairing token: every phone has to pair again. */
  resetRemoteToken: () => invoke<void>("reset_remote_token"),
  testPush: () => invoke<void>("test_push"),
  setGitIdentity: (name: string, email: string, projectId?: string) =>
    invoke<void>("set_git_identity", { name, email, projectId: projectId ?? null }),
  pushStatus: () => invoke<PushStatus | null>("push_status"),
  /** A `look` criterion's screenshot as a PNG data URL, or null when the file is gone. */
  lookImage: (file: string) => invoke<string | null>("look_image", { file }),

  /** Per-goal interface state (viewed files, draft comments, last reviewed pin), kept in SQLite. */
  uiState: (id: string) => invoke<Record<string, string>>("ui_state", { id }),
  setUiState: (id: string, key: string, value: string | null) => invoke<void>("set_ui_state", { id, key, value }),

  // ---- Review timeline & multimodal attachments ----
  compareSnapshots: (id: string, fromRev: string, toRev: string) =>
    invoke<ReviewView>("compare_snapshots", { id, fromRev, toRev }),
  listSnapshots: (id: string) => invoke<SnapshotPoint[]>("list_snapshots", { id }),
  saveAttachment: (goalId: string, name: string, dataBase64: string) =>
    invoke<AttachmentRef>("save_attachment", { goalId, name, dataBase64 }),
  attachmentDataUrl: (goalId: string, path: string) =>
    invoke<string | null>("attachment_data_url", { goalId, path }),
  deleteAttachment: (goalId: string, attachmentId: string) =>
    invoke<void>("delete_attachment", { goalId, attachmentId }),
  workspaceFiles: (id: string) => invoke<string[]>("workspace_files", { id }),

  // ---- Learning: Memory ratification queue & Calibration scoreboard ----
  memoryProposals: (status: ProposalStatus | null = null) =>
    invoke<MemoryProposal[]>("memory_proposals", { status }),
  approveProposal: (id: string, editedText: string | null = null, confirmedPhrase: string | null = null) =>
    invoke<MemoryProposal>("approve_proposal", { id, editedText, confirmedPhrase }),
  rejectProposal: (id: string, reason = "") => invoke<void>("reject_proposal", { id, reason }),
  calibrationRows: (projectId: string | null = null) =>
    invoke<CalibrationRow[]>("calibration_rows", { projectId }),

  // ---- Operations: Scheduled goals, Merge queue & Storage ----
  scheduledGoals: () => invoke<ScheduledGoal[]>("scheduled_goals"),
  createScheduledGoal: (input: NewScheduledGoalInput) => invoke<ScheduledGoal>("create_scheduled_goal", { input }),
  updateScheduledGoal: (id: string, input: UpdateScheduledGoalInput) =>
    invoke<ScheduledGoal>("update_scheduled_goal", { id, input }),
  toggleScheduledGoal: (id: string, enabled: boolean) =>
    invoke<ScheduledGoal>("toggle_scheduled_goal", { id, enabled }),
  deleteScheduledGoal: (id: string) => invoke<void>("delete_scheduled_goal", { id }),
  runScheduledGoalNow: (id: string) => invoke<GoalSummary>("run_scheduled_goal_now", { id }),

  mergeQueue: (projectId: string | null = null) => invoke<MergeQueueEntry[]>("merge_queue", { projectId }),
  enqueueMerge: (goalId: string) => invoke<MergeQueueEntry>("enqueue_merge", { goalId }),
  reorderMergeQueue: (projectId: string, goalIds: string[]) =>
    invoke<MergeQueueEntry[]>("reorder_merge_queue", { projectId, goalIds }),
  removeFromMergeQueue: (goalId: string) => invoke<void>("remove_from_merge_queue", { goalId }),
  checkMergeQueue: (projectId: string | null = null) =>
    invoke<MergeQueueCheckResult>("check_merge_queue", { projectId }),
  reverifyMergeQueueEntry: (goalId: string) => invoke<void>("reverify_merge_queue_entry", { goalId }),

  storageInventory: () => invoke<StorageInventory>("storage_inventory"),
  reclaimStorage: (goalIds: string[]) => invoke<number>("reclaim_storage", { goalIds }),

  // ---- Engine descriptors, Sandbox posture, Updater & Holdout drafts ----
  engines: () => invoke<EngineDescriptor[]>("engines"),
  sandboxPosture: () => invoke<SandboxPosture>("sandbox_posture"),
  checkForUpdates: () => invoke<UpdateCheckResult>("check_for_updates"),
  installUpdate: () => invoke<void>("install_update"),
  generateHoldoutDrafts: (projectId: string, intent: string) =>
    invoke<HoldoutDraft[]>("generate_holdout_drafts", { projectId, intent }),
  ratifyHoldoutDraft: (projectId: string, filename: string, code: string) =>
    invoke<string>("ratify_holdout_draft", { projectId, filename, code }),
};

export function onUpdate(handler: (e: Envelope) => void): Promise<UnlistenFn> {
  return listen<Envelope>("tower://update", (e) => handler(e.payload));
}

/** A route to open (`goal/G-0003`), sent when a notification brings Tower to the front. */
export function onOpen(handler: (route: string) => void): Promise<UnlistenFn> {
  return listen<string>("tower://open", (e) => handler(e.payload));
}

/** Errors from commands arrive as plain strings. */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
