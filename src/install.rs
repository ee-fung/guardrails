use std::path::{Path, PathBuf};

use crate::runner::Summary;
use crate::{git, runner};

const AGENTS_MD: &str = include_str!("../AGENTS.md");
const MARKDOWNLINT_JSON: &str = include_str!("../.markdownlint.json");

#[derive(Debug)]
pub struct InstallReport {
    pub repo_root: PathBuf,
    pub copied: usize,
    pub skipped: usize,
    pub copy_failed: usize,
    pub exclude_count: usize,
    pub check: Summary,
}

impl InstallReport {
    pub fn ok(&self) -> bool {
        self.copy_failed == 0 && self.check.ok()
    }

    pub fn summary_line(&self) -> String {
        format!(
            "copy {} 个文件，skip {} 个，失败 {}；# total pass={} fail={} skip={} errors={}",
            self.copied,
            self.skipped,
            self.copy_failed,
            self.check.pass,
            self.check.fail,
            self.check.skip,
            self.check.errors
        )
    }
}

pub fn resolve_guardrails_binary() -> Result<PathBuf, String> {
    if let Some(custom) = std::env::var_os("GUARDRAILS_BIN").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(custom);
        return std::fs::canonicalize(&p).map_err(|e| format!("GUARDRAILS_BIN 无效（{e}）"));
    }
    let current = std::env::current_exe().map_err(|e| format!("定位当前二进制失败：{e}"))?;
    if let Ok(canon) = std::fs::canonicalize(current) {
        return Ok(canon);
    }
    if let Some(bin) = crate::docs::find_in_path("guardrails") {
        return std::fs::canonicalize(&bin).map_err(|e| e.to_string());
    }
    Err("无法定位 guardrails 二进制路径".to_string())
}

fn remove_existing_file(path: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(path).is_ok() {
        std::fs::remove_file(path)
            .map_err(|err| format!("清理旧文件 {} 失败：{err}", path.display()))?;
    }
    Ok(())
}

fn make_hook_link(target_bin: &Path, dst: &Path) -> Result<(), String> {
    remove_existing_file(dst)?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target_bin, dst)
            .map_err(|err| format!("创建符号链接 {} 失败：{err}", dst.display()))
    }
    #[cfg(not(unix))]
    {
        std::fs::copy(target_bin, dst)
            .map(|_| ())
            .map_err(|err| format!("复制二进制到 {} 失败：{err}", dst.display()))
    }
}

fn update_exclude(repo: &gix::Repository, managed: &[String]) -> Result<usize, String> {
    let exclude = repo.common_dir().join("info/exclude");
    if let Some(parent) = exclude.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("创建 info 目录失败：{err}"))?;
    }
    let mut content = std::fs::read_to_string(&exclude).unwrap_or_default();
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    for rel in managed {
        if !content.lines().any(|line| line == rel) {
            content.push_str(rel);
            content.push('\n');
        }
    }
    std::fs::write(&exclude, content).map_err(|err| format!("写入 info/exclude 失败：{err}"))?;
    Ok(managed.len())
}

pub fn install(repo_arg: &Path, force: bool) -> Result<InstallReport, String> {
    if !repo_arg.is_dir() {
        return Err(format!("目录不存在：{}", repo_arg.display()));
    }
    let repo = git::open_repo(repo_arg)?;
    let root = git::repo_work_dir(&repo)?;
    let bin = resolve_guardrails_binary()?;
    // 先完成配置写入，失败时在文件与 index 变更之前退出。
    git::set_hooks_path(&repo, ".githooks")?;

    enum Item {
        File(&'static str, &'static str),
        Link(&'static str),
    }
    let items = [
        Item::Link(".githooks/pre-commit"),
        Item::Link(".githooks/commit-msg"),
        Item::File("AGENTS.md", AGENTS_MD),
        Item::File(".markdownlint.json", MARKDOWNLINT_JSON),
    ];

    let (mut copied, mut skipped, mut copy_failed) = (0usize, 0usize, 0usize);
    let mut managed: Vec<String> = Vec::new();

    for item in items {
        let (rel, kind) = match &item {
            Item::File(rel, content) => (*rel, Some(*content)),
            Item::Link(rel) => (*rel, None),
        };
        let dst = root.join(rel);
        if std::fs::symlink_metadata(&dst).is_ok() && !force {
            skipped += 1;
            println!("skip  {rel}（已存在）");
            continue;
        }
        if let Some(parent) = dst.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                copy_failed += 1;
                println!("FAIL  {rel}（创建目录失败：{err}）");
                continue;
            }
        }
        let outcome = match kind {
            Some(content) => remove_existing_file(&dst).and_then(|_| {
                std::fs::write(&dst, content)
                    .map_err(|err| format!("写入 {} 失败：{err}", dst.display()))
            }),
            None => make_hook_link(&bin, &dst),
        };
        match outcome {
            Ok(()) => {
                managed.push(rel.to_string());
                copied += 1;
                println!("copy  {rel}");
            }
            Err(err) => {
                copy_failed += 1;
                println!("FAIL  {rel}（{err}）");
            }
        }
    }

    if !managed.is_empty() {
        git::untrack_paths(&repo, &managed)?;
    }
    let exclude_count = update_exclude(&repo, &managed)?;
    println!("hook  core.hooksPath=.githooks");
    println!("ignore  .git/info/exclude（{exclude_count} 个路径，不随仓库提交）");

    println!("== 目标仓库检查");
    let check = runner::run(&root, false);
    println!(
        "\n{check_summary}",
        check_summary = InstallReport {
            repo_root: root.clone(),
            copied,
            skipped,
            copy_failed,
            exclude_count,
            check
        }
        .summary_line()
    );

    Ok(InstallReport {
        repo_root: root,
        copied,
        skipped,
        copy_failed,
        exclude_count,
        check,
    })
}

pub fn install_cli(force: bool, repo_arg: &Path) -> i32 {
    match install(repo_arg, force) {
        Ok(report) => {
            if report.ok() {
                0
            } else {
                1
            }
        }
        Err(err) => {
            eprintln!("{err}");
            1
        }
    }
}
