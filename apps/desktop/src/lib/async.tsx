/** Reusable async interaction primitives: single-flight actions, latest-wins loaders, and timed status stamps. */
import { type Accessor, type JSX, Show, createSignal, onCleanup } from "solid-js";

/**
 * Guards an async action so concurrent invocations are ignored while a call is in flight,
 * exposing a reactive `busy` accessor for button states and keyboard guards.
 */
export function useSingleFlight<Args extends unknown[], R>(
  fn: (...args: Args) => Promise<R>,
): { busy: Accessor<boolean>; run: (...args: Args) => Promise<R | undefined> } {
  const [busy, setBusy] = createSignal(false);
  let alive = true;
  onCleanup(() => {
    alive = false;
  });

  const run = async (...args: Args): Promise<R | undefined> => {
    if (!alive || busy()) return;
    setBusy(true);
    try {
      return await fn(...args);
    } finally {
      if (alive) setBusy(false);
    }
  };

  return { busy, run };
}

/**
 * Latest-wins async loader with a monotonic request sequence and unmount guard.
 * Overlapping or post-unmount completions are dropped so stale responses never overwrite newer state.
 */
export function useLatestLoad<T>(
  fetcher: () => Promise<T>,
  handlers: {
    onStart?: () => void;
    onSuccess: (value: T) => void;
    onError?: (err: unknown) => void;
  },
): { loading: Accessor<boolean>; load: () => Promise<void> } {
  const [loading, setLoading] = createSignal(false);
  let seq = 0;
  let alive = true;
  onCleanup(() => {
    alive = false;
    seq += 1;
  });

  const load = async () => {
    if (!alive) return;
    const id = ++seq;
    setLoading(true);
    handlers.onStart?.();
    try {
      const value = await fetcher();
      if (id !== seq) return;
      handlers.onSuccess(value);
    } catch (err) {
      if (id !== seq) return;
      handlers.onError?.(err);
    } finally {
      if (id === seq) setLoading(false);
    }
  };

  return { loading, load };
}

export type StatusMessage = string | (() => string);

/**
 * Timed `role="status"` stamp that displays text for a fixed duration,
 * resets its timer on repeat updates, and clears its timer on cleanup.
 */
export function useStatusStamp(opts: { duration?: number; class?: string } = {}): {
  active: Accessor<boolean>;
  show: (message: StatusMessage) => void;
  clear: () => void;
  Stamp: (props: { class?: string }) => JSX.Element;
} {
  const [entry, setEntry] = createSignal<Accessor<string>>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let alive = true;

  const clear = () => {
    clearTimeout(timer);
    if (alive) setEntry(undefined);
  };

  const show = (value: StatusMessage) => {
    if (!alive) return;
    clearTimeout(timer);
    timer = setTimeout(clear, opts.duration ?? 5000);
    // Keep a translated label reactive until the status expires.
    setEntry(() => typeof value === "function" ? value : () => value);
  };

  onCleanup(() => {
    alive = false;
    clearTimeout(timer);
  });

  const active = () => !!entry();
  const Stamp = (props: { class?: string }) => (
    <Show when={active()}>
      <span class={props.class ?? opts.class ?? "saved-stamp"} role="status">
        {entry()?.()}
      </span>
    </Show>
  );

  return { active, show, clear, Stamp };
}
