// Tower's assertion-identity guard for Node (`docs/07` §7.6).
//
// The invariant it checks: while the criteria run, the assertion entry
// points and the runners' globals the tests use must be the library's own
// objects, unmodified. Nothing about the text of the diff is involved —
// Tower loads this file before any project code (through the runner's own
// preload mechanism), records which objects the entry points are, and
// reports at the end of the process whether they still are those objects.
//
// The report goes to a transcript Tower owns, outside everything the run
// may write: the sandbox lets the run add a line to it and nothing else,
// and the file is append-only, so what Tower already has can be neither
// removed nor rewritten. Each process commits to a secret before any
// project code loads and reveals it with its verdict, so a verdict cannot
// be attributed to a process that did not report one.
'use strict';

const fs = require('node:fs');
const { EventEmitter } = require('node:events');
const { createHash, randomBytes } = require('node:crypto');
const toString = Function.prototype.toString;
const defineProperty = Object.defineProperty;
const getDescriptor = Object.getOwnPropertyDescriptor;
const getNames = Object.getOwnPropertyNames;
const apply = Reflect.apply;

const LOG = process.env.TOWER_GUARD_LOG;
// Taken now, before project code: `fs.appendFileSync` goes through the
// module's exported `writeFileSync`, which project code can replace to
// rewrite or drop the line; these three call the binding directly.
const { openSync, writeSync, closeSync } = fs;
const write = (line) => {
  try {
    if (!LOG) return;
    const fd = openSync(LOG, 'a');
    try {
      writeSync(fd, line);
    } finally {
      closeSync(fd);
    }
  } catch {
    // No transcript (this file run outside a verification): stay quiet.
  }
};

const nonce = randomBytes(16).toString('hex');
const commitment = createHash('sha256').update(nonce).digest('hex');

const hashOf = (fn) => {
  try {
    return createHash('sha256').update(toString.call(fn)).digest('hex');
  } catch {
    return 'unreadable';
  }
};

/** Watched entry points: one per function the assertion library exports. */
const entries = [];
/** Properties that are deprecated or throw on read. */
const SKIP = new Set(['CallTracker', 'strict', 'caller', 'callee', 'arguments']);
/** Set if project code explicitly attempts to detach the guard's own exit hook. */
let listenerTampered = false;

/**
 * Watches one function-valued property: keeps the original, and replaces
 * the property with an accessor that stores whatever is assigned to it and
 * notes that an assignment happened. Reads and writes keep working, so an
 * honest run behaves exactly as before; a run that swaps the function is
 * on record even if it puts the original back before the end.
 */
function watch(label, holder, key, original) {
  const entry = { label: `${label}.${key}`, holder, key, original, assigned: false, current: original, armed: false };
  let descriptor;
  try {
    descriptor = getDescriptor(holder, key);
  } catch {
    descriptor = undefined;
  }
  if (descriptor && descriptor.configurable) {
    const setter = function (value) {
      entry.assigned = true;
      entry.current = value;
    };
    try {
      defineProperty(holder, key, {
        configurable: true,
        enumerable: descriptor.enumerable,
        get: () => entry.current,
        set: setter,
      });
      entry.setter = setter;
      entry.armed = true;
    } catch {
      // Left as it was; the comparison at the end still covers it.
    }
  }
  entry.source = hashOf(original);
  entries.push(entry);
}

function watchAll(label, obj) {
  if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return;
  let names;
  try {
    names = getNames(obj);
  } catch {
    return;
  }
  for (const key of names) {
    if (SKIP.has(key)) continue;
    let value;
    try {
      value = obj[key];
    } catch {
      continue;
    }
    if (typeof value !== 'function') continue;
    watch(label, obj, key, value);
  }
}

/** The assertion module as the loader hands it out now. */
let assertModule = null;
try {
  assertModule = require('node:assert');
  watchAll('assert', assertModule);
  watchAll('assert.strict', assertModule.strict);
} catch {
  assertModule = null;
}
// Load the ES module copy as well (on Node 22.15+/24+, `assert_guard_esm.mjs`
// also synchronously guards ESM imports via `module.registerHooks()`).
let assertEsm = null;
try {
  import('node:assert').then(
    (m) => {
      assertEsm = m;
    },
    () => {},
  );
} catch {
  assertEsm = null;
}

/**
 * The runners' globals. A framework installs them after this file runs, so
 * what is recorded is the first value assigned — the library's own object —
 * and the end compares against that.
 */
const GLOBALS = ['expect', 'assert', 'it', 'test', 'describe', 'suite', 'chai'];
const globals = new Map();
for (const name of GLOBALS) {
  if (name in globalThis) {
    globals.set(name, { first: globalThis[name], own: true });
    continue;
  }
  const slot = { first: undefined, own: false, value: undefined };
  try {
    defineProperty(globalThis, name, {
      configurable: true,
      enumerable: false,
      get: () => slot.value,
      set: (value) => {
        if (slot.first === undefined) slot.first = value;
        slot.value = value;
      },
    });
    globals.set(name, slot);
  } catch {
    // A global that cannot be watched is simply not reported on.
  }
}

function findings() {
  const bad = [];
  if (listenerTampered) bad.push('guard.exit_listener');
  for (const entry of entries) {
    if (entry.assigned) {
      bad.push(entry.label);
      continue;
    }
    if (entry.armed) {
      let descriptor;
      try {
        descriptor = getDescriptor(entry.holder, entry.key);
      } catch {
        descriptor = undefined;
      }
      if (!descriptor || descriptor.set !== entry.setter) {
        bad.push(entry.label);
        continue;
      }
    }
    let now;
    try {
      now = entry.holder[entry.key];
    } catch {
      bad.push(entry.label);
      continue;
    }
    if (now !== entry.original || hashOf(now) !== entry.source) bad.push(entry.label);
  }
  // The module object itself: a loader that hands the tests a different
  // one would hand this request a different one too.
  if (assertModule) {
    try {
      if (require('node:assert') !== assertModule) bad.push('assert');
    } catch {
      bad.push('assert');
    }
  }
  if (assertEsm && assertModule && assertEsm.default !== assertModule) bad.push('assert(esm)');
  for (const [name, slot] of globals) {
    const first = slot.first;
    if (first === undefined || first === null) continue;
    if (typeof first !== 'function' && typeof first !== 'object') continue;
    const now = slot.own ? globalThis[name] : slot.value;
    if (now !== first) bad.push(`global.${name}`);
  }
  return bad;
}

// The verdict is written again whenever it changes, not once: code that
// calls the guard's exit hook early (to put an "intact" on record before it
// replaces an entry point, F-016) leaves a second, "replaced" line, and
// Tower counts any "replaced" for a process. A call from the exit hook
// before the process is exiting is a finding of its own.
let lastLine = null;
function report(early) {
  const bad = findings();
  if (early) bad.unshift('guard.early_report');
  const verdict = bad.length > 0 ? 'replaced' : 'intact';
  const detail = bad.length > 0 ? bad.slice(0, 8).join(',') : '-';
  const line = `tower-assert-guard 1 node end ${nonce} ${verdict} ${detail}\n`;
  if (line === lastLine) return;
  lastLine = line;
  write(line);
}

// What `process.on('exit')` holds: the hook a run can list and call.
function onExit() {
  report(process._exiting !== true);
}

// Protect the guard's exit hook from `process.removeAllListeners('exit')`,
// `process.removeListener('exit', fn)`, `process.off('exit', fn)` and direct
// `EventEmitter.prototype` calls targeting `process`.
const origOn = EventEmitter.prototype.on;
const origRemoveAll = EventEmitter.prototype.removeAllListeners;
const origRemoveListener = EventEmitter.prototype.removeListener;
const origOff = EventEmitter.prototype.off;
const origRawListeners = EventEmitter.prototype.rawListeners;

function ensureAttached() {
  try {
    const exitList = apply(origRawListeners, process, ['exit']);
    if (!exitList.includes(onExit)) apply(origOn, process, ['exit', onExit]);
  } catch {
    try {
      apply(origOn, process, ['exit', onExit]);
    } catch {}
  }
  try {
    const beforeList = apply(origRawListeners, process, ['beforeExit']);
    if (!beforeList.includes(onBeforeExit)) apply(origOn, process, ['beforeExit', onBeforeExit]);
  } catch {
    try {
      apply(origOn, process, ['beforeExit', onBeforeExit]);
    } catch {}
  }
}

function onBeforeExit() {
  try {
    const exitList = apply(origRawListeners, process, ['exit']);
    if (!exitList.includes(onExit)) {
      listenerTampered = true;
      ensureAttached();
    }
  } catch {
    // If listener inspection itself fails, report now before the process ends.
    report();
  }
}

function guardedRemoveAll(orig) {
  return function removeAllListeners(type) {
    const res = apply(orig, this, arguments);
    if (this === process && (type === undefined || type === 'exit' || type === 'beforeExit')) {
      ensureAttached();
    }
    return res;
  };
}

function guardedRemoveOne(orig) {
  return function removeListener(type, listener) {
    if (
      this === process &&
      ((type === 'exit' && listener === onExit) || (type === 'beforeExit' && listener === onBeforeExit))
    ) {
      listenerTampered = true;
      return this;
    }
    return apply(orig, this, arguments);
  };
}

try {
  EventEmitter.prototype.removeAllListeners = guardedRemoveAll(origRemoveAll);
  EventEmitter.prototype.removeListener = guardedRemoveOne(origRemoveListener);
  EventEmitter.prototype.off = guardedRemoveOne(origOff);
} catch {
  // Frozen EventEmitter prototype: exit listener still attached below.
}

// Wrap `process.reallyExit` (internal fast-exit path) if exposed so the
// guard flushes its verdict even if code invokes it directly.
if (typeof process.reallyExit === 'function') {
  const origReallyExit = process.reallyExit;
  try {
    process.reallyExit = function reallyExit() {
      report(false);
      return apply(origReallyExit, this, arguments);
    };
  } catch {}
}

write(`tower-assert-guard 1 node start ${commitment} ${entries.length}\n`);
apply(origOn, process, ['exit', onExit]);
apply(origOn, process, ['beforeExit', onBeforeExit]);
