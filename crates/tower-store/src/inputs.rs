//! What a verification ran with besides the snapshot and the contract (F-092, an amendment to ADR-242): the setup
//! command in effect, the project's held-out test patterns and the held-out tests' content. A result, and the
//! verified state, count only while these are what they were when it was recorded, as they count only for the
//! contract version it judged and the snapshot it ran on.
//!
//! What is left out, and why: a setup command Tower detects reads only the base checkout, a function of the base
//! commit, which the snapshot's commit names as its parent; the contract's own setup, network and scope are in the
//! contract version. Local files, the toolchain and Tower itself are not judged (see the ADR text in
//! `docs/backend-evolution/evidence/WP8.md`).

use sha2::{Digest, Sha256};

/// The setup command a verification runs: the contract's, else the project's. `None` when neither is set and Tower
/// detects one from the base checkout.
pub fn effective_setup<'a>(contract_setup: &'a str, project_setup: &'a str) -> Option<&'a str> {
    [contract_setup, project_setup].into_iter().find(|s| !s.trim().is_empty())
}

/// The key of a verification's inputs. `held_out` is [`held_out_digest`] of the held-out tests the verification
/// ran with; it is not part of the key when there are no held-out patterns. With patterns and no digest the
/// content is not known, and there is no key: nothing recorded without one counts.
pub fn key(contract_setup: &str, project_setup: &str, holdout: &[String], held_out: Option<&str>) -> Option<String> {
    let patterns: Vec<&str> = holdout.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    let held_out = if patterns.is_empty() { None } else { Some(held_out?) };
    let canonical = serde_json::json!({
        "setup": effective_setup(contract_setup, project_setup),
        "holdout": patterns,
        "held_out": held_out,
    });
    Some(hex(&Sha256::digest(canonical.to_string().as_bytes())))
}

/// One held-out file's part of [`held_out_digest`]: the SHA-256 of its content.
pub fn file_digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The digest of the held-out tests' content from each file's path and [`file_digest`], in whatever order they
/// come.
pub fn held_out_digest(files: impl IntoIterator<Item = (String, String)>) -> String {
    let mut each: Vec<(String, String)> = files.into_iter().collect();
    each.sort();
    let mut all = Sha256::new();
    for (path, sha) in &each {
        all.update(path.as_bytes());
        all.update([0]);
        all.update(sha.as_bytes());
        all.update([b'\n']);
    }
    hex(&all.finalize())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pats(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_setup_in_effect_is_the_contracts_then_the_projects() {
        assert_eq!(effective_setup("make deps", "npm ci"), Some("make deps"));
        assert_eq!(effective_setup("  ", "npm ci"), Some("npm ci"));
        assert_eq!(effective_setup("", " "), None);
        // The project's setup under the contract's is not an input.
        assert_eq!(key("make", "a", &[], None), key("make", "b", &[], None));
        assert_ne!(key("", "a", &[], None), key("", "b", &[], None));
        assert_ne!(key("", "a", &[], None), key("", "", &[], None));
    }

    #[test]
    fn held_out_patterns_and_content_are_inputs() {
        let digest = |files: &[(&str, &str)]| {
            held_out_digest(files.iter().map(|(p, t)| (p.to_string(), file_digest(t.as_bytes()))))
        };
        let a = digest(&[("holdout/a.sh", "x")]);
        let b = digest(&[("holdout/a.sh", "y")]);
        assert_ne!(a, b);
        assert_ne!(a, digest(&[("holdout/b.sh", "x")]));
        let both = digest(&[("b", "1"), ("a", "2")]);
        assert_eq!(both, digest(&[("a", "2"), ("b", "1")]), "order does not matter");
        let k = key("", "", &pats(&["holdout/**"]), Some(&a));
        assert!(k.is_some());
        assert_ne!(k, key("", "", &pats(&["holdout/**", "checks/**"]), Some(&a)));
        assert_ne!(k, key("", "", &pats(&["holdout/**"]), Some(&b)));
        assert_eq!(k, key("", "", &pats(&[" holdout/** ", ""]), Some(&a)), "as the copy reads the patterns");
        // Patterns with no known content: no key.
        assert_eq!(key("", "", &pats(&["holdout/**"]), None), None);
        // No patterns: a digest left from earlier settings is not an input.
        assert_eq!(key("", "", &[], Some(&a)), key("", "", &[], None));
        assert!(key("", "", &[], None).is_some());
    }
}
