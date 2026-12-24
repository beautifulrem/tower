//! What Tower puts in its data folder at start-up (the goal extension, the
//! demo engine) and what it clears away that a crash left behind.

use std::path::Path;

use crate::paths::Paths;
use crate::tree::remove_tree;

/// Removes what an interrupted verification or check left behind (Tower
/// quit or crashed mid-way). Nothing runs yet at this point. Only in a
/// folder that is clearly Tower's: absolute, and holding Tower's store
/// before this start opened it (`had_store`: opening creates the file).
pub(crate) fn sweep(paths: &Paths, had_store: bool) {
    if !paths.root.is_absolute() || !had_store {
        return;
    }
    for dir in ["verify", "verify-cache", "checks"] {
        let _ = remove_tree(&paths.root.join(dir));
    }
    if let Ok(entries) = std::fs::read_dir(paths.root.join("tmp")) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with("-verify") || name.ends_with("-base") || name.ends_with("-orig") {
                let _ = remove_tree(&e.path());
            }
        }
    }
}

pub(crate) fn install_demo_engine(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dst.parent().unwrap_or(Path::new("/")))?;
    std::fs::copy(src, dst)?;
    std::fs::set_permissions(dst, std::fs::Permissions::from_mode(0o755))
}

/// Copies the bundled extension into Tower's data directory, so runs never
/// load code from a location the agent or another tool might change.
pub(crate) fn install_extension(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dst)?;
    // Copy every extension TypeScript source (excluding unit tests) plus package.json,
    // so modular extension files (`shell_parse.ts`, `engines.ts`, `acp_tools.ts`, etc.)
    // are always bundled into Tower's private extension directory.
    if let Ok(entries) = std::fs::read_dir(src) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let include = (name.ends_with(".ts") && !name.ends_with(".test.ts")) || name == "package.json";
            if include {
                std::fs::copy(&path, dst.join(&name))?;
            }
        }
    }
    // Claude Code's adapter: its manifest and lockfile (installed on first use).
    let adapter = src.join("acp-adapter");
    if adapter.join("package-lock.json").is_file() {
        std::fs::create_dir_all(dst.join("acp-adapter"))?;
        for name in ["package.json", "package-lock.json"] {
            let to = dst.join("acp-adapter").join(name);
            let changed = std::fs::read(adapter.join(name)).ok() != std::fs::read(&to).ok();
            if changed {
                std::fs::copy(adapter.join(name), &to)?;
                // A new pin: install again.
                let _ = std::fs::remove_dir_all(dst.join("acp-adapter/node_modules"));
            }
        }
    }
    // The ACP bridge is started directly (`#!/usr/bin/env node`).
    if dst.join("acp.ts").exists() {
        std::fs::set_permissions(dst.join("acp.ts"), std::fs::Permissions::from_mode(0o755))?;
    }
    if !dst.join("index.ts").exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("tower-goal extension not found in {}", src.display()),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start-up sweep removes leftovers only from a folder that is
    /// Tower's (it holds Tower's store), never from wherever a stray
    /// TOWER_HOME points.
    #[test]
    fn the_sweep_clears_only_towers_own_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join("not-tower"));
        let dirs = ["verify/x", "verify-cache", "checks", "tmp/G-1-verify"];
        for d in dirs {
            std::fs::create_dir_all(paths.root.join(d)).unwrap();
        }
        sweep(&paths, paths.db().is_file());
        for d in dirs {
            assert!(paths.root.join(d).exists(), "{d} is not Tower's to remove");
        }

        // As Go leaves each module in its cache: a directory nothing can be removed from (F-136).
        use std::os::unix::fs::PermissionsExt;
        let module = paths.root.join("verify-cache/go/mod/m@v1");
        std::fs::create_dir_all(&module).unwrap();
        std::fs::write(module.join("m.go"), "package m\n").unwrap();
        std::fs::set_permissions(&module, std::fs::Permissions::from_mode(0o555)).unwrap();

        std::fs::write(paths.db(), "").unwrap();
        sweep(&paths, paths.db().is_file());
        for d in dirs {
            assert!(!paths.root.join(d).exists(), "{d} is a leftover in Tower's folder");
        }
    }
}
