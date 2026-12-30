use std::path::Path;

use crate::git;

const ARTIFACT_DIRS: &[&str] = &[
    "build",
    "dist",
    "out",
    "target",
    "coverage",
    "node_modules",
    ".next",
    ".nuxt",
    ".cache",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    "__pycache__",
];

const BINARY_SUFFIXES: &[&str] = &[
    ".pyc",
    ".apk",
    ".jar",
    ".class",
    ".dex",
    ".keystore",
    ".o",
    ".a",
    ".so",
    ".dylib",
    ".dll",
    ".exe",
];

const NON_PRODUCT_DIRS: &[&str] = &[
    "tools",
    "scripts",
    "hack",
    "scratch",
    "sandbox",
    "experiment",
    "experiments",
    "prototype",
    "prototypes",
    "work",
    ".idea",
    ".vscode",
];

fn has_parent_dir(path: &str, names: &[&str]) -> bool {
    let all: Vec<&str> = path.split('/').collect();
    all[..all.len().saturating_sub(1)]
        .iter()
        .any(|seg| names.contains(seg))
}

pub fn violation(raw_path: &str) -> Option<&'static str> {
    let p = raw_path.to_lowercase();
    let name = p.rsplit('/').next().unwrap_or(&p);
    if p.starts_with("readme.") || p == "agents.md" || p == "changelog.md" || name == ".env.example"
    {
        return None;
    }
    if p.ends_with(".md")
        || p.ends_with(".markdown")
        || p.ends_with(".rst")
        || p.ends_with(".adoc")
        || p.starts_with("docs/")
        || p.starts_with("doc/")
        || ["changelog", "contributing", "history", "todo", "notes"]
            .iter()
            .any(|prefix| p.starts_with(prefix))
    {
        return Some("非必要文档");
    }
    if name.ends_with(".log") || name.contains(".log.") || has_parent_dir(&p, &["logs"]) {
        return Some("日志");
    }
    if has_parent_dir(&p, ARTIFACT_DIRS) || BINARY_SUFFIXES.iter().any(|s| p.ends_with(s)) {
        return Some("构建产物或依赖目录");
    }
    if [
        ".tmp", ".temp", ".bak", ".orig", ".rej", ".swp", ".swo", "~",
    ]
    .iter()
    .any(|suffix| p.ends_with(suffix))
        || name == ".ds_store"
        || name == "thumbs.db"
        || name == ".env"
        || name.starts_with(".env.")
        || has_parent_dir(&p, &["tmp", "temp"])
    {
        return Some("临时文件或本地配置");
    }
    if has_parent_dir(&p, NON_PRODUCT_DIRS) {
        return Some("非产品工具或编辑器配置");
    }
    None
}

fn find_pycache(root: &Path, dir: &Path, found: &mut Option<String>) {
    if found.is_some() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if file_name == ".git" {
            continue;
        }
        if file_name == "__pycache__" || (file_name.ends_with(".pyc") && path.is_file()) {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            *found = Some(rel.to_string_lossy().replace('\\', "/"));
            return;
        }
        if path.is_dir() {
            find_pycache(root, &path, found);
        }
    }
}

pub fn audit_paths(paths: &[String]) -> Vec<(String, &'static str)> {
    paths
        .iter()
        .filter_map(|p| violation(p).map(|reason| (p.clone(), reason)))
        .collect()
}

pub fn run_hygiene_check(repo_root: &Path, repo: &gix::Repository) -> (usize, usize) {
    let mut pass = 0;
    let mut fail = 0;
    let tracked = git::tracked_paths(repo).unwrap_or_default();
    let bad = audit_paths(&tracked);
    if bad.is_empty() {
        pass += 1;
        println!("ok: 已跟踪文件通过仓库卫生检查");
    } else {
        for (path, reason) in bad {
            fail += 1;
            println!("FAIL: {reason} {path}");
        }
    }

    let mut found = None;
    find_pycache(repo_root, repo_root, &mut found);
    if let Some(rel) = found {
        fail += 1;
        println!("FAIL: Python 字节码缓存 {rel}");
    } else {
        pass += 1;
        println!("ok: 没有 Python 字节码缓存");
    }
    (pass, fail)
}
