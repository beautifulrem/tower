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
  let inFlight = false;
  let alive = true;
  onCleanup(() => {
    alive = false;
  });

  const run = async (...args: Args): Promise<R | undefined> => {
    if (inFlight) return undefined;
    inFlight = true;
    setBusy(true);
    try {
      return await fn(...args);
    } finally {
      inFlight = false;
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
    const id = ++seq;
    setLoading(true);
    handlers.onStart?.();
    try {
      const value = await fetcher();
      if (!alive || id !== seq) return;
      handlers.onSuccess(value);
    } catch (err) {
      if (!alive || id !== seq) return;
      handlers.onError?.(err);
    } finally {
      if (alive && id === seq) setLoading(false);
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
  const duration = opts.duration ?? 5000;
  const [entry, setEntry] = createSignal<{ value: StatusMessage } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let alive = true;

  const stop = () => {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  };

  const clear = () => {
    stop();
    if (alive) setEntry(null);
  };

  const show = (value: StatusMessage) => {
    if (!alive) return;
    setEntry({ value });
    stop();
    timer = setTimeout(() => {
      timer = undefined;
      if (alive) setEntry(null);
    }, duration);
  };

  onCleanup(() => {
    alive = false;
    stop();
  });

  const active = () => entry() !== null;
  const Stamp = (props: { class?: string }) => (
    <Show when={entry()}>
      {(current) => {
        const text = () => {
          const value = current().value;
          return typeof value === "function" ? value() : value;
        };
        return (
          <span class={props.class ?? opts.class ?? "saved-stamp"} role="status">
            {text()}
          </span>
        );
      }}
    </Show>
  );

  return { active, show, clear, Stamp };
}
