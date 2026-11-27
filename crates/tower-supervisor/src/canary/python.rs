//! Where a Python test file's canary markers go (split from `canary.rs`).

/// Python: the canaries and the loaded marker go before a top-level
/// `if __name__ == "__main__":` block, so a script's `unittest.main()`
/// runs them too. The markers are written only when a runner imports the
/// module; run as a script, it picks its own tests.
pub(super) fn with_py_markers(text: &str, out: String, snippet: &str, loaded: &str, started: &str) -> String {
    let write = |p: &str| format!("if __name__ != \"__main__\": open(\"{p}\", \"w\").close()\n");
    // A plain script's canary stays at its very end, after its checks.
    let tests = snippet.contains("class TowerCanary");
    let (head, tail) = out.split_at(if tests { main_block(&out) } else { out.len() });
    let mut head = format!("{head}\n{}{snippet}", write(loaded));
    if !head.ends_with('\n') {
        head.push('\n');
    }
    let exits = text[..main_block(text)]
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .any(|l| ["exit(", "quit(", "SystemExit", ".main("].iter().any(|e| l.contains(e)));
    if tests && !exits {
        head.insert_str(py_prologue_end(&head), &write(started));
    }
    head + tail
}

/// The byte offset of a top-level `if __name__ == "__main__":` line, or
/// the end of `text`.
fn main_block(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("if __name__") && line.contains("__main__") {
            return at;
        }
        at += line.len();
    }
    text.len()
}

/// Where a Python module's first statement may go: after its comments
/// (an encoding line must stay in the first two), its docstring and its
/// `from __future__` imports, which must come first.
fn py_prologue_end(text: &str) -> usize {
    let (mut at, mut close, mut paren, mut doc) = (0, None::<&str>, false, true);
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if let Some(q) = close {
            close = (!t.contains(q)).then_some(q);
        } else if paren {
            paren = !t.contains(')');
        } else if t.is_empty() || t.starts_with('#') {
            // A comment, or an encoding or `#!` line.
        } else if let Some(q) = docstring_quote(t).filter(|_| doc) {
            doc = false;
            let body = t.trim_start_matches(['r', 'R', 'u', 'U']);
            if q.len() == 3 && !body[3..].contains(q) {
                close = Some(q);
            }
        } else if t.starts_with("from __future__ import") {
            doc = false;
            paren = t.contains('(') && !t.contains(')');
        } else {
            return at;
        }
        at += line.len();
    }
    at
}

fn docstring_quote(t: &str) -> Option<&'static str> {
    let t = t.trim_start_matches(['r', 'R', 'u', 'U']);
    ["\"\"\"", "'''", "\"", "'"].into_iter().find(|q| t.starts_with(q))
}
