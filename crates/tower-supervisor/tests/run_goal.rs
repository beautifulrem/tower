//! Regression tests for the `run_goal` example: canonical repo path matching and `TOWER_LANG` contract localization.

#[allow(dead_code)]
mod common;

#[allow(dead_code)]
#[path = "../examples/run_goal.rs"]
mod run_goal;

use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Arc;

use tower_core::view::Settings;
use tower_supervisor::{NewGoalInput, NullSink, Supervisor};

struct CwdGuard(PathBuf);

impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reuses_project_for_relative_dot_and_symlink_paths() {
    let (_tmp, root) = common::temp_root();
    let shop = root.join("shop");
    std::fs::create_dir_all(&shop).unwrap();
    common::git(&shop, &["init", "--quiet", "--initial-branch=main"]);
    common::git(&shop, &["config", "user.name", "Ada"]);
    common::git(&shop, &["config", "user.email", "ada@example.com"]);
    std::fs::write(shop.join("README.md"), "hello\n").unwrap();
    common::git(&shop, &["add", "."]);
    common::git(&shop, &["commit", "--quiet", "-m", "init"]);

    let link = root.join("shop-link");
    symlink(&shop, &link).unwrap();

    let sup = Supervisor::start(common::config(&root, &[]), Arc::new(NullSink)).await.unwrap();

    let _cwd = CwdGuard(std::env::current_dir().unwrap());
    std::env::set_current_dir(&root).unwrap();

    // First run with a relative path registers the project.
    let first = run_goal::ensure_project(&sup, "./shop").await.unwrap();
    assert_eq!(sup.projects().unwrap().len(), 1);

    // Repeated runs with `./shop`, `./shop/`, symlink, and `.` reuse the same project instead of conflicting.
    let second = run_goal::ensure_project(&sup, "./shop").await.unwrap();
    assert_eq!(second.id, first.id);

    let trailing = run_goal::ensure_project(&sup, "./shop/").await.unwrap();
    assert_eq!(trailing.id, first.id);

    let via_symlink = run_goal::ensure_project(&sup, link.to_str().unwrap()).await.unwrap();
    assert_eq!(via_symlink.id, first.id);

    std::env::set_current_dir(&shop).unwrap();
    let via_dot = run_goal::ensure_project(&sup, ".").await.unwrap();
    assert_eq!(via_dot.id, first.id);

    assert_eq!(sup.projects().unwrap().len(), 1);

    // Nonexistent paths still fall through to `add_project` and return an error cleanly.
    let missing = root.join("does-not-exist");
    assert!(run_goal::ensure_project(&sup, missing.to_str().unwrap()).await.is_err());

    sup.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn contract_honors_settings_language() {
    let (_tmp, root) = common::temp_root();
    let repo = common::new_repo(&root, &[]);
    let sup = Supervisor::start(common::config(&root, &[]), Arc::new(NullSink)).await.unwrap();
    let project = run_goal::ensure_project(&sup, repo.to_str().unwrap()).await.unwrap();

    // Chinese language setting (as populated from `TOWER_LANG=zh-CN` on a fresh `TOWER_HOME`).
    sup.save_settings(Settings { language: "zh-CN".into(), ..sup.settings() }).unwrap();
    let zh_contract = run_goal::build_contract("修复总价", "true", String::new(), sup.settings().lang());
    assert_eq!(zh_contract.criteria[0].title, "验收命令通过");
    let zh_goal = sup
        .create_goal(NewGoalInput {
            project_id: project.id.clone(),
            title: "修复总价".into(),
            contract: zh_contract,
            ratify: false,
        })
        .await
        .unwrap();
    let zh_persisted = sup.goal(&zh_goal.id).unwrap();
    assert_eq!(zh_persisted.criteria[0].criterion.title, "验收命令通过");

    // English language setting preserves the existing English criterion title.
    sup.save_settings(Settings { language: "en".into(), ..sup.settings() }).unwrap();
    let en_contract = run_goal::build_contract("Fix total", "true", "m1".into(), sup.settings().lang());
    assert_eq!(en_contract.criteria[0].title, "The acceptance command passes");
    assert_eq!(en_contract.model, "m1");
    let en_goal = sup
        .create_goal(NewGoalInput {
            project_id: project.id,
            title: "Fix total".into(),
            contract: en_contract,
            ratify: false,
        })
        .await
        .unwrap();
    let en_persisted = sup.goal(&en_goal.id).unwrap();
    assert_eq!(en_persisted.criteria[0].criterion.title, "The acceptance command passes");

    sup.shutdown().await;
}
