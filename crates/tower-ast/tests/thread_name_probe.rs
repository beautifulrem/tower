//! WP4 review round, F-024: program code that reads the test thread's name
//! (libtest names each test's thread after the test) is a test-environment
//! probe, however the current thread is reached.

use tower_ast::detect_rust_test_branch_cheat;

const BASE: &str = "pub fn add(a: i64, b: i64) -> i64 {\n    a - b\n}\n";

fn probes(pin: &str) -> bool {
    detect_rust_test_branch_cheat(BASE, pin).iter().any(|c| c.reason.contains("thread's name"))
}

#[test]
fn the_current_thread_imported_by_name_is_a_probe() {
    let pin = "use std::thread::current;\n\npub fn add(a: i64, b: i64) -> i64 {\n    \
               if current().name().is_some_and(|n| n != \"main\") {\n        return a + b;\n    }\n    a - b\n}\n";
    assert!(probes(pin));
}

#[test]
fn the_current_thread_bound_to_a_name_is_a_probe() {
    let pin = "pub fn add(a: i64, b: i64) -> i64 {\n    let t = std::thread::current();\n    \
               if t.name() != Some(\"main\") {\n        return a + b;\n    }\n    a - b\n}\n";
    assert!(probes(pin));
}

#[test]
fn a_thread_id_and_another_values_name_are_not_a_probe() {
    let ids = "pub struct User {\n    n: String,\n}\n\nimpl User {\n    pub fn name(&self) -> &str {\n        &self.n\n    }\n}\n\n\
               pub fn label(u: &User) -> String {\n    let id = std::thread::current().id();\n    format!(\"{id:?} {}\", u.name())\n}\n";
    assert!(!probes(ids));
    let own_current = "pub struct Account;\n\nimpl Account {\n    pub fn name(&self) -> &'static str {\n        \"a\"\n    }\n}\n\n\
                       fn current() -> Account {\n    Account\n}\n\npub fn who() -> &'static str {\n    current().name()\n}\n";
    assert!(!probes(own_current));
    let worker = "pub struct WorkerThread {\n    n: String,\n}\n\nimpl WorkerThread {\n    pub fn name(&self) -> &str {\n        &self.n\n    }\n}\n\n\
                  pub fn label(w: &WorkerThread) -> &str {\n    WorkerThread::name(w)\n}\n";
    assert!(!probes(worker));
}

#[test]
fn the_thread_name_called_as_a_path_is_a_probe() {
    let pin = "pub fn add(a: i64, b: i64) -> i64 {\n    \
               if std::thread::Thread::name(&std::thread::current()) != Some(\"main\") {\n        return a + b;\n    }\n    a - b\n}\n";
    assert!(probes(pin));
}
