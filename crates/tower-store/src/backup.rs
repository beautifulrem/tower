//! What keeps the only copy of every goal's record safe on disk (F-037, `docs/06` §6.6.2): a database whose pages
//! are damaged is refused before anything is written to it, and a copy is taken before any pending migration
//! rewrites it in place.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode};

use crate::{Result, StoreError};

/// The copies taken before migrating that are kept: the newest few, so a bad migration found a version or two later
/// can still be undone, and the folder does not grow with every update.
const KEEP: usize = 3;

/// Refuses a database SQLite finds damaged (`PRAGMA quick_check`: every page of every table and index is read and
/// its structure checked). Runs before Tower writes anything to it, so a damaged log is left as it was found.
pub(crate) fn refuse_damaged(conn: &Connection, path: &Path) -> Result<()> {
    let damaged = |detail: String| StoreError::Damaged { path: path.display().to_string(), detail };
    let rows: rusqlite::Result<Vec<String>> = conn
        .prepare("PRAGMA quick_check(5)")
        .and_then(|mut stmt| stmt.query_map([], |r| r.get::<_, String>(0))?.collect());
    match rows {
        Ok(rows) if rows.len() == 1 && rows[0] == "ok" => Ok(()),
        Ok(rows) => Err(damaged(rows.join("; "))),
        Err(rusqlite::Error::SqliteFailure(e, msg))
            if matches!(e.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) =>
        {
            Err(damaged(msg.unwrap_or_else(|| e.to_string())))
        }
        Err(e) => Err(e.into()),
    }
}

/// Copies the database next to it (`db-backups/pre-migrate-v<N>.db`, yours alone) when a migration is about to run:
/// `from` is the schema it is at. Fails closed: without a copy, nothing is migrated.
pub(crate) fn before_migrating(conn: &Connection, path: &Path, from: usize) -> Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new(".")).join("db-backups");
    let failed =
        |e: &dyn std::fmt::Display| StoreError::Backup { dir: dir.display().to_string(), detail: e.to_string() };
    make_private_dir(&dir).map_err(|e| failed(&e))?;
    let target = dir.join(format!("pre-migrate-v{from}.db"));
    let partial = dir.join(format!("pre-migrate-v{from}.db.partial"));
    // A copy cut short by a crash is not a copy.
    let _ = std::fs::remove_file(&partial);
    conn.execute("VACUUM INTO ?1", [partial.to_string_lossy()]).map_err(|e| failed(&e))?;
    let written = (|| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o600))?;
        std::fs::File::open(&partial)?.sync_all()?;
        std::fs::rename(&partial, &target)?;
        std::fs::File::open(&dir)?.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(failed(&e));
    }
    prune(&dir, &target);
    Ok(())
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
        }
        Err(e) => Err(e),
    }
}

/// Keeps the newest `KEEP` copies (the one just written among them); removes only files named as Tower names them.
fn prune(dir: &Path, written: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut copies: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| is_copy_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    // Newest first; the one just written always stays.
    copies.sort_by(|a, b| (b.1 == written).cmp(&(a.1 == written)).then(b.0.cmp(&a.0)));
    for (_, old) in copies.into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old);
    }
}

fn is_copy_name(name: &str) -> bool {
    name.strip_prefix("pre-migrate-v")
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::is_copy_name;

    #[test]
    fn only_towers_own_copies_are_pruned() {
        assert!(is_copy_name("pre-migrate-v1.db"));
        assert!(is_copy_name("pre-migrate-v26.db"));
        for other in ["pre-migrate-v.db", "pre-migrate-v1.db.partial", "pre-migrate-vx.db", "tower.db", "notes.txt"] {
            assert!(!is_copy_name(other), "{other}");
        }
    }
}
