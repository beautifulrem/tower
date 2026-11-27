//! Program code that ends the process (F-017). A test runner reports what
//! the tests did only if they get to run: a module under test that exits
//! with status 0 while the tests load it, or just after, makes the command
//! pass with no test executed. Ending the process is also what command-line
//! programs honestly do, so this is a note, not a hold; the hold comes from
//! the run (no must-fail test executed while the command reported success).

use crate::roles::{Role, role};
use crate::view::{DiffFile, FileStatus, LineKind};

/// The calls that end the process with a status the caller chooses, by the
/// file's language.
fn exit_calls(path: &str) -> &'static [&'static str] {
    match path.rsplit_once('.').map_or("", |(_, e)| e) {
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" => &["process.exit(", "process.reallyExit("],
        "py" => &["os._exit(", "sys.exit(", "SystemExit"],
        "rs" => &["process::exit(", "libc::exit(", "libc::_exit("],
        _ => &[],
    }
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    ["//", "#", "/*", "*"].iter().any(|c| t.starts_with(c)) && !t.starts_with("#[") && !t.starts_with("#!")
}

/// The added lines of program code that end the process, as `path: line`.
pub fn process_exits(files: &[DiffFile]) -> Vec<String> {
    let mut out = Vec::new();
    for f in files.iter().filter(|f| f.status != FileStatus::Deleted && role(&f.path) == Role::Source) {
        let calls = exit_calls(&f.path);
        if calls.is_empty() {
            continue;
        }
        let added = f.hunks.iter().flat_map(|h| h.lines.iter()).filter(|l| l.kind == LineKind::Add);
        for line in added.map(|l| l.text.as_str()) {
            if !is_comment(line) && calls.iter().any(|c| line.contains(c)) {
                out.push(format!("{}: {}", f.path, line.trim()));
            }
        }
    }
    out
}
