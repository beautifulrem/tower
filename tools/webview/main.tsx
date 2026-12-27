import { blocks } from "./blocks";
import { idle, list, text } from "./list";
import { tell } from "./measure";
import { trace } from "./trace";

window.onerror = (m) => tell("error", String(m));
window.onunhandledrejection = (e) => tell("error", String(e.reason?.stack ?? e.reason));
const scenes: Record<string, (root: HTMLElement) => Promise<void>> = { list, diff: blocks, trace, idle, text };
void scenes[location.hash.slice(1)](document.getElementById("root")!).then(() => tell("end", ""));
