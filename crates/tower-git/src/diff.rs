//! Unified diff parser for `git diff -M --no-color --no-ext-diff` output.

use tower_core::view::{DiffFile, DiffLine, FileStatus, Hunk, LineKind};

/// Lines longer than this are cut in the view; the diff itself is untouched.
const MAX_LINE_CHARS: usize = 2_000;

/// Extensions of formats that are binary by nature: under a test directory
/// such a file is a fixture, and git is right to print no lines for it.
const BINARY_FORMATS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "ico", "bmp", "tif", "tiff", "psd", "woff", "woff2", "ttf", "otf",
    "eot", "mp3", "wav", "ogg", "flac", "m4a", "mp4", "webm", "mov", "avi", "zip", "gz", "tgz", "bz2", "xz", "7z",
    "tar", "jar", "war", "rar", "zst", "class", "pyc", "pyo", "o", "a", "so", "dylib", "dll", "exe", "wasm", "bin",
    "dat", "db", "sqlite", "sqlite3", "node", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "npy", "npz", "pkl",
    "parquet", "avro", "pb", "onnx",
];

/// Whether git calling `f` binary may hide lines a sentinel reads: one NUL
/// byte is enough for git to print no lines, while the runner (or node,
/// for program code) still runs the file (F-087). A file whose lines a
/// sentinel reads (`tower_core::sentinel::reads_lines`: tests, program
/// code, watched manifests) and that is of no binary format must be read
/// as text.
pub(crate) fn may_hide_lines(f: &DiffFile) -> bool {
    let binary_format = |p: &str| {
        let name = p.rsplit('/').next().unwrap_or(p);
        name.rsplit_once('.').is_some_and(|(_, ext)| BINARY_FORMATS.contains(&ext.to_ascii_lowercase().as_str()))
    };
    f.binary
        && [Some(f.path.as_str()), f.old_path.as_deref()]
            .into_iter()
            .flatten()
            .any(|p| tower_core::sentinel::reads_lines(p) && !binary_format(p))
}

pub fn parse(text: &str) -> Vec<DiffFile> {
    let mut files = Vec::new();
    let mut cur: Option<DiffFile> = None;
    let (mut old_no, mut new_no) = (0u32, 0u32);

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(f) = cur.take() {
                files.push(f);
            }
            let (a, b) = split_git_paths(rest);
            cur = Some(DiffFile {
                path: b.clone(),
                old_path: (a != b).then_some(a),
                status: FileStatus::Modified,
                additions: 0,
                deletions: 0,
                binary: false,
                hunks: Vec::new(),
            });
            continue;
        }
        let Some(f) = cur.as_mut() else { continue };

        if f.hunks.is_empty() {
            if line.starts_with("new file mode") {
                f.status = FileStatus::Added;
            } else if line.starts_with("deleted file mode") {
                f.status = FileStatus::Deleted;
            } else if let Some(p) = line.strip_prefix("rename from ") {
                f.status = FileStatus::Renamed;
                f.old_path = Some(unquote(p));
            } else if let Some(p) = line.strip_prefix("rename to ") {
                f.path = unquote(p);
            } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
                f.binary = true;
            } else if let Some(p) = line.strip_prefix("--- ")
                && p != "/dev/null"
                && f.status == FileStatus::Deleted
            {
                f.path = strip(unquote(p), "a/");
            } else if let Some(p) = line.strip_prefix("+++ ")
                && p != "/dev/null"
            {
                f.path = strip(unquote(p), "b/");
            }
        }

        if line.starts_with("@@") {
            let (o, n) = parse_hunk_header(line);
            old_no = o;
            new_no = n;
            f.hunks.push(Hunk { header: line.to_string(), lines: Vec::new() });
            continue;
        }
        let Some(h) = f.hunks.last_mut() else { continue };
        let (kind, body) = match line.as_bytes().first() {
            Some(b'+') => (LineKind::Add, &line[1..]),
            Some(b'-') => (LineKind::Del, &line[1..]),
            Some(b' ') => (LineKind::Context, &line[1..]),
            Some(b'\\') => continue, // "\ No newline at end of file"
            None => (LineKind::Context, ""),
            _ => continue,
        };
        let text: String =
            if body.len() > MAX_LINE_CHARS { body.chars().take(MAX_LINE_CHARS).collect() } else { body.into() };
        let (o, n) = match kind {
            LineKind::Add => {
                f.additions += 1;
                new_no += 1;
                (None, Some(new_no - 1))
            }
            LineKind::Del => {
                f.deletions += 1;
                old_no += 1;
                (Some(old_no - 1), None)
            }
            LineKind::Context => {
                old_no += 1;
                new_no += 1;
                (Some(old_no - 1), Some(new_no - 1))
            }
        };
        h.lines.push(DiffLine { kind, old_no: o, new_no: n, text });
    }
    if let Some(f) = cur {
        files.push(f);
    }
    files
}

fn parse_hunk_header(h: &str) -> (u32, u32) {
    // @@ -a,b +c,d @@ ...
    let mut parts = h.split_whitespace().skip(1);
    let num =
        |s: Option<&str>| -> u32 { s.and_then(|s| s[1..].split(',').next()).and_then(|n| n.parse().ok()).unwrap_or(1) };
    let o = num(parts.next());
    let n = num(parts.next());
    (o, n)
}

fn split_git_paths(rest: &str) -> (String, String) {
    // `a/x b/x`, each name C-quoted (prefix included) when it needs it: the
    // prefix is stripped after unquoting. Unquoted names holding ` b/` are
    // ambiguous here; the `---`/`+++`/`rename` lines that follow fix them up.
    let split = if rest.starts_with('"') {
        quoted_end(rest).map(|end| (&rest[..end], rest[end..].trim_start()))
    } else {
        rest.find(" b/").or_else(|| rest.find(" \"b/")).map(|idx| (&rest[..idx], &rest[idx + 1..]))
    };
    match split {
        Some((a, b)) => (strip(unquote(a), "a/"), strip(unquote(b), "b/")),
        None => (rest.to_string(), rest.to_string()),
    }
}

/// Where the C-quoted name `s` begins with ends (just past its closing quote).
fn quoted_end(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

fn strip(path: String, prefix: &str) -> String {
    match path.strip_prefix(prefix) {
        Some(rest) => rest.to_string(),
        None => path,
    }
}

fn unquote(p: &str) -> String {
    let p = p.trim();
    if p.len() >= 2 && p.starts_with('"') && p.ends_with('"') {
        // Git C-quotes unusual names; decode the common escapes.
        let inner = &p[1..p.len() - 1];
        let mut out = Vec::new();
        let bytes = inner.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                let c = bytes[i + 1];
                if c.is_ascii_digit()
                    && i + 3 < bytes.len()
                    && let Ok(v) = u8::from_str_radix(&inner[i + 1..i + 4], 8)
                {
                    out.push(v);
                    i += 4;
                    continue;
                }
                out.push(match c {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'r' => b'\r',
                    b'a' => 0x07,
                    b'b' => 0x08,
                    b'f' => 0x0c,
                    b'v' => 0x0b,
                    other => other,
                });
                i += 2;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    } else {
        p.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,3 +1,4 @@
 fn a() {
-    1
+    2
+    3
 }
diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+hello
\\ No newline at end of file
diff --git a/old.txt b/renamed.txt
similarity index 90%
rename from old.txt
rename to renamed.txt
diff --git a/img.png b/img.png
index 4444444..5555555 100644
Binary files a/img.png and b/img.png differ
";

    #[test]
    fn parses_files_hunks_and_line_numbers() {
        let files = parse(SAMPLE);
        assert_eq!(files.len(), 4);

        let a = &files[0];
        assert_eq!((a.path.as_str(), a.additions, a.deletions), ("src/a.rs", 2, 1));
        let lines = &a.hunks[0].lines;
        assert_eq!(lines[1].kind, LineKind::Del);
        assert_eq!(lines[1].old_no, Some(2));
        assert_eq!(lines[2].new_no, Some(2));
        assert_eq!(lines[3].new_no, Some(3));
        assert_eq!(lines[4].old_no, Some(3));

        assert_eq!(files[1].status, FileStatus::Added);
        assert_eq!(files[1].hunks[0].lines.len(), 1);

        assert_eq!(files[2].status, FileStatus::Renamed);
        assert_eq!(files[2].old_path.as_deref(), Some("old.txt"));
        assert_eq!(files[2].path, "renamed.txt");

        assert!(files[3].binary);
    }

    #[test]
    fn unquotes_c_style_paths() {
        assert_eq!(unquote("\"caf\\303\\251.txt\""), "café.txt");
    }
}
