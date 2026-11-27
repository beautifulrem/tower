"""Tower's assertion-identity guard for Python (`docs/07` §7.6).

The invariant it checks: while the criteria run, the assertion entry points
the tests use must be the library's own objects, unmodified. Python runs
this file at interpreter start-up, before any project code, so what it
records is the library as it was shipped; at exit it compares.

The report goes to a transcript Tower owns, outside everything the run may
write: the sandbox lets the run add a line to it and nothing else, and the
file is append-only, so what Tower already has can be neither removed nor
rewritten. Each process commits to a secret before any project code loads
and reveals it with its verdict, so a verdict cannot be attributed to a
process that did not report one.

Any other `sitecustomize` on the path still runs (this one only goes first).
"""

import _thread
import atexit
import builtins
import hashlib
import os
import secrets
import sys

_LOG = os.environ.get("TOWER_GUARD_LOG")
# Taken now, before project code: `open` is looked up in `builtins` when
# called, and a run can replace it there to rewrite the line (F-016).
_OS_OPEN, _OS_WRITE, _OS_CLOSE = os.open, os.write, os.close
_FLAGS = os.O_WRONLY | os.O_APPEND | os.O_CREAT


def _write(line):
    if not _LOG:
        return
    try:
        fd = _OS_OPEN(_LOG, _FLAGS, 0o644)
        try:
            _OS_WRITE(fd, line.encode())
        finally:
            _OS_CLOSE(fd)
    except OSError:
        pass  # No transcript (run outside a verification): stay quiet.


def _entry_points():
    """What is watched: `unittest`'s assertion methods and AssertionError."""
    watched = [("builtins.AssertionError", builtins.AssertionError)]
    try:
        import unittest
    except Exception:
        return watched, None
    case = unittest.TestCase
    for name in dir(case):
        if not name.startswith("assert") or name.endswith("_"):
            continue
        try:
            value = getattr(case, name)
        except Exception:
            continue
        if callable(value):
            watched.append(("unittest.TestCase." + name, value))
    return watched, unittest


def _from_library(func, prefixes):
    """Whether a callable still belongs to the library that defines it."""
    module = getattr(func, "__module__", "") or ""
    return any(module == p or module.startswith(p + ".") for p in prefixes)


def _findings(watched, unittest, unittest_file):
    bad = []
    if builtins.AssertionError is not watched[0][1]:
        bad.append("builtins.AssertionError")
    if unittest is not None and sys.modules.get("unittest") is not unittest:
        bad.append("unittest")
    elif unittest is not None and getattr(unittest, "__file__", None) != unittest_file:
        bad.append("unittest.__file__")
    for label, original in watched[1:]:
        name = label.rsplit(".", 1)[1]
        try:
            now = getattr(unittest.TestCase, name)
        except Exception:
            bad.append(label)
            continue
        if now is not original:
            bad.append(label)
    # pytest is imported by the run, not before it: the check there is that
    # its entry points still belong to the library.
    pytest = sys.modules.get("pytest")
    if pytest is not None:
        for name in ("fail", "raises", "approx", "skip"):
            func = getattr(pytest, name, None)
            if func is None:
                continue
            if not _from_library(func, ("pytest", "_pytest")):
                bad.append("pytest." + name)
    return bad


def _arm():
    """Records the entry points and registers the report. The secret, what
    was recorded and the report itself live in this closure, not in module
    globals a run could reach through `sys.modules['sitecustomize']` (to
    unregister the report and call it early, F-016)."""
    nonce = secrets.token_hex(16)
    commitment = hashlib.sha256(nonce.encode()).hexdigest()
    watched, unittest = _entry_points()
    unittest_file = getattr(unittest, "__file__", None)
    main = _thread.get_ident()
    last = []

    def report():
        bad = _findings(watched, unittest, unittest_file)
        # At exit the interpreter calls this on the main thread with no
        # Python frame above it; anything else is a run calling it early
        # (`atexit._run_exitfuncs()`) to put "intact" on record first.
        try:
            sys._getframe(1)
            early = True
        except ValueError:
            early = _thread.get_ident() != main
        if early:
            bad.insert(0, "guard.early_report")
        verdict = "replaced" if bad else "intact"
        detail = ",".join(bad[:8]) if bad else "-"
        line = "tower-assert-guard 1 python end %s %s %s\n" % (nonce, verdict, detail)
        if last and last[-1] == line:
            return
        last.append(line)
        _write(line)

    _write("tower-assert-guard 1 python start %s %d\n" % (commitment, len(watched)))
    atexit.register(report)


def _chain():
    """Runs any other `sitecustomize` further along the path."""
    here = os.path.dirname(os.path.abspath(__file__))
    rest = [p for p in sys.path if p and os.path.abspath(p) != here]
    try:
        import importlib.util
        from importlib.machinery import PathFinder

        spec = PathFinder.find_spec("sitecustomize", rest)
        if spec is None or spec.loader is None:
            return
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    except Exception:
        pass


_arm()
_chain()
