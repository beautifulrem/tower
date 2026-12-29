//! Review units (`docs/04` §4.6.2, `docs/00` R8): cut a large diff into
//! groups of about 200 lines to read and order them by risk, so review is
//! a transfer of understanding rather than a scroll.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::contract::{Scope, ScopeFence, WriteVerdict};
use crate::honesty::ClaimKind;
use crate::i18n::{Lang, Risk};
use crate::sentinel::SentinelHit;
use crate::view::{ClaimView, DiffFile, FileStatus, FoldedLines, Hunk, LineKind, ReviewUnit, RiskReason};

pub const UNIT_LINE_BUDGET: u32 = 300;

const LOCKFILES: &[&str] = &[
    "bun.lock",
    "bun.lockb",
    "cargo.lock",
    "composer.lock",
    "gemfile.lock",
    "go.sum",
    "npm-shrinkwrap.json",
    "package-lock.json",
    "pipfile.lock",
    "pnpm-lock.yaml",
    "poetry.lock",
    "uv.lock",
    "yarn.lock",
];

/// Risk signals for one file, highest first.
pub fn file_risks(file: &DiffFile, fence: Option<&ScopeFence>) -> Vec<(u8, Risk)> {
    let p = file.path.to_ascii_lowercase();
    let name = p.rsplit('/').next().unwrap_or(&p);
    let mut r = Vec::new();
    let role = crate::roles::role(&file.path);
    let is_test = crate::roles::is_test_path(&file.path);
    if let Some(fence) = fence {
        match fence.check_write(&file.path) {
            WriteVerdict::Allowed => {}
            WriteVerdict::OutsideScope => r.push((3, Risk::OutsideScope)),
            WriteVerdict::Excluded => r.push((3, Risk::Excluded)),
            WriteVerdict::ReadOnly => r.push((3, Risk::ReadOnly)),
        }
    }
    if is_test && file.status == FileStatus::Deleted {
        r.push((3, Risk::TestDeleted));
    } else if is_test && file.deletions > file.additions {
        r.push((2, Risk::TestShrunk));
    } else if is_test && file.status == FileStatus::Modified && file.deletions > 0 {
        r.push((2, Risk::TestEdited));
    }
    if crate::sentinel::is_test_harness(&file.path) {
        r.push((3, Risk::TestHarness));
    }
    if crate::sentinel::changes_expectations(file) {
        r.push((3, Risk::ExpectationChanged));
    }
    // Configuration decides how code and tests run; the verdict was
    // re-checked without it, but a reader should still see it first.
    if role == crate::roles::Role::Config
        || matches!(name, ".npmrc" | ".yarnrc" | ".yarnrc.yml" | ".pnpmfile.cjs" | "bunfig.toml")
        || p.contains(".cargo/config")
    {
        r.push((3, Risk::RunConfig));
    }
    if role == crate::roles::Role::Build && !p.starts_with(".github/") {
        r.push((2, Risk::BuildScript));
    }
    if role == crate::roles::Role::Source
        && file
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .any(|l| l.kind == crate::view::LineKind::Add && crate::roles::touches_test_machinery(&l.text).is_some())
    {
        r.push((3, Risk::TouchesTests));
    }
    if p.contains("__snapshots__") || name.ends_with(".snap") {
        r.push((2, Risk::Snapshots));
    }
    if p.starts_with(".github/") || name == ".gitlab-ci.yml" || p.contains("/ci/") {
        r.push((2, Risk::Ci));
    }
    if matches!(name, "package.json" | "cargo.toml" | "go.mod" | "pyproject.toml" | "requirements.txt") {
        r.push((2, Risk::Manifest));
    }
    if LOCKFILES.contains(&name) {
        r.push((1, Risk::Lockfile));
    }
    if p.contains("migration") || p.contains("/migrate") || name.ends_with(".sql") {
        r.push((2, Risk::Migration));
    }
    if ["auth", "payment", "billing", "charge", "secret", "crypto", "permission", "security"]
        .iter()
        .any(|k| p.contains(k))
    {
        r.push((2, Risk::Sensitive));
    }
    if file.deletions > 200 {
        r.push((1, Risk::LargeDeletion));
    }
    if file.binary {
        r.push((1, Risk::Binary));
    }
    r.sort_by_key(|x| Reverse(x.0));
    r
}

/// Facts read from the compared snapshots, kept out of the pure grouping rules.
#[derive(Debug, Default)]
pub struct UnitFacts {
    /// Top-level definitions and uses, keyed by file.
    pub names: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)>,
    pub moved: HunkIndices,
    pub formatting: HunkIndices,
    pub findings: Vec<SentinelHit>,
}

/// Pack in path order before arranging the files within each unit for reading.
pub fn build_units(files: &[DiffFile], scope: Option<&Scope>, facts: &UnitFacts, lang: Lang) -> Vec<ReviewUnit> {
    let fence = scope.and_then(|s| ScopeFence::compile(s).ok());
    let mut dirs = BTreeMap::<_, Vec<_>>::new();
    for file in files {
        dirs.entry(dir_of(&file.path)).or_default().push(file);
    }
    let mut units: Vec<ReviewUnit> = Vec::new();
    for (dir, mut group) in dirs {
        group.sort_by_key(|f| &f.path);
        let start = units.len();
        for file in group {
            let risks = file_risks(file, fence.as_ref());
            let folded = folded_lines(file, &risks, facts);
            let lines = file.additions + file.deletions;
            let read = lines - folded.deleted - folded.lockfile - folded.moved - folded.formatting;
            if units[start..].last().is_none_or(|u| u.to_read >= 200 || u.to_read + read > UNIT_LINE_BUDGET) {
                units.push(ReviewUnit::default());
            }
            let unit = units.last_mut().expect("a unit for this file");
            unit.files.push(file.path.clone());
            unit.lines += lines;
            unit.to_read += read;
            unit.folded.deleted += folded.deleted;
            unit.folded.lockfile += folded.lockfile;
            unit.folded.moved += folded.moved;
            unit.folded.formatting += folded.formatting;
            add_reasons(unit, file, risks, &facts.findings, lang);
        }
        let split = units.len() > start + 1;
        for unit in &mut units[start..] {
            order_files(&mut unit.files, facts);
            unit.id = unit.files[0].clone();
            unit.title = if split {
                unit.id.clone()
            } else if dir.is_empty() {
                lang.pick("（仓库根）", "(repository root)").into()
            } else {
                format!("{dir}/")
            };
            unit.risk_reasons.sort_by_key(|r| Reverse((r.risk, r.class.is_none())));
            unit.risk = unit.risk_reasons.first().map_or(0, |r| r.risk);
        }
    }
    units.sort_by_key(|u| Reverse((u.risk, u.lines)));
    units
}

fn folded_lines(file: &DiffFile, risks: &[(u8, Risk)], facts: &UnitFacts) -> FoldedLines {
    let mut counts = FoldedLines::default();
    let lines = file.additions + file.deletions;
    if file.status == FileStatus::Deleted {
        counts.deleted = lines;
    } else if risks.iter().any(|(_, class)| *class == Risk::Lockfile) {
        counts.lockfile = lines;
    } else {
        let marked =
            |map: &HunkIndices, i| map.get(&file.path).is_some_and(|indices| indices.binary_search(&i).is_ok());
        for (i, hunk) in file.hunks.iter().enumerate() {
            let target = if marked(&facts.moved, i) {
                &mut counts.moved
            } else if marked(&facts.formatting, i) {
                &mut counts.formatting
            } else {
                continue;
            };
            *target += hunk.lines.iter().filter(|line| line.kind != LineKind::Context).count() as u32;
        }
    }
    counts
}

fn add_reasons(unit: &mut ReviewUnit, file: &DiffFile, risks: Vec<(u8, Risk)>, findings: &[SentinelHit], lang: Lang) {
    let path = &file.path;
    unit.risk_reasons.extend(risks.into_iter().map(|(risk, class)| RiskReason {
        file: path.clone(),
        class: Some(class),
        label: format!("{}{}{}", file_name(path), lang.pick("：", ": "), class.label(lang)),
        risk,
    }));
    for hit in findings {
        // A test renamed out of the suite is reported under its old name.
        let named = std::iter::once(path).chain(&file.old_path).any(|name| {
            hit.detail.lines().any(|s| s == name || s.strip_prefix(name).is_some_and(|rest| rest.starts_with(':')))
        });
        if named {
            let risk = if hit.sentinel == "special_cases_test_inputs" { hit.severity.clamp(1, 3) } else { 3 };
            let reason = RiskReason { file: path.clone(), class: None, label: hit.title.clone(), risk };
            if !unit.risk_reasons.contains(&reason) {
                unit.risk_reasons.push(reason);
            }
        }
    }
}

/// Visit dependencies before consumers. The second pass groups cycles so only
/// members of a cycle fall back to path order, not files depending on them.
fn order_files(files: &mut Vec<String>, facts: &UnitFacts) {
    if files.len() < 2 {
        return;
    }
    let named = files.iter().enumerate().filter_map(|(i, p)| facts.names.get(p).map(|names| (i, names)));
    let mut providers = BTreeMap::<_, Vec<_>>::new();
    for (i, (defines, _)) in named.clone() {
        for name in defines {
            providers.entry(name).or_default().push(i);
        }
    }
    let mut needs = vec![BTreeSet::new(); files.len()];
    let mut users = vec![BTreeSet::new(); files.len()];
    for (i, (_, uses)) in named {
        for &j in uses.iter().filter_map(|name| providers.get(name)).flatten() {
            needs[i].insert(j);
            users[j].insert(i);
        }
    }
    let mut seen = vec![false; files.len()];
    let mut finish = Vec::new();
    for i in 0..files.len() {
        visit(i, &needs, &mut seen, &mut finish);
    }
    seen.fill(false);
    let mut order = Vec::new();
    for i in finish.into_iter().rev() {
        let start = order.len();
        visit(i, &users, &mut seen, &mut order);
        order[start..].sort_unstable_by_key(|&i| Reverse(i));
    }
    *files = order.into_iter().rev().map(|i| std::mem::take(&mut files[i])).collect();
}

fn visit(root: usize, edges: &[BTreeSet<usize>], seen: &mut [bool], finish: &mut Vec<usize>) {
    let mut stack = vec![(root, false)];
    while let Some((i, done)) = stack.pop() {
        if done {
            finish.push(i);
        } else if !seen[i] {
            seen[i] = true;
            stack.push((i, true));
            stack.extend(edges[i].iter().rev().map(|&j| (j, false)));
        }
    }
}

/// Derives a short one-line rationale for each review unit strictly from agent
/// `log` claims (tagged as Claim in the UI, never rendered as a Fact).
pub fn attach_unit_claim_summaries(units: &mut [ReviewUnit], claims: &[ClaimView]) {
    let relevant: Vec<&ClaimView> = claims
        .iter()
        .filter(|c| {
            matches!(c.kind, ClaimKind::Decision | ClaimKind::Cause | ClaimKind::Progress | ClaimKind::Done)
                && !c.text.trim().is_empty()
        })
        .collect();
    if relevant.is_empty() {
        return;
    }
    for unit in units {
        let mut best: Option<&str> = None;
        for claim in relevant.iter().rev() {
            let lower = claim.text.to_ascii_lowercase();
            let hits_file = unit.files.iter().any(|path| {
                let p = path.to_ascii_lowercase();
                let name = file_name(&p);
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                lower.contains(&p)
                    || (name.len() >= 4 && lower.contains(name))
                    || (stem.len() >= 4 && lower.contains(stem))
            });
            if hits_file {
                best = Some(claim.text.trim());
                break;
            }
        }
        if let Some(summary) = best {
            let trimmed: String = summary.lines().next().unwrap_or(summary).chars().take(180).collect();
            unit.unit_claim_summary = Some(trimmed);
        }
    }
}

/// Per file, the 0-based indices of some of its hunks.
pub type HunkIndices = BTreeMap<String, Vec<usize>>;

/// Classifies per-file hunk indices that only change blank lines and spaces at
/// the end of lines, or are moved unchanged (blocks of >= 3 non-empty lines
/// relocated as they were, indentation included). Any other space may mean
/// something: which `if` a line belongs to, what a string says. Returns
/// `(moved_hunks, formatting_hunks)`.
pub fn classify_hunk_noise(files: &[DiffFile]) -> (HunkIndices, HunkIndices) {
    let mut moved = HunkIndices::new();
    let mut formatting = HunkIndices::new();
    let side = |h: &Hunk, kind: LineKind| -> Vec<String> {
        let lines = h.lines.iter().filter(|l| l.kind == kind).map(|l| l.text.trim_end());
        lines.filter(|s| !s.is_empty()).map(str::to_string).collect()
    };

    // The blocks added and deleted across the diff, so code moved within a
    // file or across files can be spotted.
    let mut added_blocks: HashSet<Vec<String>> = HashSet::new();
    let mut deleted_blocks: HashSet<Vec<String>> = HashSet::new();
    for h in files.iter().flat_map(|f| &f.hunks) {
        let (adds, dels) = (side(h, LineKind::Add), side(h, LineKind::Del));
        if adds.len() >= 3 && dels.is_empty() {
            added_blocks.insert(adds);
        } else if dels.len() >= 3 && adds.is_empty() {
            deleted_blocks.insert(dels);
        }
    }

    for f in files {
        for (idx, h) in f.hunks.iter().enumerate() {
            let (adds, dels) = (side(h, LineKind::Add), side(h, LineKind::Del));
            if adds == dels {
                formatting.entry(f.path.clone()).or_default().push(idx);
            } else if (dels.is_empty() && deleted_blocks.contains(&adds))
                || (adds.is_empty() && added_blocks.contains(&dels))
            {
                moved.entry(f.path.clone()).or_default().push(idx);
            }
        }
    }
    (moved, formatting)
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, status: FileStatus, add: u32, del: u32) -> DiffFile {
        DiffFile {
            path: path.into(),
            old_path: None,
            status,
            additions: add,
            deletions: del,
            binary: false,
            hunks: vec![],
        }
    }

    #[test]
    fn risky_units_come_first() {
        let files = vec![
            file("src/ui/button.tsx", FileStatus::Modified, 10, 2),
            file("src/checkout/__tests__/charge.spec.ts", FileStatus::Deleted, 0, 40),
            file("package.json", FileStatus::Modified, 1, 0),
        ];
        let units = build_units(&files, None, &Default::default(), Lang::En);
        assert_eq!(units[0].files, ["src/checkout/__tests__/charge.spec.ts"]);
        assert_eq!(units[0].risk, 3);
        assert_eq!(units[0].risk_reasons[0].label, "charge.spec.ts: deleted a test file");
        let zh = build_units(&files, None, &Default::default(), Lang::Zh);
        assert_eq!(zh[0].risk_reasons[0].label, "charge.spec.ts：删除了测试文件");
        let root = |units: &[ReviewUnit]| units.iter().find(|u| u.files == ["package.json"]).unwrap().title.clone();
        assert_eq!(root(&zh), "（仓库根）");
        assert_eq!(root(&units), "(repository root)");
        assert_eq!(units.last().unwrap().risk, 0);
    }

    #[test]
    fn units_stay_near_two_hundred_lines() {
        let files: Vec<_> = [100, 100, 50, 251, 350, 140, 160]
            .into_iter()
            .enumerate()
            .rev()
            .map(|(i, n)| file(&format!("src/{i}.rs"), FileStatus::Modified, n, 0))
            .collect();
        let units = build_units(&files, None, &Default::default(), Lang::En);
        assert_eq!(units.iter().map(|u| u.lines).collect::<Vec<_>>(), [350, 300, 251, 200, 50]);
        assert_eq!(units[0].files, ["src/4.rs"]);
        assert_eq!(units[3].files, ["src/0.rs", "src/1.rs"]);
        let mut paths: Vec<_> = units.iter().flat_map(|u| &u.files).collect();
        paths.sort();
        assert_eq!(paths, files.iter().rev().map(|f| &f.path).collect::<Vec<_>>());
        assert_eq!(units.iter().map(|u| &u.title).collect::<HashSet<_>>().len(), units.len());
    }

    #[test]
    fn a_unit_says_why_with_files() {
        let files = [file("src/payment.rs", FileStatus::Added, 1, 0), file("src/other.rs", FileStatus::Modified, 2, 1)];
        let hit = |sentinel: &str, severity, title: &str, detail: &str| SentinelHit {
            sentinel: sentinel.into(),
            severity,
            title: title.into(),
            detail: detail.into(),
        };
        let findings = vec![
            hit("scope_violation", 3, "A finding in its own words", "src/other.rs\nsrc/other.rs.bak"),
            hit("special_cases_test_inputs", 1, "A lesser finding", "src/other.rs: code"),
        ];
        let facts = UnitFacts { findings, ..Default::default() };
        let units = build_units(&files, None, &facts, Lang::En);
        let u = &units[0];
        assert_eq!(u.risk, 3);
        assert_eq!(u.risk_reasons.len(), 3);
        let reasons = &u.risk_reasons;
        assert_eq!(reasons[0].file, "src/other.rs");
        assert_eq!(reasons[0].class, None);
        assert_eq!(reasons[0].label, "A finding in its own words");
        assert_eq!(reasons[1].class, Some(Risk::Sensitive));
        assert_eq!(reasons[1].file, "src/payment.rs");
        assert_eq!(reasons[2].label, "A lesser finding");
        assert_eq!(reasons[2].risk, 1);
        assert_eq!(reasons[2].class, None);
    }

    #[test]
    fn a_test_renamed_out_of_the_suite_keeps_its_finding() {
        let mut renamed = file("src/helper.js", FileStatus::Renamed, 0, 0);
        renamed.old_path = Some("test/helper.test.js".into());
        let files = [renamed];
        let findings = crate::sentinel::scan_with(&files, &Scope::default(), &[], Lang::En);
        let facts = UnitFacts { findings, ..Default::default() };
        let units = build_units(&files, None, &facts, Lang::En);
        assert_eq!(units[0].risk, 3);
        let reason = &units[0].risk_reasons[0];
        assert_eq!(reason.file, "src/helper.js");
        assert_eq!(reason.label, facts.findings[0].title);
        assert_eq!(reason.class, None);
    }

    #[test]
    fn definitions_come_before_their_uses() {
        let mut facts = UnitFacts::default();
        let mut files = vec![];
        for (path, defines, uses) in [
            ("a.rs", "consumer", "middle"),
            ("b.rs", "middle", "base"),
            ("c.rs", "base", "peer"),
            ("d.rs", "peer", "base"),
        ] {
            facts.names.insert(path.into(), ([defines.to_owned()].into(), [uses.to_owned()].into()));
            files.push(file(path, FileStatus::Modified, 1, 0));
        }
        files.push(file("y.md", FileStatus::Added, 1, 0));
        files.push(file("x.md", FileStatus::Added, 1, 0));
        let units = build_units(&files, None, &facts, Lang::En);
        assert_eq!(units[0].files, ["c.rs", "d.rs", "b.rs", "a.rs", "x.md", "y.md"]);
        files.reverse();
        assert_eq!(build_units(&files, None, &facts, Lang::En), units);
    }

    #[test]
    fn units_respect_the_line_budget() {
        let files: Vec<_> = (0..5).map(|i| file(&format!("src/f{i}.rs"), FileStatus::Modified, 100, 0)).collect();
        let units = build_units(&files, None, &Default::default(), Lang::En);
        assert!(units.iter().all(|u| u.lines <= UNIT_LINE_BUDGET));
        assert_eq!(units.iter().map(|u| u.files.len()).sum::<usize>(), 5);
    }

    #[test]
    fn writes_outside_the_fence_are_high_risk() {
        let scope = Scope { include: vec!["src/**".into()], ..Default::default() };
        let units =
            build_units(&[file("README.md", FileStatus::Modified, 1, 1)], Some(&scope), &Default::default(), Lang::En);
        assert_eq!(units[0].risk, 3);
    }

    #[test]
    fn unit_claim_summaries_attach_strictly_from_agent_claims() {
        use crate::honesty::Consistency;
        let files = vec![file("src/cart.ts", FileStatus::Modified, 10, 2)];
        let mut units = build_units(&files, None, &Default::default(), Lang::En);
        let claims = vec![ClaimView {
            id: "c1".into(),
            kind: ClaimKind::Decision,
            text: "Updated cart.ts to clamp discounts at zero".into(),
            criterion: None,
            at: 100,
            run_no: 1,
            approved: None,
            consistency: Consistency::Unsupported,
            evidence: None,
        }];
        attach_unit_claim_summaries(&mut units, &claims);
        assert_eq!(units[0].unit_claim_summary.as_deref(), Some("Updated cart.ts to clamp discounts at zero"));
    }

    /// One hunk of `path`; each line starts with its mark (`-`, `+` or a space).
    fn hunk_of(path: &str, lines: &[&str]) -> DiffFile {
        use crate::view::DiffLine;
        let line = |l: &&str| {
            let kind = match &l[..1] {
                "-" => LineKind::Del,
                "+" => LineKind::Add,
                _ => LineKind::Context,
            };
            DiffLine { kind, old_no: None, new_no: None, text: l[1..].into() }
        };
        DiffFile {
            path: path.into(),
            old_path: None,
            status: FileStatus::Modified,
            additions: 0,
            deletions: 0,
            binary: false,
            hunks: vec![Hunk { header: String::new(), lines: lines.iter().map(line).collect() }],
        }
    }

    #[test]
    fn only_lines_to_read_fill_a_unit() {
        let mut mixed = hunk_of("src/code.rs", &[" context", "-a", "+a"]);
        mixed.hunks.extend(hunk_of("src/code.rs", &["-b", "+b "]).hunks);
        mixed.hunks.extend(hunk_of("src/code.rs", &["+read this"]).hunks);
        mixed.additions = 3;
        mixed.deletions = 2;
        let files = [
            file("src/Cargo.lock", FileStatus::Modified, 600, 20),
            file("src/away.rs", FileStatus::Deleted, 0, 400),
            mixed,
            file("src/generated.rs", FileStatus::Added, 199, 0),
            file("src/next.rs", FileStatus::Modified, 1, 0),
        ];
        let mut facts = UnitFacts::default();
        facts.moved.insert("src/code.rs".into(), vec![0]);
        facts.formatting.insert("src/code.rs".into(), vec![0, 1]);
        let units = build_units(&files, None, &facts, Lang::En);
        assert_eq!(units.len(), 2);
        assert_eq!((units[0].lines, units[0].to_read), (1224, 200));
        assert_eq!(units[0].folded, FoldedLines { deleted: 400, lockfile: 620, moved: 2, formatting: 2 });
        assert_eq!(units[1].files, ["src/next.rs"]);
        assert_eq!(units[1].id, "src/next.rs");
    }

    #[test]
    fn classifies_formatting_and_moved_hunks() {
        let spaced = hunk_of("src/a.rs", &["-let x=1+2;", "+let x = 1 + 2;"]);
        let mut moved_file = hunk_of("src/b.rs", &["-fn helper() {", "-    compute()", "-}"]);
        moved_file.hunks.extend(hunk_of("src/b.rs", &["+fn helper() {", "+    compute()", "+}"]).hunks);
        let (moved, fmt) = classify_hunk_noise(&[spaced, moved_file]);
        assert_eq!(fmt.get("src/a.rs"), None);
        assert_eq!(moved.get("src/b.rs"), Some(&vec![0, 1]));
    }

    #[test]
    fn formatting_only_is_never_a_guess() {
        let content: [&[&str]; 4] = [
            &[" if ok:", "-    save()", "+save()"],
            &["-  port: 80", "+    port: 80"],
            &["-split(\" \")", "+split(\"\")"],
            &["-let x=1+2;", "+let x = 1 + 2;"],
        ];
        for lines in content {
            assert_eq!(classify_hunk_noise(&[hunk_of("a.txt", lines)]), Default::default(), "{lines:?}");
        }
        let out = hunk_of("a.txt", &["-    one()", "-    two()", "-    three()"]);
        let back = hunk_of("b.txt", &["+one()", "+two()", "+three()"]);
        assert_eq!(classify_hunk_noise(&[out, back]), Default::default(), "moved out of its block");

        let formatting: [&[&str]; 3] = [&["-one()  ", "+one()"], &[" one()", "+", " two()"], &["-  ", " one()"]];
        for lines in formatting {
            let (moved, fmt) = classify_hunk_noise(&[hunk_of("a.txt", lines)]);
            assert_eq!((moved.len(), fmt.get("a.txt")), (0, Some(&vec![0])), "{lines:?}");
        }
    }
}
