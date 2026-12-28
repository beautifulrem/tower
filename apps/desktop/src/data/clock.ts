/**
 * The window's one clock: whatever says how long ago something was reads it, and only that. It goes once a second, and
 * stands still while nobody can see it.
 */
import { createSignal } from "solid-js";

const [now, setNow] = createSignal(Date.now());
export { now };

let timer: number | undefined;
function run() {
  clearInterval(timer);
  if (document.hidden) return;
  setNow(Date.now());
  timer = window.setInterval(() => setNow(Date.now()), 1000);
}
run();
document.addEventListener("visibilitychange", run);
