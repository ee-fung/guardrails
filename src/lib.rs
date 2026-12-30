pub mod changelog;
pub mod commit;
pub mod docs;
pub mod git;
pub mod hygiene;
pub mod install;
pub mod release;
pub mod runner;
pub mod selftest;
pub mod sync;

use std::path::{Path, PathBuf};

/// git hook 直接执行时 git 可能注入 GIT_DIR 等环境变量，清理后从当前目录发现仓库。
pub fn hook_pre_commit() -> i32 {
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_COMMON_DIR",
    ] {
        std::env::remove_var(key);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Ok(repo) = git::discover_repo(&cwd) else {
        return 0;
    };
    let Ok(root) = git::repo_work_dir(&repo) else {
        return 0;
    };
    if std::env::set_current_dir(&root).is_err() {
        eprintln!("pre-commit: 无法进入仓库根目录 {}", root.display());
        return 1;
    }
    let summary = runner::run(&root, false);
    if summary.ok() {
        println!("pre-commit: {}", format_summary_line(summary));
        0
    } else {
        println!("pre-commit: 检查没过，提交被拒。完整检查命令：guardrails check");
        1
    }
}

pub fn hook_commit_msg(msg_file: &Path) -> i32 {
    commit::commit_msg_hook(msg_file)
}

pub fn format_summary_line(s: runner::Summary) -> String {
    format!(
        "# total pass={} fail={} skip={} errors={}",
        s.pass, s.fail, s.skip, s.errors
    )
}
