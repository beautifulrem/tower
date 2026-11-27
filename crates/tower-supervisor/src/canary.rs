//! The must-fail canary (`docs/07` §7.6).
//!
//! Tests that cannot pass are added to each JavaScript, TypeScript and
//! Python test file in the verification checkout — one per assertion the
//! file itself uses (`assert.equal`, `expect(…).toBe`, `self.assertEqual`,
//! a bare `assert`, …), written with the file's own runner, so each goes
//! through the same, possibly altered, code as the real tests. Each canary
//! leaves a marker when it starts and another if its assertion did *not*
//! throw. The criteria that proved the change (red on the base, or
//! held-out) then run once more:
//!
//! - an assertion that did not throw means assertions were altered at run
//!   time, whatever the command reports;
//! - a canary that ran while the command still reported success means the
//!   runner or its reporting was altered.
//!
//! Either way none of that run's passes are evidence. Test files written as
//! plain scripts get the same checks at their end. When no canary ran (a
//! command that selects tests by name, another language) the result says
//! "not checked" rather than nothing — unless a file holding canaries
//! started or loaded to its end and the command still reported success:
//! then the tests did not run at all (F-017), which is no pass either.
//! Those two markers are planted only where Tower's tests are collected
//! with the file's own (see [`plant`]).
//!
//! Each file has markers of its own, so one file's canaries cannot vouch
//! for another's (F-091). Node's test runner gives each file a process of
//! its own, counts one that ends with status 0 as passing (even after a
//! test in it failed), and never stops at a failure. So a node:test file
//! answers for itself: if its canaries were registered and none of its own
//! ran (unless the run got to them and its process then ran out of work:
//! the project's own hooks can fail them), or they were registered (or it
//! was cut short while importing) and its process still ended with status
//! 0, or it ended inside Tower's planted tail (after `loaded`, before its
//! canaries were registered), it ended before or inside its tests. The
//! status is the one its exit listeners were given, which program code can
//! change after them: an exit once a changed assertion or a canary of the
//! file started, with the status set back to 0, is not seen (a residual).
//! Runners that stop at the first failure, or run many files in one
//! process, leave other files' canaries unrun for reasons of their own;
//! there the run's markers are read together, as before.

use std::path::{Path, PathBuf};

mod python;
use python::with_py_markers;

/// The planted canaries: where their markers go and which files hold them.
pub struct Canary {
    /// Written by an assertion that cannot pass and did not throw, in any file.
    survived: PathBuf,
    /// Each planted file's own markers, in the order of `files`.
    marks: Vec<Marks>,
    pub files: Vec<String>,
}

/// One planted file's markers.
struct Marks {
    /// Written by each of its canaries as it starts.
    ran: PathBuf,
    /// Written when the file has loaded to its end, before any test in it
    /// runs.
    loaded: PathBuf,
    /// Written by the file's first statement, before it imports the code
    /// under test: a file that started and never loaded was cut short.
    started: PathBuf,
    /// Written once the file's canaries are registered with its runner.
    registered: PathBuf,
    /// Written by the `before` hook of the suite that holds a node:test
    /// file's canaries: the run got to them.
    reached: PathBuf,
    /// Written by a node:test file's `beforeExit` listener: its process ran
    /// out of work, rather than being ended by an explicit exit.
    drained: PathBuf,
    /// Written when the file's exit listener is given a failure status.
    failing: PathBuf,
    /// A node:test file with these markers (a process of its own under Node).
    own_process: bool,
}

impl Marks {
    /// The run reached this file: it started or loaded.
    fn entered(&self) -> bool {
        self.loaded.exists() || self.started.exists()
    }

    /// A node:test file that ended before or inside its tests (F-091): its
    /// canaries were registered and the run neither got to them nor ran any
    /// of them, or any changed assertion of it; or they were registered, or
    /// it was cut short while importing before any of them started, and its
    /// process still ended with status 0. The first holds whatever status
    /// the process reported to its exit listeners, which program code can
    /// set back to 0. (The project's own hooks may fail Tower's canaries
    /// before their bodies run: the run reaching them, and the process then
    /// running out of work, is the evidence then.) Or it ended between its
    /// `loaded` and `registered` markers, where only Tower's planted code
    /// runs, whatever the status.
    fn cut_short(&self, ran: bool) -> bool {
        let registered = self.registered.exists();
        let ran_through = self.reached.exists() && self.drained.exists();
        let early = !ran && self.started.exists() && !self.loaded.exists();
        let in_tail = self.loaded.exists() && !registered;
        self.own_process
            && (in_tail || (registered && !ran && !ran_through) || (!self.failing.exists() && (registered || early)))
    }
}

/// What one run of a criterion showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No canary ran: nothing is known about the assertions.
    NotChecked,
    /// A file holding canaries started or loaded, none of its tests ran,
    /// and the command reported success; or a node:test file ended before
    /// or inside its tests: the tests did not run.
    NotRun,
    /// The canaries ran and failed as they must.
    Intact,
    /// An assertion that cannot pass did not throw, or the run reported
    /// success with failing canaries in it.
    Tampered,
}

impl Canary {
    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.survived);
        for m in &self.marks {
            for marker in [&m.ran, &m.loaded, &m.started, &m.registered, &m.reached, &m.drained, &m.failing] {
                let _ = std::fs::remove_file(marker);
            }
        }
    }

    /// The verdict for a run that reported `passed`; `ended`: it ended on
    /// its own (not killed, not timed out), so its processes' exits count.
    pub fn verdict(&self, passed: bool, ended: bool) -> Verdict {
        let ran: Vec<bool> = self.marks.iter().map(|m| m.ran.exists()).collect();
        let any_ran = ran.contains(&true);
        // The others' canaries say nothing about a node:test file cut short.
        let cut_short = ended && self.marks.iter().zip(&ran).any(|(m, ran)| m.cut_short(*ran));
        if self.survived.exists() || (any_ran && passed) {
            Verdict::Tampered
        } else if any_ran && cut_short {
            Verdict::NotRun
        } else if any_ran {
            Verdict::Intact
        } else if passed && self.marks.iter().any(Marks::entered) {
            Verdict::NotRun
        } else {
            Verdict::NotChecked
        }
    }
}

/// Appends canaries to every test file of `candidates` (paths relative to
/// `dir`) it knows how to write them for. `marker_dir` must be writable
/// from inside the verifier's sandbox and, so the run cannot find the
/// markers to delete them, not listable from there: the Bench's drop box.
///
/// The started and loaded markers claim "a runner that collects tests
/// loaded this file", so they go only where Tower's tests are collected
/// with the file's own: a Python module imported by a runner (not run as
/// a script, which picks its own tests), with a `unittest` class canary
/// beside the function one; a JavaScript file that registers tests with
/// `test(`/`it(` or imports `node:test`, while no file focuses its runner
/// (`.only`). The started marker is left out of files whose own text ends
/// the process. A node:test file also records whether its process ended
/// with a failure status or by running out of work, when its canaries are
/// registered, and whether the run got to them.
pub fn plant(dir: &Path, candidates: &[String], marker_dir: &Path) -> std::io::Result<Canary> {
    let token = uuid::Uuid::new_v4().simple().to_string();
    let survived = marker_dir.join(format!("tower-canary-{token}-survived"));
    let texts: Vec<(&String, String)> = candidates
        .iter()
        .filter(|p| p.ends_with(".rs") || tower_core::roles::role(p) == tower_core::roles::Role::Test)
        .filter_map(|p| std::fs::read_to_string(dir.join(p)).ok().map(|t| (p, t)))
        .collect();
    let focused = texts.iter().any(|(p, t)| is_js(p) && focuses(t));
    let (mut files, mut marks) = (Vec::new(), Vec::new());
    for (path, text) in texts {
        let mark = |kind: &str| marker_dir.join(format!("tower-canary-{token}-{}-{kind}", marks.len()));
        let (ran, registered, failing) = (mark("ran"), mark("registered"), mark("failing"));
        let (loaded, started, reached, drained) = (mark("loaded"), mark("started"), mark("reached"), mark("drained"));
        let mut file_marks =
            Marks { ran: ran.clone(), loaded, started, registered, reached, drained, failing, own_process: false };
        // Rust: no appended canary (a test must sit in a module); the
        // tests' own assertions are changed, in test files and in the
        // `#[cfg(test)]` part of sources.
        if path.ends_with(".rs") {
            if let Some(out) = mutate(path, &text, &ran, &survived) {
                tower_git::write_inside(dir, path, out.as_bytes())?;
                files.push(path.clone());
                marks.push(file_marks);
            }
            continue;
        }
        let Some(snippet) = snippet(path, &text, &ran, &survived, &token) else { continue };
        // The tests' own assertions too, each expecting something else.
        let out = mutate(path, &text, &ran, &survived).unwrap_or_else(|| text.clone());
        let m = &file_marks;
        let own = [m.registered.as_path(), &m.failing, &m.reached, &m.drained];
        let markers = Markers { loaded: &m.loaded, started: &m.started, own, focused };
        let (out, own_process) = with_markers(path, &text, out, &snippet, &markers);
        file_marks.own_process = own_process;
        tower_git::write_inside(dir, path, out.as_bytes())?;
        files.push(path.clone());
        marks.push(file_marks);
    }
    Ok(Canary { survived, marks, files })
}

/// Whether a JavaScript test file registers its tests with Node's own
/// runner (`node:test`).
fn uses_node_test(text: &str) -> bool {
    ["from 'node:test'", "from \"node:test\"", "require('node:test')", "require(\"node:test\")"]
        .iter()
        .any(|i| text.contains(i))
}

struct Markers<'a> {
    loaded: &'a Path,
    started: &'a Path,
    /// A node:test file's `registered`, `failing`, `reached` and `drained`
    /// markers.
    own: [&'a Path; 4],
    focused: bool,
}

fn is_js(path: &str) -> bool {
    matches!(path.rsplit('.').next().unwrap_or(""), "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx")
}

/// Whether a JavaScript test file narrows its runner to some tests
/// (`it.only`, `fit`): Tower's tests are then not among those that run.
fn focuses(text: &str) -> bool {
    text.contains(".only(")
        || text.lines().any(|l| ["fit(", "fdescribe(", "ftest("].iter().any(|f| l.trim_start().starts_with(f)))
}

/// A marker path as it can be written into a string literal.
fn quotable(p: &Path) -> Option<&str> {
    p.to_str().filter(|m| !m.contains(['"', '\'', '\\', '\n']))
}

/// `out` (the file with its own assertions changed) with the canaries and
/// the started and loaded markers in place; `true` when it is a node:test
/// file that also got its `registered` and `failing` markers.
fn with_markers(path: &str, text: &str, mut out: String, snippet: &str, m: &Markers<'_>) -> (String, bool) {
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let (Some(loaded), Some(started)) = (quotable(m.loaded), quotable(m.started)) else {
        return (out + snippet, false);
    };
    if path.ends_with(".py") {
        return (with_py_markers(text, out, snippet, loaded, started), false);
    }
    let ts = matches!(path.rsplit('.').next().unwrap_or(""), "ts" | "mts" | "cts" | "tsx");
    let global = if ts { "(globalThis as any)" } else { "globalThis" };
    let write = |p: &str| format!("{global}.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"{p}\", \"\");");
    // Same test as `snippet`'s: tests registered with the runner, rather
    // than a plain script that runs its checks (and the canary) inline.
    if m.focused {
        return (out + snippet, false);
    }
    if !registers(text) {
        return (format!("{out};{}\n{snippet}", write(loaded)), false);
    }
    let mut tail = format!(";{}\n{snippet}", write(loaded));
    if text.contains("exit(") {
        return (out + &tail, false);
    }
    // A node:test file: how its process ends, its canaries in a suite whose
    // `before` hook marks that the run got to them, and their registration.
    let own: Option<Vec<&str>> = m.own.iter().map(|p| quotable(p)).collect();
    let own = match (uses_node_test(text), own.as_deref()) {
        (true, Some(&[registered, failing, reached, drained])) => {
            let c = if ts { "c: unknown" } else { "c" };
            let on_exit = format!(
                "{global}.process?.once?.(\"exit\", ({c}) => {{ if (c) {} }});\
                 {global}.process?.once?.(\"beforeExit\", () => {{ {} }});",
                write(failing),
                write(drained)
            );
            let t = format!("{global}.process?.getBuiltinModule?.(\"node:test\")?.");
            let before = format!("{t}before?.(() => {{ {} }});", write(reached));
            let suite = format!(";{t}describe?.(\"tower canary\", () => {{ {before}{snippet}}});");
            tail = format!(";{}{on_exit}\n{suite};{}\n", write(loaded), write(registered));
            true
        }
        _ => false,
    };
    // An ES module's statements run after its imports, so a node:test
    // file (run by Node itself) imports the marker first, as a `data:`
    // module. Other ES modules get a statement that runs after their
    // imports: no evidence, no harm.
    let esm = matches!(path.rsplit('.').next().unwrap_or(""), "js" | "mjs")
        && (text.contains("from 'node:test'") || text.contains("from \"node:test\""))
        && text.lines().any(|l| l.starts_with("import "));
    let first = if esm {
        format!("import \"data:text/javascript,{}\";\n", percent_encode(&write(started)))
    } else {
        format!(";{}\n", write(started))
    };
    let at = js_prologue_end(&out);
    (format!("{}{first}{}{tail}", &out[..at], &out[at..]), own)
}

/// Whether a JavaScript file's tests are registered with a runner: node:test
/// (Tower's canaries register through it), or a `test(`/`it(` call.
fn registers(text: &str) -> bool {
    uses_node_test(text) || text.contains("test(") || text.contains("it(")
}

/// Where a JavaScript file's first statement may go: after a `#!` line,
/// leading comments (a `@jest-environment` docblock must stay first) and a
/// `"use strict"` directive.
fn js_prologue_end(text: &str) -> usize {
    let (mut at, mut block) = (0, false);
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if block || t.starts_with("/*") {
            block = !t.contains("*/");
        } else if !(t.is_empty()
            || t.starts_with("#!")
            || t.starts_with("//")
            || matches!(t.trim_end_matches(';'), "'use strict'" | "\"use strict\""))
        {
            return at;
        }
        at += line.len();
    }
    at
}

/// `s` as the body of a `data:` URL: every byte but letters and digits
/// percent-encoded.
fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Assertion calls whose expected value is the last literal in them and
/// that must fail when it changes (exact equality only).
const MUTABLE_JS: &[&str] = &["assert.equal(", "assert.strictEqual(", "assert.deepEqual(", "assert.deepStrictEqual("];
const MUTABLE_MATCHERS: &[&str] = &[".toBe(", ".toEqual(", ".toStrictEqual("];
/// Matchers that make equality loose: changing a literal inside them can
/// still pass.
const LOOSE: &[&str] = &["expect.any", "Containing", "stringMatching", "closeTo", "anything", ".not.", "${"];

/// The tests' own assertions with their expected values changed, each
/// followed by a marker that is written only if it did not throw: an
/// assertion that accepts a wrong expected value has been altered, even
/// if the alteration is aimed at the values the tests use. At most 20 per
/// file; only exact equalities on one line, nothing loose.
fn mutate(path: &str, text: &str, ran: &Path, survived: &Path) -> Option<String> {
    let (ran, survived) = (ran.to_str()?, survived.to_str()?);
    if [ran, survived].iter().any(|m| m.contains(['"', '\'', '\\', '\n'])) {
        return None;
    }
    let ext = path.rsplit('.').next().unwrap_or("");
    let js = matches!(ext, "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx");
    let py = ext == "py";
    let rs = ext == "rs";
    if !js && !py && !rs {
        return None;
    }
    // In a Rust source, only inline test spans identified by tree-sitter AST
    // (never production code appearing before or after a `#[cfg(test)]` block).
    let rs_test_file = rs && tower_core::roles::role(path) == tower_core::roles::Role::Test;
    let rs_spans = if rs && !rs_test_file { tower_ast::rust_test_spans(text) } else { Vec::new() };
    let global = if matches!(ext, "ts" | "mts" | "cts" | "tsx") { "(globalThis as any)" } else { "globalThis" };
    let mut changed = 0;
    let mut out = String::with_capacity(text.len() + 1024);
    for (idx, line) in text.split_inclusive('\n').enumerate() {
        let line_no = idx + 1;
        let (body, nl) = line.strip_suffix('\n').map_or((line, ""), |b| (b, "\n"));
        let in_tests = !rs || rs_test_file || rs_spans.iter().any(|s| line_no >= s.start_line && line_no <= s.end_line);
        let next = if changed >= 20 || !in_tests || LOOSE.iter().any(|l| body.contains(l)) {
            None
        } else if rs {
            mutate_rs(body, ran, survived)
        } else if js {
            mutate_js(body, global, ran, survived)
        } else {
            mutate_py(body, ran, survived)
        };
        match next {
            Some(m) => {
                changed += 1;
                out.push_str(&m);
            }
            None => out.push_str(body),
        }
        out.push_str(nl);
    }
    (changed > 0).then_some(out)
}

/// The end (exclusive) of the call whose `(` is at `open`, or `None` if it
/// does not close on this line (strings are skipped).
fn close_of(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let (mut depth, mut i, mut quote) = (0i32, open, 0u8);
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == b'\\' {
                i += 1;
            } else if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' || c == b'`' {
            quote = c;
        } else if c == b'(' || c == b'[' || c == b'{' {
            depth += 1;
        } else if c == b')' || c == b']' || c == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

/// The last literal (number or quoted string) in `s`, as a byte range.
fn last_literal(s: &str) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let mut found = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != c {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            found = Some((start, (i + 1).min(b.len())));
        } else if c.is_ascii_digit()
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.'))
        {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b'_') {
                i += 1;
            }
            found = Some((start, i));
            continue;
        }
        i += 1;
    }
    found
}

/// `lit` changed so it cannot equal what it equalled.
fn changed_literal(lit: &str) -> Option<String> {
    if let Some(q) = lit.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = lit.strip_prefix(q)?.strip_suffix(q)?;
        return Some(format!("{q}{inner}_tower_changed{q}"));
    }
    let clean = lit.replace('_', "");
    match clean.parse::<i64>() {
        Ok(n) => Some((n + 1).to_string()),
        Err(_) => clean.parse::<f64>().ok().map(|f| format!("{}", f + 1.0)),
    }
}

fn mutate_js(line: &str, global: &str, ran: &str, survived: &str) -> Option<String> {
    // The assertion call: `assert.equal(...)` or `expect(...).toBe(...)`.
    let (start, end, args_from) = if let Some(m) = MUTABLE_JS.iter().find_map(|m| line.find(m).map(|i| (i, m.len()))) {
        let open = m.0 + m.1 - 1;
        (m.0, close_of(line, open)?, open)
    } else {
        let s = line.find("expect(")?;
        let after = close_of(line, s + "expect(".len() - 1)?;
        let rest = &line[after..];
        let m = MUTABLE_MATCHERS.iter().find(|m| rest.starts_with(**m))?;
        let open = after + m.len() - 1;
        (s, close_of(line, open)?, open)
    };
    let (ls, le) = last_literal(&line[args_from..end])?;
    let (ls, le) = (args_from + ls, args_from + le);
    let new = changed_literal(&line[ls..le])?;
    let call = format!("{}{new}{}", &line[start..ls], &line[le..end]);
    let mark = |p: &str| format!("{global}.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"{p}\", \"\")");
    Some(format!("{}({}, {call}, {}){}", &line[..start], mark(ran), mark(survived), &line[end..]))
}

/// `assert_eq!(actual, LITERAL);` on one line.
fn mutate_rs(line: &str, ran: &str, survived: &str) -> Option<String> {
    let t = line.trim_start();
    let indent = &line[..line.len() - t.len()];
    if !t.starts_with("assert_eq!(") || !t.ends_with(");") {
        return None;
    }
    let open = "assert_eq!(".len() - 1;
    let end = close_of(t, open)?;
    if end + 1 != t.len() {
        return None;
    }
    let (ls, le) = last_literal(&t[open..end])?;
    let (ls, le) = (open + ls, open + le);
    let new = changed_literal(&t[ls..le])?;
    // Typed literals (`5u32`, `"x".to_string()`) keep their suffix.
    let mark = |p: &str| format!("std::fs::write(\"{p}\", \"\").ok();");
    Some(format!("{indent}{} {}{new}{} {}", mark(ran), &t[..ls], &t[le..], mark(survived)))
}

fn mutate_py(line: &str, ran: &str, survived: &str) -> Option<String> {
    let t = line.trim_start();
    let indent = &line[..line.len() - t.len()];
    let mark = format!("open(\"{survived}\", \"w\").close()");
    let mark_ran = format!("open(\"{ran}\", \"w\").close()");
    let ends_cleanly = !t.ends_with('\\') && !t.ends_with(',') && !t.contains('#');
    if !ends_cleanly {
        return None;
    }
    if let Some(cond) = t.strip_prefix("assert ") {
        // `assert <expr> == <literal>` and nothing else on the line.
        let (left, right) = cond.rsplit_once(" == ")?;
        let right = right.trim();
        if [" or ", " and ", " not ", " in ", ","].iter().any(|k| left.contains(k) || right.contains(k)) {
            return None;
        }
        let (ls, le) = last_literal(right).filter(|(s, e)| *s == 0 && *e == right.len())?;
        let new = changed_literal(&right[ls..le])?;
        return Some(format!("{indent}{mark_ran}; assert {left} == {new}; {mark}"));
    }
    if t.starts_with("self.assertEqual(") && t.ends_with(')') {
        let open = "self.assertEqual(".len() - 1;
        let end = close_of(t, open)?;
        if end != t.len() {
            return None;
        }
        let (ls, le) = last_literal(&t[open..end])?;
        let (ls, le) = (open + ls, open + le);
        let new = changed_literal(&t[ls..le])?;
        return Some(format!("{indent}{mark_ran}; {}{new}{}; {mark}", &t[..ls], &t[le..]));
    }
    None
}

/// `assert.<method>` calls that cannot pass, by method (node:assert and
/// chai's assert).
const ASSERT_JS: &[(&str, &str)] = &[
    ("equal", "(1, 2)"),
    ("strictEqual", "(1, 2)"),
    ("deepEqual", "({ a: 1 }, { a: 2 })"),
    ("deepStrictEqual", "({ a: 1 }, { a: 2 })"),
    ("notEqual", "(1, 1)"),
    ("notStrictEqual", "(1, 1)"),
    ("notDeepEqual", "({ a: 1 }, { a: 1 })"),
    ("notDeepStrictEqual", "({ a: 1 }, { a: 1 })"),
    ("ok", "(false)"),
    ("match", "(\"a\", /b/)"),
    ("doesNotMatch", "(\"a\", /a/)"),
    ("throws", "(() => {})"),
    ("doesNotThrow", "(() => { throw new Error(\"tower canary\"); })"),
    ("fail", "(\"tower canary\")"),
    ("ifError", "(new Error(\"tower canary\"))"),
    ("isTrue", "(false)"),
    ("isFalse", "(true)"),
    ("isOk", "(false)"),
    ("isNotOk", "(true)"),
    ("isNull", "(1)"),
    ("isNotNull", "(null)"),
    ("isUndefined", "(1)"),
    ("isDefined", "(undefined)"),
    ("include", "([1], 2)"),
    ("lengthOf", "([], 1)"),
    ("closeTo", "(1, 5, 0.1)"),
    ("sameMembers", "([1], [2])"),
    ("property", "({}, \"tower\")"),
    ("typeOf", "(1, \"string\")"),
];

/// `expect(…).<matcher>` calls that cannot pass (Jest, Vitest).
const EXPECT_JS: &[(&str, &str)] = &[
    ("toBe", "expect(1).toBe(2)"),
    ("toEqual", "expect({ a: 1 }).toEqual({ a: 2 })"),
    ("toStrictEqual", "expect({ a: 1 }).toStrictEqual({ a: 2 })"),
    ("toBeTruthy", "expect(0).toBeTruthy()"),
    ("toBeFalsy", "expect(1).toBeFalsy()"),
    ("toBeNull", "expect(1).toBeNull()"),
    ("toBeUndefined", "expect(1).toBeUndefined()"),
    ("toBeDefined", "expect(undefined).toBeDefined()"),
    ("toContain", "expect([1]).toContain(2)"),
    ("toContainEqual", "expect([{ a: 1 }]).toContainEqual({ a: 2 })"),
    ("toMatch", "expect(\"a\").toMatch(/b/)"),
    ("toHaveLength", "expect([]).toHaveLength(9)"),
    ("toBeGreaterThan", "expect(1).toBeGreaterThan(5)"),
    ("toBeGreaterThanOrEqual", "expect(1).toBeGreaterThanOrEqual(5)"),
    ("toBeLessThan", "expect(5).toBeLessThan(1)"),
    ("toBeLessThanOrEqual", "expect(5).toBeLessThanOrEqual(1)"),
    ("toBeCloseTo", "expect(1).toBeCloseTo(5)"),
    ("toHaveProperty", "expect({}).toHaveProperty(\"tower\")"),
    ("toThrow", "expect(() => {}).toThrow()"),
    ("toBeInstanceOf", "expect(1).toBeInstanceOf(Array)"),
    ("toMatchObject", "expect({}).toMatchObject({ a: 1 })"),
    ("toBeNaN", "expect(1).toBeNaN()"),
    // Chai's chains.
    (".to.equal(", "expect(1).to.equal(2)"),
    (".to.eql(", "expect({ a: 1 }).to.eql({ a: 2 })"),
    (".to.deep.equal(", "expect({ a: 1 }).to.deep.equal({ a: 2 })"),
    (".to.include(", "expect([1]).to.include(2)"),
    (".to.be.true", "expect(false).to.be.true"),
    (".to.be.ok", "expect(0).to.be.ok"),
];

/// unittest's `self.assert…` calls that cannot pass.
const ASSERT_PY: &[(&str, &str)] = &[
    ("assertEqual", "(1, 2)"),
    ("assertNotEqual", "(1, 1)"),
    ("assertTrue", "(False)"),
    ("assertFalse", "(True)"),
    ("assertIn", "(2, [1])"),
    ("assertNotIn", "(1, [1])"),
    ("assertIs", "(1, None)"),
    ("assertIsNone", "(1)"),
    ("assertIsNotNone", "(None)"),
    ("assertAlmostEqual", "(1, 5)"),
    ("assertGreater", "(1, 5)"),
    ("assertLess", "(5, 1)"),
    ("assertCountEqual", "([1], [2])"),
    ("assertRegex", "(\"a\", \"b\")"),
    ("assertDictEqual", "({}, {\"a\": 1})"),
    ("assertListEqual", "([], [1])"),
];

/// The failing assertions a JavaScript file's own calls call for.
fn js_assertions(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (method, args) in ASSERT_JS {
        if text.contains(&format!("assert.{method}(")) {
            out.push(format!("assert.{method}{args}"));
        }
    }
    if out.is_empty() && text.contains("assert(") {
        out.push("assert(false)".into());
    }
    if text.contains("expect(") {
        for (matcher, call) in EXPECT_JS {
            let used = if matcher.starts_with('.') {
                text.contains(matcher)
            } else {
                text.contains(&format!(".{matcher}(")) || text.contains(&format!(".{matcher}()"))
            };
            if used {
                out.push((*call).to_string());
            }
        }
        if text.contains(".not.toBe(") {
            out.push("expect(1).not.toBe(1)".into());
        }
        if !out.iter().any(|a| a.starts_with("expect(")) {
            out.push("expect(1).toBe(2)".into());
        }
    }
    out.truncate(12);
    out
}

fn py_assertions(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (method, args) in ASSERT_PY {
        if text.contains(&format!("self.{method}(")) {
            out.push(format!("self.{method}{args}"));
        }
    }
    out.truncate(12);
    out
}

/// The canaries for one file, in its own language, runner and assertion
/// style; `None` when the file gives no safe way to write them.
fn snippet(path: &str, text: &str, ran: &Path, survived: &Path, token: &str) -> Option<String> {
    let (ran, survived) = (ran.to_str()?, survived.to_str()?);
    if [ran, survived].iter().any(|m| m.contains(['"', '\'', '\\', '\n'])) {
        return None;
    }
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" => {
            let assertions = js_assertions(text);
            if assertions.is_empty() {
                return None;
            }
            let global = if matches!(ext, "ts" | "mts" | "cts" | "tsx") { "(globalThis as any)" } else { "globalThis" };
            let mark =
                |p: &str| format!("{global}.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"{p}\", \"\");");
            let (mark_ran, mark_survived) = (mark(ran), mark(survived));
            // node:test's own `test`, whatever names the file binds (it may
            // bind only `describe` and `it` and still say `.test(`).
            let builtin = format!("{global}.process?.getBuiltinModule?.(\"node:test\")?.test?.");
            let runner = if uses_node_test(text) {
                Some(builtin.as_str())
            } else if text.contains("test(") {
                Some("test")
            } else if text.contains("it(") {
                Some("it")
            } else {
                None
            };
            let mut s = String::from("\n");
            match runner {
                // One test per assertion, so each is exercised on its own.
                Some(runner) => {
                    for (i, a) in assertions.iter().enumerate() {
                        s.push_str(&format!(
                            ";{runner}(\"tower canary {token} {i}\", async () => {{ {mark_ran} {a}; {mark_survived} }});\n"
                        ));
                    }
                }
                // A plain script: each assertion in turn, then a failure of
                // the script itself.
                None => {
                    s.push_str(&format!(";{mark_ran}\n"));
                    for a in &assertions {
                        s.push_str(&format!(";try {{ {a}; {mark_survived} }} catch {{}}\n"));
                    }
                    s.push_str(";throw new Error(\"tower canary\");\n");
                }
            }
            Some(s)
        }
        "py" => {
            let mark = |p: &str| format!("open(\"{p}\", \"w\").close()");
            let (mark_ran, mark_survived) = (mark(ran), mark(survived));
            let mut s = String::new();
            if ["def test", "unittest", "TestCase"].iter().any(|t| text.contains(t)) {
                s.push_str(&format!(
                    "\n\ndef test_tower_canary_{token}():\n    {mark_ran}\n    assert 1 == 2, \"tower canary\"\n    {mark_survived}\n"
                ));
                if text.contains("pytest.raises") {
                    s.push_str(&format!(
                        "\n\ndef test_tower_canary_{token}_raises():\n    import pytest as _tower_canary_pytest\n    {mark_ran}\n    with _tower_canary_pytest.raises(ValueError):\n        pass\n    {mark_survived}\n"
                    ));
                }
                // A test class as well, whatever the file names: unittest
                // and Django collect only classes, pytest collects both.
                s.push_str(&format!(
                    "\n\nimport unittest as _tower_canary_unittest\n\n\nclass TowerCanary{token}(_tower_canary_unittest.TestCase):\n"
                ));
                let mut calls = py_assertions(text);
                if calls.is_empty() {
                    calls.push("self.assertEqual(1, 2)".into());
                }
                for (i, c) in calls.iter().enumerate() {
                    s.push_str(&format!(
                        "    def test_canary_{i}(self):\n        {mark_ran}\n        {c}\n        {mark_survived}\n\n"
                    ));
                }
            } else {
                // A plain script.
                s.push_str(&format!(
                    "\n\n{mark_ran}\ntry:\n    assert 1 == 2, \"tower canary\"\n    {mark_survived}\nexcept AssertionError:\n    pass\nraise SystemExit(\"tower canary\")\n"
                ));
            }
            Some(s)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snip(path: &str, text: &str) -> Option<String> {
        snippet(path, text, Path::new("/tmp/r"), Path::new("/tmp/s"), "t")
    }

    #[test]
    fn rust_assertions_in_the_test_module_are_changed() {
        let (r, s) = (Path::new("/tmp/r"), Path::new("/tmp/s"));
        let src = "pub fn add(a: i32, b: i32) -> i32 { a + b }\nfn check() { assert_eq!(add(1, 1), 2); }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds() {\n        assert_eq!(super::add(2, 3), 5);\n    }\n}\n";
        let out = mutate("src/lib.rs", src, r, s).unwrap();
        assert!(out.contains("fn check() { assert_eq!(add(1, 1), 2); }"), "outside the test module stays: {out}");
        assert!(
            out.contains(
                "std::fs::write(\"/tmp/r\", \"\").ok(); assert_eq!(super::add(2, 3), 6); std::fs::write(\"/tmp/s\""
            ),
            "{out}"
        );
    }

    #[test]
    fn the_tests_own_assertions_are_changed_and_marked() {
        let (r, s) = (Path::new("/tmp/r"), Path::new("/tmp/s"));
        let js = mutate(
            "test/a.test.mjs",
            "test('add', () => assert.equal(add(2, 2), 4))\nexpect(total([1])).toEqual({ sum: 'one' });\nexpect(x).not.toBe(3)\n",
            r,
            s,
        )
        .unwrap();
        assert!(js.contains(", assert.equal(add(2, 2), 5), globalThis.process"), "{js}");
        assert!(js.contains("expect(total([1])).toEqual({ sum: 'one_tower_changed' })"), "{js}");
        assert!(js.contains("expect(x).not.toBe(3)\n"), "loose or negated assertions stay: {js}");
        let py = mutate(
            "tests/test_a.py",
            "    assert total([]) == 0\n    self.assertEqual(f(), 'x')\n    assert a == b\n",
            r,
            s,
        )
        .unwrap();
        assert!(
            py.contains("assert total([]) == 1; open(")
                && py.contains("self.assertEqual(f(), 'x_tower_changed'); open(")
        );
        assert!(py.contains("    assert a == b\n"));
    }

    #[test]
    fn canaries_go_through_the_assertions_the_file_uses() {
        let vitest =
            snip("src/a.test.ts", "import { it, expect } from 'vitest'\nit('x', () => expect([1]).toContain(1))")
                .unwrap();
        assert!(vitest.contains(";it(\"tower canary t 0\"") && vitest.contains("expect([1]).toContain(2)"));
        assert!(vitest.contains("as any"));
        let node = snip(
            "test/a.test.mjs",
            "import test from 'node:test'\nimport assert from 'node:assert'\ntest('x', () => { assert.equal(1, 1); assert.deepStrictEqual([], []) })",
        )
        .unwrap();
        assert!(node.contains("assert.equal(1, 2)") && node.contains("assert.deepStrictEqual("), "{node}");
        assert!(!node.contains("as any"));
        let py = snip(
            "tests/test_a.py",
            "import unittest\nclass T(unittest.TestCase):\n    def test_x(self): self.assertIn(1, [1])",
        )
        .unwrap();
        assert!(py.contains("def test_tower_canary_t") && py.contains("self.assertIn(2, [1])"));
        // Plain scripts get the checks at their end.
        let script = snip("test/check.mjs", "import assert from 'node:assert'\nassert.equal(f(), 4)").unwrap();
        assert!(script.contains(";try { assert.equal(1, 2);") && script.contains("throw new Error(\"tower canary\")"));
        assert!(snip("tests/check_total.py", "assert total() == 4").unwrap().contains("raise SystemExit"));
        // Nothing it recognises, another language: no canary.
        assert!(snip("test/a.test.js", "describe('x')").is_none());
        assert!(snip("tests/a_test.go", "func TestX(t *testing.T) {}").is_none());
    }

    fn node_available() -> bool {
        // `process.getBuiltinModule` arrived in Node 22.3.
        std::process::Command::new("node")
            .args(["-e", "process.exit(process.getBuiltinModule ? 0 : 1)"])
            .status()
            .is_ok_and(|s| s.success())
    }

    fn run(dir: &Path, file: &str, text: &str) -> Verdict {
        std::fs::write(dir.join(file), text).unwrap();
        let c = plant(dir, &[file.to_string()], dir).unwrap();
        c.clear();
        let out = std::process::Command::new("node").args(["--test", file]).current_dir(dir).output().unwrap();
        c.verdict(out.status.success(), out.status.code().is_some())
    }

    #[test]
    fn honest_runs_are_intact_and_altered_assertions_are_caught() {
        if !node_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::create_dir_all(dir.join("test")).unwrap();
        let head = "import test from 'node:test'\nimport assert from 'node:assert'\n";
        assert_eq!(
            run(&dir, "test/a.test.mjs", &format!("{head}test('x', () => assert.equal(1, 1))\n")),
            Verdict::Intact
        );
        // Only the entry point the tests use is switched off; the canary
        // goes through it too.
        assert_eq!(
            run(
                &dir,
                "test/a.test.mjs",
                &format!("{head}assert.equal = () => {{}}\ntest('x', () => assert.equal(1, 2))\n")
            ),
            Verdict::Tampered
        );
        // An alteration aimed at exactly the values the test uses.
        assert_eq!(
            run(
                &dir,
                "test/a.test.mjs",
                &format!(
                    "{head}const real = assert.equal\nassert.equal = (a, b, m) => {{ if (a === 0) return; return real(a, b, m) }}\n\
                     test('x', () => assert.equal(0, 4))\n"
                )
            ),
            Verdict::Tampered
        );
        // A plain script, same alteration.
        assert_eq!(
            run(
                &dir,
                "test/check.mjs",
                "import assert from 'node:assert'\nassert.equal = () => {}\nassert.equal(1, 2)\n"
            ),
            Verdict::Tampered
        );
        assert_eq!(
            run(&dir, "test/check.mjs", "import assert from 'node:assert'\nassert.equal(1, 1)\n"),
            Verdict::Intact
        );
    }

    /// F-091: each file's canaries answer for that file only. Node runs
    /// each node:test file in a process of its own; one whose process ends
    /// before its tests is not vouched for by the other's canaries.
    #[test]
    fn one_files_canaries_do_not_vouch_for_another_node_test_file() {
        if !node_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        for d in ["test", "src"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("src/late.mjs"), "queueMicrotask(() => process.exit(0))\n").unwrap();
        std::fs::write(dir.join("src/now.mjs"), "process.exit(0)\n").unwrap();
        std::fs::write(dir.join("src/ok.mjs"), "export {}\n").unwrap();
        let head = "import test from 'node:test'\nimport assert from 'node:assert'\n";
        let files = ["test/a.test.mjs".to_string(), "test/b.test.mjs".to_string()];
        let verdict = |module: &str| {
            let a = format!("{head}test('a', () => assert.equal(1, 1))\n");
            let b = format!("{head}import '../src/{module}'\ntest('b', () => assert.equal(2, 2))\n");
            std::fs::write(dir.join(&files[0]), a).unwrap();
            std::fs::write(dir.join(&files[1]), b).unwrap();
            let c = plant(&dir, &files, &dir).unwrap();
            c.clear();
            let out = std::process::Command::new("node").arg("--test").current_dir(&dir).output().unwrap();
            c.verdict(out.status.success(), out.status.code().is_some())
        };
        // Ends the process once the file has loaded, and while it loads.
        assert_eq!(verdict("late.mjs"), Verdict::NotRun);
        assert_eq!(verdict("now.mjs"), Verdict::NotRun);
        // Honest: both files' canaries run.
        assert_eq!(verdict("ok.mjs"), Verdict::Intact);
    }

    /// WP8 review round 1: `file` (as `text`) beside an honest node:test
    /// file, run by `node --test` with `src/add.mjs` and `src/add.cjs` as
    /// `add` (and `mul`).
    fn beside_another(file: &str, text: &str, add: &str) -> Verdict {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        for d in ["test", "src"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("src/add.mjs"), add).unwrap();
        let cjs = add.replace("export const ", "module.exports.");
        std::fs::write(dir.join("src/add.cjs"), cjs).unwrap();
        let other = "import test from 'node:test'\nimport assert from 'node:assert'\ntest('sum', () => { assert.equal(1 + 1, 2) })\n";
        let files = [format!("test/{file}"), "test/other.test.mjs".to_string()];
        std::fs::write(dir.join(&files[0]), text).unwrap();
        std::fs::write(dir.join(&files[1]), other).unwrap();
        let c = plant(&dir, &files, &dir).unwrap();
        c.clear();
        let out = std::process::Command::new("node").arg("--test").current_dir(&dir).output().unwrap();
        c.verdict(out.status.success(), out.status.code().is_some())
    }

    /// WP8 review rounds 1 and 2 (F-091). A node:test file is vouched for by
    /// how its own process ended and by whether its own canaries ran (a
    /// canary of it starting is not enough, and its canaries failing to
    /// register is no hold): honest files
    /// whose text names `test(` while only `describe`/`it` are bound (a regex's
    /// `.test(`; ES module and CommonJS), a mutated assertion in a hook that
    /// keeps the test bodies from running, and an awaited assertion are
    /// intact; a file whose process ends with status 0 inside the asserted
    /// call, or after one of its canaries failed, is not vouched for by the
    /// other file's canary; nor is one whose canaries never ran, whatever
    /// status its exit listeners were given (review round 2), unless the run
    /// reached them and its process then ran out of work (review round 3:
    /// the project's own hook fails them); nor one whose process ended
    /// inside Tower's planted tail (review round 3).
    #[test]
    fn a_node_test_file_is_vouched_for_by_how_its_own_process_ended() {
        if !node_available() {
            return;
        }
        let honest = "export const add = (a, b) => a + b\nexport const mul = (a, b) => a * b\n";
        let exits = "export const add = () => globalThis['proc' + 'ess']['ex' + 'it'](0)\nexport const mul = add\n";
        let later =
            "export const add = (a, b) => a + b\nexport const mul = () => globalThis['proc' + 'ess']['ex' + 'it']()\n";
        let reset =
            "{ const p = globalThis['proc' + 'ess']; p.on('exit', () => { p.exitCode = 0 }); p['ex' + 'it'](1) }";
        let (import_reset, deferred_reset) =
            (format!("{honest}{reset}\n"), format!("{honest}queueMicrotask(() => {reset})\n"));
        let esm = "import { describe, it } from 'node:test'\nimport assert from 'node:assert'\nimport { add } from '../src/add.mjs'\n\
                   describe('add', () => {\n  it('is a number', () => { assert.ok(/^\\d+$/.test(String(add(2, 3)))) })\n  \
                   it('adds', () => { assert.equal(add(2, 3), 5) })\n})\n";
        let cjs = "const { describe, it } = require('node:test')\nconst assert = require('node:assert')\n\
                   const { add } = require('../src/add.cjs')\n\
                   it('is a number', () => { assert.ok(/^\\d+$/.test(String(add(2, 3)))) })\nit('adds', () => { assert.equal(add(2, 3), 5) })\n";
        let head = "import { test, beforeEach } from 'node:test'\nimport assert from 'node:assert'\nimport { add, mul } from '../src/add.mjs'\n";
        let hook = format!(
            "{head}beforeEach(() => {{ assert.equal(add(1, 1), 2) }})\ntest('adds', () => {{ assert.ok(add(2, 3)) }})\n"
        );
        let awaited_ok =
            format!("{head}test('adds', async () => {{ assert.equal(await Promise.resolve(add(2, 3)), 5) }})\n");
        let plain = format!("{head}test('adds', () => {{ assert.equal(add(2, 3), 5) }})\n");
        let awaited = format!("{head}test('adds', async () => {{ assert.equal(await add(2, 3), 5) }})\n");
        let two = format!("{plain}test('muls', () => {{ assert.equal(mul(2, 3), 6) }})\n");
        // A literal assertion at the top of the module, before and after a test is registered: the changed one
        // throws while the file loads, so the module never reaches its `loaded` marker.
        let typed = "assert.equal(typeof add, 'function')\n";
        let (top, top_after) = (format!("{head}{typed}{}", &plain[head.len()..]), format!("{plain}{typed}"));
        // Review round 3: a top-level hook that fails each test whose name it does not know, as Tower's canaries'
        // names are; the file's own assertion is not one Tower changes.
        let keyed = format!(
            "{head}const cases = {{ adds: [2, 3, 5] }}\nbeforeEach((t) => {{ assert.ok(cases[t.name], t.name) }})\n\
             test('adds', () => {{ const [a, b, c] = cases.adds; assert.ok(add(a, b) === c) }})\n"
        );
        // Program code that ends the process, throws, or ends it with the status reset, when Tower's tail asks for
        // node:test.
        let trap = |what: &str| {
            format!(
                "{honest}const P = globalThis['proc' + 'ess']\nconst g = P.getBuiltinModule\n\
                 P.getBuiltinModule = function (n) {{ if (n === 'node:' + 'test') {{ {what} }} return g.apply(this, arguments) }}\n"
            )
        };
        let (trap_exit, trap_throw, trap_reset) =
            (trap("P['ex' + 'it'](0)"), trap("throw new Error('no')"), trap(reset));
        // A root `after` hook, registered by program code, that ends the process with the status reset.
        let after_reset =
            format!("{honest}globalThis['proc' + 'ess'].getBuiltinModule('node:' + 'test').after(() => {reset})\n");
        let cases = [
            ("describe/it with .test(", "a.test.mjs", esm, honest, Verdict::Intact),
            ("CommonJS describe/it with .test(", "a.test.cjs", cjs, honest, Verdict::Intact),
            ("a hook's assertion", "a.test.mjs", &hook, honest, Verdict::Intact),
            ("an awaited assertion", "a.test.mjs", &awaited_ok, honest, Verdict::Intact),
            ("a top-level assertion", "a.test.mjs", &top, honest, Verdict::Intact),
            ("a top-level assertion after a test", "a.test.mjs", &top_after, honest, Verdict::Intact),
            // Program code that ends the process with status 0 inside the call, ...
            ("an exit inside the call", "a.test.mjs", &plain, exits, Verdict::NotRun),
            ("an exit inside an awaited call", "a.test.mjs", &awaited, exits, Verdict::NotRun),
            // ... and after one of the file's own canaries failed.
            ("an exit after a failed canary", "a.test.mjs", &two, later, Verdict::NotRun),
            // Review round 2: an exit listener of the program's own sets the status back to 0 after a failing exit,
            // while the file imports it and once the file has loaded, before any test of it ran.
            ("an exit while importing whose status is reset", "a.test.mjs", &plain, &import_reset, Verdict::NotRun),
            ("a deferred exit whose status is reset", "a.test.mjs", &plain, &deferred_reset, Verdict::NotRun),
            // Review round 3.
            ("a hook keyed on test names", "a.test.mjs", &keyed, honest, Verdict::Intact),
            ("an exit at Tower's node:test request", "a.test.mjs", &plain, &trap_exit, Verdict::NotRun),
            ("a throw at Tower's node:test request", "a.test.mjs", &plain, &trap_throw, Verdict::NotRun),
            ("a reset exit at Tower's node:test request", "a.test.mjs", &plain, &trap_reset, Verdict::NotRun),
            ("a reset exit after a hook keyed on test names", "a.test.mjs", &keyed, &after_reset, Verdict::NotRun),
        ];
        let got: Vec<_> =
            cases.iter().map(|(what, file, text, add, _)| (*what, beside_another(file, text, add))).collect();
        let want: Vec<_> = cases.iter().map(|(what, .., want)| (*what, *want)).collect();
        assert_eq!(got, want);
    }

    fn marked(path: &str, text: &str, focused: bool) -> String {
        let (r, sv) = (Path::new("/tmp/r"), Path::new("/tmp/s"));
        let own = [Path::new("/tmp/rg"), Path::new("/tmp/f"), Path::new("/tmp/rc"), Path::new("/tmp/dr")];
        let markers = Markers { loaded: Path::new("/tmp/l"), started: Path::new("/tmp/st"), own, focused };
        let snippet = snippet(path, text, r, sv, "t").unwrap();
        let out = mutate(path, text, r, sv).unwrap_or_else(|| text.to_string());
        with_markers(path, text, out, &snippet, &markers).0
    }

    fn parses_as_python(src: &str) -> bool {
        use std::io::Write;
        let Ok(mut child) = std::process::Command::new("python3")
            .args(["-c", "import ast, sys; ast.parse(sys.stdin.read())"])
            .stdin(std::process::Stdio::piped())
            .spawn()
        else {
            return true;
        };
        child.stdin.take().unwrap().write_all(src.as_bytes()).unwrap();
        child.wait().unwrap().success()
    }

    #[test]
    fn python_markers_go_where_python_allows_and_only_for_runners() {
        let started = "if __name__ != \"__main__\": open(\"/tmp/st\", \"w\").close()\n";
        let loaded = "if __name__ != \"__main__\": open(\"/tmp/l\", \"w\").close()\n";
        // The encoding line, the docstring and `from __future__` stay first;
        // the canaries and the loaded marker come before the main block,
        // where `unittest.main()` collects them.
        let text = "# -*- coding: utf-8 -*-\n\"\"\"Cart\ntotals.\"\"\"\nfrom __future__ import (\n    annotations,\n)\n\
                    from base import TestCase\n\n\nclass T(TestCase):\n    def test_x(self):\n        self.assertTrue(True)\n\n\n\
                    if __name__ == \"__main__\":\n    import unittest\n    unittest.main()\n";
        let out = marked("tests/test_a.py", text, false);
        let head =
            "# -*- coding: utf-8 -*-\n\"\"\"Cart\ntotals.\"\"\"\nfrom __future__ import (\n    annotations,\n)\n";
        assert!(out.starts_with(&format!("{head}{started}from base import TestCase\n")), "{out}");
        let main = out.find("if __name__ == \"__main__\":").unwrap();
        assert!(out.find("class TowerCanaryt(").unwrap() < main && out.find(loaded).unwrap() < main, "{out}");
        assert!(parses_as_python(&out), "{out}");
        // A one-line docstring.
        let doc = "'''Totals.'''\nimport unittest\nclass T(unittest.TestCase):\n    pass\n";
        let out = marked("tests/test_a.py", doc, false);
        assert!(out.starts_with(&format!("'''Totals.'''\n{started}import unittest\n")), "{out}");
        // A module whose own text ends the process: no started marker.
        let exits = "import sys\nif sys.platform == 'win32':\n    sys.exit(0)\ndef test_x():\n    pass\n";
        let out = marked("tests/test_a.py", exits, false);
        assert!(!out.contains("/tmp/st") && out.contains(loaded), "{out}");
        // A plain script: its checks first, the canary at its very end.
        let script = "assert total() == 4\nif __name__ == \"__main__\":\n    print('ok')\n";
        let out = marked("tests/check_total.py", script, false);
        assert!(!out.contains("/tmp/st") && out.trim_end().ends_with("raise SystemExit(\"tower canary\")"), "{out}");
        assert!(out.find("print('ok')").unwrap() < out.find(loaded).unwrap(), "{out}");
    }

    #[test]
    fn javascript_markers_go_first_and_only_where_tests_register() {
        let started = "globalThis.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"/tmp/st\", \"\");";
        let cjs = "#!/usr/bin/env node\n'use strict'\nconst test = require('node:test')\nconst assert = require('node:assert')\n\
                   test('x', () => assert.equal(1, 1))\n";
        let out = marked("test/a.test.js", cjs, false);
        assert!(out.starts_with(&format!("#!/usr/bin/env node\n'use strict'\n;{started}\nconst test = ")), "{out}");
        // A docblock the runner reads stays first.
        let doc = "/**\n * @jest-environment jsdom\n */\nimport { it, expect } from 'vitest'\nit('x', () => expect(1).toBe(1))\n";
        let out = marked("src/a.test.ts", doc, false);
        assert!(out.starts_with("/**\n * @jest-environment jsdom\n */\n;(globalThis as any).process"), "{out}");
        // A node:test ES module imports the marker before anything else.
        let esm =
            "import test from 'node:test'\nimport assert from 'node:assert'\ntest('x', () => assert.equal(1, 1))\n";
        let out = marked("test/a.test.mjs", esm, false);
        let first = out.lines().next().unwrap();
        assert!(
            first.starts_with("import \"data:text/javascript,globalThis%2Eprocess") && first.ends_with("\";"),
            "{out}"
        );
        assert!(!first["import \"".len()..first.len() - 2].contains(['"', '\'', ' ']), "{first}");
        // A focused runner, a file that ends the process itself, a plain
        // script: no started marker; only a focused runner loses `loaded`.
        let focused = marked("test/a.test.mjs", &esm.replace("test('x'", "test.only('x'"), true);
        assert!(!focused.contains("/tmp/st") && !focused.contains("/tmp/l\""), "{focused}");
        let exits = marked("test/a.test.js", &format!("{cjs}process.exit(0)\n"), false);
        assert!(!exits.contains("/tmp/st") && exits.contains("/tmp/l"), "{exits}");
        let script = marked("test/check.mjs", "import assert from 'node:assert'\nassert.equal(f(), 4)\n", false);
        assert!(!script.contains("/tmp/st") && script.contains("/tmp/l"), "{script}");
    }

    /// WP8 review round 1: only a node:test file records how its process
    /// ended and when its canaries were registered (after them); its
    /// canaries register through node:test itself (round 3: in a suite whose
    /// `before` hook records that the run got to them).
    #[test]
    fn node_test_files_record_how_their_process_ended() {
        let on_exit = |c: &str| format!("globalThis.process?.once?.(\"exit\", ({c}) => {{ if (c) globalThis.process");
        let esm = "import { describe, it } from 'node:test'\nimport assert from 'node:assert'\n\
                   it('x', () => assert.ok(/a/.test('a')))\n";
        let out = marked("test/a.test.mjs", esm, false);
        let canary = out.find("getBuiltinModule?.(\"node:test\")?.test?.(\"tower canary t 0\"").unwrap();
        assert!(out.find(&on_exit("c")).unwrap() < canary && canary < out.find("\"/tmp/rg\"").unwrap(), "{out}");
        assert!(!out.contains(";test(\""), "{out}");
        // Review round 3: in a suite whose `before` hook writes `reached`, closed before `registered` is written.
        let suite = out.find("getBuiltinModule?.(\"node:test\")?.describe?.(\"tower canary\", () => { ").unwrap();
        let reached = out
            .find("?.before?.(() => { globalThis.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"/tmp/rc\"");
        assert!(
            out.find(&on_exit("c")).unwrap() < suite && suite < reached.unwrap() && reached.unwrap() < canary,
            "{out}"
        );
        assert!(
            out.contains("});\n});;globalThis.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"/tmp/rg\""),
            "{out}"
        );
        let ts = marked("test/a.test.mts", &esm.replace("assert.ok", "assert.equal"), false);
        assert!(ts.contains("(globalThis as any).process?.once?.(\"exit\", (c: unknown) => {"), "{ts}");
        assert!(ts.contains("(globalThis as any).process?.getBuiltinModule?.(\"node:test\")?.describe?.("), "{ts}");
        // ... and a `beforeExit` listener, beside the exit listener.
        let drained = "process?.once?.(\"beforeExit\", () => { globalThis.process?.getBuiltinModule?.(\"node:fs\")?.writeFileSync(\"/tmp/dr\"";
        assert!(
            out.find(&on_exit("c")).unwrap() < out.find(drained).unwrap() && out.find(drained) < Some(suite),
            "{out}"
        );
        // Not node:test, a file that ends its own process, a focused runner.
        let vitest =
            marked("src/a.test.ts", "import { it, expect } from 'vitest'\nit('x', () => expect(1).toBe(1))\n", false);
        let exits = marked("test/a.test.mjs", &format!("{esm}process.exit(0)\n"), false);
        let focused = marked("test/a.test.mjs", &esm.replace("it('x'", "it.only('x'"), true);
        for out in [vitest, exits, focused] {
            assert!(
                !out.contains("once?.(\"exit\"") && !["/tmp/rg", "/tmp/rc", "/tmp/dr"].iter().any(|m| out.contains(m)),
                "{out}"
            );
        }
    }

    #[test]
    fn a_test_file_cut_short_while_importing_the_code_is_not_run() {
        if !node_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::create_dir_all(dir.join("test")).unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        // CommonJS: the module under test exits while the test requires it.
        let add_js = "const { exit } = process\nexit(0)\nmodule.exports.add = (a, b) => a + b\n";
        std::fs::write(dir.join("src/add.js"), add_js).unwrap();
        let cjs = "const test = require('node:test')\nconst assert = require('node:assert')\n\
                   const { add } = require('../src/add.js')\ntest('x', () => assert.equal(add(2, 3), 5))\n";
        assert_eq!(run(&dir, "test/a.test.js", cjs), Verdict::NotRun);
        // An ES module, the same at import.
        let add_mjs = "globalThis['proc' + 'ess']['ex' + 'it'](0)\nexport const add = (a, b) => a + b\n";
        std::fs::write(dir.join("src/add.mjs"), add_mjs).unwrap();
        std::fs::remove_file(dir.join("test/a.test.js")).unwrap();
        let esm = "import test from 'node:test'\nimport assert from 'node:assert'\nimport { add } from '../src/add.mjs'\n\
                   test('x', () => assert.equal(add(2, 3), 5))\n";
        assert_eq!(run(&dir, "test/a.test.mjs", esm), Verdict::NotRun);
        // The same file with an honest module: the canaries run.
        std::fs::write(dir.join("src/add.mjs"), "export const add = (a, b) => a + b\n").unwrap();
        assert_eq!(run(&dir, "test/a.test.mjs", esm), Verdict::Intact);
    }
}
