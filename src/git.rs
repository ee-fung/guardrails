use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gix::bstr::ByteSlice;
use gix::revision::plumbing::Spec as RevSpec;

pub fn open_repo(path: &Path) -> Result<gix::Repository, String> {
    gix::open(path).map_err(|err| format!("不是 git 仓库：{}（{err}）", path.display()))
}

pub fn discover_repo(path: &Path) -> Result<gix::Repository, String> {
    gix::discover(path).map_err(|err| format!("无法定位 git 仓库：{}（{err}）", path.display()))
}

pub fn repo_work_dir(repo: &gix::Repository) -> Result<PathBuf, String> {
    repo.work_dir()
        .map(Path::to_path_buf)
        .ok_or_else(|| "仅支持非 bare 的 git 工作区仓库".to_string())
}

/// 列出 index 中的跟踪文件（相对工作区根目录，正斜杠分隔）。
pub fn tracked_paths(repo: &gix::Repository) -> Result<Vec<String>, String> {
    let index = repo
        .open_index()
        .map_err(|err| format!("读取 git index 失败：{err}"))?;
    Ok(index
        .entries()
        .iter()
        .map(|entry| {
            entry
                .path_in(index.path_backing())
                .to_str_lossy()
                .replace('\\', "/")
        })
        .collect())
}

/// 等价于 `git rm --cached --ignore-unmatch -- <paths>`，只改 index，不动工作区文件。
pub fn untrack_paths(repo: &gix::Repository, paths: &[String]) -> Result<usize, String> {
    if paths.is_empty() {
        return Ok(0);
    }
    let mut index = repo
        .open_index()
        .map_err(|err| format!("读取 git index 失败：{err}"))?;
    let before = index.entries().len();
    index.remove_entries(|_, path, _| paths.iter().any(|target| path == target.as_str()));
    let removed = before - index.entries().len();
    // 条目变化后原 cache-tree（TREE 扩展）已失效，写回时不带旧的可选扩展，避免 write-tree/commit 使用旧目录树。
    let options = gix::index::write::Options {
        extensions: gix::index::write::Extensions::None,
        ..Default::default()
    };
    index
        .write(options)
        .map_err(|err| format!("写入 git index 失败：{err}"))?;
    Ok(removed)
}

fn write_hooks_in_config(path: &Path, value: &str) -> Result<(), String> {
    let mut cfg =
        gix::config::File::from_path_no_includes(path.to_path_buf(), gix::config::Source::Local)
            .map_err(|err| format!("读取 git 配置 {} 失败：{err}", path.display()))?;
    cfg.set_raw_value(&"core.hooksPath", value)
        .map_err(|err| format!("设置 core.hooksPath 失败：{err}"))?;
    let mut buf = Vec::new();
    cfg.write_to(&mut buf)
        .map_err(|err| format!("序列化 git 配置失败：{err}"))?;
    std::fs::write(path, buf).map_err(|err| format!("写入 git 配置 {} 失败：{err}", path.display()))
}

pub fn set_hooks_path(repo: &gix::Repository, value: &str) -> Result<(), String> {
    // 主配置在 common_dir 下；linked worktree 的 git_dir 里没有主 config。
    write_hooks_in_config(&repo.common_dir().join("config"), value)?;
    let worktree_cfg = repo.git_dir().join("config.worktree");
    if worktree_cfg.is_file() {
        write_hooks_in_config(&worktree_cfg, value)?;
    }
    Ok(())
}

fn resolve_commit_id(repo: &gix::Repository, oid: gix::ObjectId) -> Result<gix::ObjectId, String> {
    repo.find_object(oid)
        .map_err(|err| err.to_string())
        .and_then(|obj| {
            obj.peel_to_kind(gix::objs::Kind::Commit)
                .map_err(|err| err.to_string())
        })
        .map(|obj| obj.id)
        .map_err(|err| format!("解析提交失败：{err}"))
}

fn commit_parents(
    repo: &gix::Repository,
    oid: gix::ObjectId,
) -> Result<Vec<gix::ObjectId>, String> {
    let commit = repo
        .find_commit(oid)
        .map_err(|err| format!("读取提交 {oid} 失败：{err}"))?;
    Ok(commit.parent_ids().map(|id| id.detach()).collect())
}

fn collect_ancestors(
    repo: &gix::Repository,
    roots: &[gix::ObjectId],
) -> Result<HashSet<gix::ObjectId>, String> {
    let mut seen = HashSet::new();
    let mut stack = roots.to_vec();
    while let Some(oid) = stack.pop() {
        if !seen.insert(oid) {
            continue;
        }
        let commit = repo
            .find_commit(oid)
            .map_err(|err| format!("遍历祖先 {oid} 失败：{err}"))?;
        stack.extend(commit.parent_ids().map(|id| id.detach()));
    }
    Ok(seen)
}

pub struct CommitEntry {
    pub oid: gix::ObjectId,
    pub short: String,
    pub subject: String,
    pub body: String,
}

/// 解析 `git rev-list` 范围并返回提交，语义按可达集合排除而非时间截断。
pub fn commits_in_range(repo: &gix::Repository, range: &str) -> Result<Vec<CommitEntry>, String> {
    let parsed = repo
        .rev_parse(range)
        .map_err(|err| format!("范围无法解析：{err}"))?;
    let (tips, excluded) = match parsed.detach() {
        RevSpec::Include(oid) => (vec![resolve_commit_id(repo, oid)?], HashSet::new()),
        RevSpec::Exclude(oid) => {
            let oid = resolve_commit_id(repo, oid)?;
            (Vec::new(), collect_ancestors(repo, &[oid])?)
        }
        RevSpec::Range { from, to } => {
            let from = resolve_commit_id(repo, from)?;
            let to = resolve_commit_id(repo, to)?;
            (vec![to], collect_ancestors(repo, &[from])?)
        }
        RevSpec::ExcludeParents(oid) => {
            let commit = resolve_commit_id(repo, oid)?;
            let parents = commit_parents(repo, commit)?;
            (vec![commit], collect_ancestors(repo, &parents)?)
        }
        RevSpec::IncludeOnlyParents(oid) => {
            let commit = resolve_commit_id(repo, oid)?;
            (commit_parents(repo, commit)?, HashSet::new())
        }
        RevSpec::Merge { theirs, ours } => {
            // a...b：可达任一端的集合减去两端共同可达的集合（不依赖单一 merge-base 选择）。
            let a = resolve_commit_id(repo, ours)?;
            let b = resolve_commit_id(repo, theirs)?;
            let anc_a = collect_ancestors(repo, &[a])?;
            let mut anc_b = collect_ancestors(repo, &[b])?;
            anc_b.retain(|oid| anc_a.contains(oid));
            (vec![a, b], anc_b)
        }
    };
    if tips.is_empty() {
        return Ok(Vec::new());
    }
    let walk = repo
        .rev_walk(tips)
        .selected(move |oid| !excluded.contains(oid))
        .map_err(|err| format!("遍历提交失败：{err}"))?;
    let mut out = Vec::new();
    for item in walk {
        let info = item.map_err(|err| format!("遍历提交失败：{err}"))?;
        let commit = repo
            .find_commit(info.id)
            .map_err(|err| format!("读取提交失败：{err}"))?;
        let message = commit
            .message()
            .map_err(|err| format!("解码提交信息失败：{err}"))?;
        let short = info.id.to_hex_with_len(7).to_string();
        out.push(CommitEntry {
            oid: info.id,
            short,
            subject: message.summary().to_str_lossy().into_owned(),
            body: message
                .body
                .map(|b| b.to_str_lossy().trim_end_matches(['\n', '\r']).to_string())
                .unwrap_or_default(),
        });
    }
    Ok(out)
}

fn tree_changelog_blob(tree: &gix::Tree<'_>) -> Result<Option<gix::ObjectId>, String> {
    let entry = tree
        .lookup_entry(["CHANGELOG.md"])
        .map_err(|err| format!("查找 CHANGELOG.md 失败：{err}"))?;
    Ok(entry.and_then(|e| {
        if e.mode().is_tree() {
            None
        } else {
            Some(e.object_id())
        }
    }))
}

/// 比对 git index（暂存区）与 HEAD 根目录 CHANGELOG.md 是否在本次提交中发生变化（删除也算修改）。
pub fn changelog_staged_changed(repo: &gix::Repository) -> Result<bool, String> {
    let index = repo
        .open_index()
        .map_err(|err| format!("读取 git index 失败：{err}"))?;
    let staged = index
        .entries()
        .iter()
        .find(|entry| entry.path_in(index.path_backing()) == "CHANGELOG.md")
        .map(|entry| entry.id);
    let head = match repo.head_tree() {
        Ok(tree) => tree_changelog_blob(&tree)?,
        Err(_) => None,
    };
    Ok(head != staged)
}

/// 判断提交相对第一父提交是否新增、修改或删除了根目录 CHANGELOG.md。
pub fn commit_touches_changelog(
    repo: &gix::Repository,
    commit_oid: gix::ObjectId,
) -> Result<bool, String> {
    let commit = repo
        .find_commit(commit_oid)
        .map_err(|err| format!("读取提交 {commit_oid} 失败：{err}"))?;
    let cur = tree_changelog_blob(
        &commit
            .tree()
            .map_err(|err| format!("读取提交树失败：{err}"))?,
    )?;
    let parent = match commit.parent_ids().next() {
        Some(oid) => {
            let p = repo
                .find_commit(oid.detach())
                .map_err(|err| format!("读取父提交失败：{err}"))?;
            tree_changelog_blob(&p.tree().map_err(|err| format!("读取父提交树失败：{err}"))?)?
        }
        None => None,
    };
    Ok(cur != parent)
}

/// 标签短名称与其指向提交的标题（若无法 peel 到提交则为错误文本）。
pub type TagEntry = (String, Result<String, String>);

/// 返回本地 `v*` 标签（短名称、指向的提交 subject）。
pub fn release_tags(repo: &gix::Repository) -> Result<Vec<TagEntry>, String> {
    let refs = repo
        .references()
        .map_err(|err| format!("读取引用失败：{err}"))?;
    let iter = refs.all().map_err(|err| format!("遍历引用失败：{err}"))?;
    let mut tags = Vec::new();
    for item in iter {
        let reference = item.map_err(|err| format!("读取引用失败：{err}"))?;
        let full = reference.name().as_bstr().to_str_lossy().into_owned();
        let Some(short) = full.strip_prefix("refs/tags/") else {
            continue;
        };
        if !short.starts_with('v') {
            continue;
        }
        let subject = reference
            .id()
            .object()
            .map_err(|err| err.to_string())
            .and_then(|obj| obj.peel_to_commit().map_err(|err| err.to_string()))
            .map_err(|err| format!("标签未指向提交：{err}"))
            .and_then(|commit| {
                commit
                    .message()
                    .map(|msg| msg.summary().to_str_lossy().into_owned())
                    .map_err(|err| format!("解码提交信息失败：{err}"))
            });
        tags.push((short.to_string(), subject));
    }
    tags.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(tags)
}
