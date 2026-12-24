//! F-037: the event log is the only copy of every goal's record. A migration rewrites it in place (24 and 25 did),
//! so a copy is taken before any pending migration runs, and a database whose pages are damaged is refused before
//! anything is written to it.

use std::path::Path;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OpenFlags};
use tower_core::EventKind;
use tower_core::contract::Contract;
use tower_core::i18n::Lang;
use tower_store::{NewGoal, NewProject, Store};

/// Schema 1, as the first Tower created it.
const V1_SCHEMA: &str = include_str!("fixtures/schema_v1.sql");

/// A database the first Tower wrote: schema 1, one goal and three events.
fn v1_database(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(V1_SCHEMA).unwrap();
    conn.pragma_update(None, "user_version", 1).unwrap();
    conn.execute(
        "INSERT INTO projects (id, name, root, base_branch, test_command, created_at)
         VALUES ('prj_1', 'web', '/r/web', 'main', 'npm test', 1000)",
        [],
    )
    .unwrap();
    let contract = serde_json::to_string(&Contract::quick("Fix the checkout", None, Lang::En)).unwrap();
    conn.execute(
        "INSERT INTO goals (id, seq, project_id, title, state, mode, contract, run_no, created_at, updated_at)
         VALUES ('G-0001', 1, 'prj_1', 'Fix the checkout', 'ready', 'idle', ?1, 0, 1000, 2000)",
        [contract],
    )
    .unwrap();
    for (i, payload) in [
        r#"{"kind":"goal_created","title":"Fix the checkout"}"#,
        r#"{"kind":"state_changed","from":"draft","to":"ready"}"#,
        r#"{"kind":"steered","text":"use Money"}"#,
    ]
    .iter()
    .enumerate()
    {
        conn.execute(
            "INSERT INTO events (goal_id, at, kind, source, payload) VALUES ('G-0001', ?1, 'x', 'human', ?2)",
            rusqlite::params![1000 + i as i64, payload],
        )
        .unwrap();
    }
}

fn user_version(path: &Path) -> i64 {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

fn events(path: &Path) -> i64 {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    conn.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0)).unwrap()
}

fn backups(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("db-backups"))
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// The latest schema, after migrating.
fn latest() -> i64 {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tower.db");
    drop(Store::open(&db).unwrap());
    user_version(&db)
}

#[test]
fn a_backup_is_taken_before_migrating() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tower.db");
    v1_database(&db);

    let store = Store::open(&db).unwrap();
    drop(store);

    assert_eq!(user_version(&db), latest(), "the database itself is migrated");
    let backup = dir.path().join("db-backups/pre-migrate-v1.db");
    assert!(backup.is_file(), "a copy of the database as it was: {:?}", backups(dir.path()));
    assert_eq!(user_version(&backup), 1, "the copy is of schema 1, taken before any migration ran");
    assert_eq!(events(&backup), 3, "with the whole event log");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&backup).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "the copy is yours alone, like the database: {mode:o}");
    let dir_mode = std::fs::metadata(dir.path().join("db-backups")).unwrap().permissions().mode();
    assert_eq!(dir_mode & 0o077, 0, "{dir_mode:o}");
}

/// A copy that cannot be written stops the migration: the database stays as it was, for a Tower that can copy it.
#[test]
fn a_migration_without_a_backup_does_not_run() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tower.db");
    v1_database(&db);
    // Something that is not a folder where the copies go.
    std::fs::write(dir.path().join("db-backups"), "not a folder").unwrap();

    let err = Store::open(&db).expect_err("no copy, no migration");

    assert!(err.to_string().contains("backup"), "{err}");
    assert_eq!(user_version(&db), 1, "not migrated");
    assert_eq!(events(&db), 3);
}

/// Honest use: a database that is up to date opens as before, with no copy made.
#[test]
fn an_up_to_date_database_opens_without_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tower.db");
    drop(Store::open(&db).unwrap());
    let mut store = Store::open(&db).unwrap();
    let p = store
        .add_project(NewProject {
            name: "p".into(),
            root: "/tmp/p".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    drop(store);
    drop(Store::open(&db).unwrap());

    assert!(backups(dir.path()).is_empty(), "{:?}", backups(dir.path()));
    let store = Store::open(&db).unwrap();
    assert_eq!(store.projects().unwrap()[0].id, p.id);
}

/// The copies are bounded: the newest few are kept, older ones go, and nothing else in the folder is touched.
#[test]
fn only_the_newest_copies_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tower.db");
    v1_database(&db);
    let folder = dir.path().join("db-backups");
    std::fs::create_dir(&folder).unwrap();
    let old = SystemTime::now() - Duration::from_secs(86_400);
    for (i, n) in [20, 21, 22, 23].iter().enumerate() {
        let f = folder.join(format!("pre-migrate-v{n}.db"));
        std::fs::write(&f, "old").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(old + Duration::from_secs(i as u64 * 60))
            .unwrap();
    }
    std::fs::write(folder.join("notes.txt"), "mine").unwrap();

    drop(Store::open(&db).unwrap());

    assert_eq!(
        backups(dir.path()),
        ["notes.txt", "pre-migrate-v1.db", "pre-migrate-v22.db", "pre-migrate-v23.db"],
        "the new copy and the two newest before it"
    );
}

/// A database with a few hundred events, closed (its write-ahead log folded in).
fn database_with_events(db: &Path) {
    let mut store = Store::open(db).unwrap();
    let p = store
        .add_project(NewProject {
            name: "p".into(),
            root: "/tmp/p".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let g = store
        .create_goal(NewGoal {
            project_id: p.id,
            title: "Fix the checkout".into(),
            contract: Contract::quick("Fix the checkout", None, Lang::En),
        })
        .unwrap();
    for i in 0..400 {
        store.append(&g.id, EventKind::Steered { text: format!("{i}: {}", "x".repeat(900)), said: None }).unwrap();
    }
    drop(store);
    assert!(!Path::new(&format!("{}-wal", db.display())).exists(), "the log is folded into the file");
}

/// Damaged pages are found at open, before anything is written: Tower refuses the database and leaves it as it is,
/// for a backup to be restored (or the damage looked at), rather than appending to a log it cannot read whole.
#[test]
fn a_damaged_database_is_refused_and_left_unwritten() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tower.db");
    database_with_events(&db);
    let mut bytes = std::fs::read(&db).unwrap();
    let page = match u16::from_be_bytes([bytes[16], bytes[17]]) {
        1 => 65_536,
        n => n as usize,
    };
    let pages = bytes.len() / page;
    assert!(pages > 20, "{pages} pages");
    // Pages written last hold events (never the schema, which the first pages hold): their headers become garbage.
    for p in [pages - 6, pages - 4, pages - 2] {
        bytes[p * page..p * page + 64].fill(0x55);
    }
    std::fs::write(&db, &bytes).unwrap();

    let err = Store::open(&db).expect_err("a damaged database is refused");

    assert!(err.to_string().contains("damaged"), "{err}");
    assert_eq!(std::fs::read(&db).unwrap(), bytes, "nothing was written to it");
    assert!(backups(dir.path()).is_empty(), "no copy of a damaged database replaces a good one");
}
