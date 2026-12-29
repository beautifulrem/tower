/**
 * What a page fetches when it is opened: a goal's details, its changes, a list of its own. Fetched again only when the
 * supervisor says it changed (`rev`), and what you see stays until the new answer is here.
 */
import { type Accessor, batch, createComputed, createMemo, createSignal, on, onCleanup, untrack } from "solid-js";

import type { GoalDetail } from "../gen/GoalDetail";
import type { ModelInfo } from "../gen/ModelInfo";
import { locale } from "../lib/i18n";
import { api } from "./api";
import { createStore, reconcile, unwrap } from "./solid";
import { state } from "./store";

export interface Cell<T> {
  /** The last answer. Undefined, and no `error`: not here yet, which is not the same as empty. */
  data: Accessor<T | undefined>;
  /** Why the last read failed. `data` keeps the answer before it, unless that was another range's. */
  error: Accessor<unknown>;
  /** `data` is not the answer to what is asked now: another range, or a read under way or failed. */
  stale: Accessor<boolean>;
  /** Nothing here after 400 ms: time to say that it is being read. */
  late: Accessor<boolean>;
  reload: () => void;
}

interface Options<T> {
  /** The name rows are told apart by, so one that did not change keeps its element. */
  id?: string;
  /** Hold an already displayed answer when a run starts before its replacement arrives. */
  freeze?: Accessor<boolean>;
  /** Instead, for what is too large to be watched line by line: the new answer, with what it shares with the old. */
  share?: (had: T, came: T) => T;
  /** The last answers, shown at once when the page opens again while the new one is on its way. */
  kept?: Map<string, T>;
}

const KEEP = 3;
/** A key's parts: the first names the thing itself, the others the part of it that is asked for. */
export const keyOf = (...parts: (string | null | undefined)[]) => parts.map((p) => p ?? "").join("\n");
const thing = (key: string | undefined) => key?.split("\n")[0];

export function cell<T>(key: Accessor<string | undefined>, rev: Accessor<unknown>, fetch: (key: string) => Promise<T>, options: Options<T> = {}): Cell<T> {
  const { share, kept } = options;
  const [watched, setWatched] = createStore<{ v?: T }>({});
  const [plain, setPlain] = createSignal<T>();
  const data = () => (share ? plain() : watched.v);
  const [error, setError] = createSignal<unknown>();
  const [stale, setStale] = createSignal(true);
  const [waited, setWaited] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const merge = (came: T) => {
    if (share) setPlain((had) => (had === undefined ? came : share(had as T, came)));
    else setWatched("v", reconcile(came as T & object, { key: options.id ?? "id" }) as never);
  };
  const replace = (v: T | undefined) => {
    if (share) setPlain(() => v);
    else (setWatched("v", undefined), setWatched("v", v as never));
  };
  // By language too: the supervisor words what it answers.
  const slot = (k: string) => `${locale()}\n${k}`;
  const keep = (k: string) => {
    if (!kept) return;
    kept.delete(k);
    kept.set(k, (share ? plain() : unwrap(watched).v) as T);
    if (kept.size > KEEP) kept.delete(kept.keys().next().value!);
  };

  /** The one read under way. `again`: it changed meanwhile, so once more when this one is back. */
  let way: { key: string; again: boolean } | undefined;
  /** Which range and language `data` is the answer to. */
  let shown: string | undefined;
  const read = (k: string) => {
    batch(() => (setStale(true), setError(undefined)));
    if (way?.key === k) return void (way.again = true);
    const mine = (way = { key: k, again: false });
    const target = slot(k);
    if (data() === undefined) timer = setTimeout(() => setWaited(true), 400);
    const back = (answer: () => void) => {
      if (way !== mine) return;
      way = undefined;
      clearTimeout(timer);
      if (target === shown && data() !== undefined && options.freeze?.()) return;
      if (mine.again) read(k);
      batch(answer);
    };
    fetch(k).then(
      (v) => back(() => {
        // Reconciliation mutates the store in place. A different slot still owns the old rows.
        if (kept && !share && target !== shown) replace(v);
        else merge(v);
        keep((shown = target));
        setStale(mine.again);
      }),
      (e) => back(() => mine.again || (setError(() => e), shown === target || replace((shown = undefined)))),
    );
  };

  let asked: string | undefined;
  const wanted = createMemo(key);
  const changed = createMemo(rev);
  createComputed(
    on([wanted, changed] as [typeof wanted, typeof changed], () =>
      batch(() => {
        const k = wanted();
        const held = k === undefined ? undefined : kept?.get(slot(k));
        if (k !== asked) {
          way = undefined;
          if (held !== undefined || thing(k) !== thing(asked)) {
            replace(held);
            shown = k === undefined ? undefined : slot(k);
          }
          clearTimeout(timer);
          setWaited(false);
          if (k === undefined) (setStale(true), setError(undefined));
        }
        asked = k;
        if (k !== undefined) read(k);
      }),
    ),
  );
  onCleanup(() => {
    asked = undefined;
    way = undefined;
    clearTimeout(timer);
  });

  return {
    data,
    error,
    stale,
    late: () => waited() && data() === undefined && error() === undefined,
    reload: () => asked !== undefined && untrack(() => read(asked!)),
  };
}

const details = new Map<string, GoalDetail>();
/** When a goal's details, or its changes, may read differently. */
export const detailRev = (id: string) => `${state.goals[id]?.detail_rev} ${locale()}`;
export const goalCell = (id: Accessor<string>) => cell(id, () => detailRev(id()), api.goal, { kept: details });

/** The models the engines offer: listed again only when an engine changed, since listing them starts it. */
export const modelsCell = (): Cell<ModelInfo[]> => cell(() => "models", () => JSON.stringify(state.desk.engines), api.models);
