use std::path::Path;

use regex::bytes::Regex;
use std::sync::OnceLock;

use crate::git;

const TYPES: &str = "feat fix docs style refactor perf test build ci revert chore";

fn subject_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?-u)^(?:feat|fix|docs|style|refactor|perf|test|build|ci|revert|chore)(?:\(.*\))?!?: ([\x20-\x7e]*[^\t\n\x0b\x0c\r ][\x20-\x7e]*)$",
        )
        .expect("commit subject regex is static and valid")
    })
}

fn release_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$")
            .expect("release regex is static and valid")
    })
}

pub fn check_message(subject: &str, body: &str) -> Result<(), String> {
    // UTF-8 字符数等于非 continuation byte 的数量，与原脚本的字符计数一致。
    let length = subject.chars().count();
    if length > 72 {
        return Err(format!("commit-msg: 标题 {length} 字符，超过 72"));
    }
    if !body.is_empty() {
        let lines = body.split('\n').count();
        return Err(format!(
            "commit-msg: 只写一行标题，不要正文与脚注（当前多了 {lines} 行）\n           破坏性变更用 !，例如 feat(scripts)!: drop the legacy flag"
        ));
    }
    if subject.ends_with('.') {
        return Err(format!("commit-msg: 标题不要以句号结尾：{subject}"));
    }
    let Some(caps) = subject_re().captures(subject.as_bytes()) else {
        return Err(format!(
            "commit-msg: 标题不符合约定式提交：{subject}\n\n期望：<type>(<scope>)!: <description>\n类型：{TYPES}\n描述：仅允许可打印 ASCII，且不能全为空白\n示例：feat(scripts): silence the shell install gate with one property"
        ));
    };
    let description = std::str::from_utf8(&caps[1]).unwrap_or_default();
    if let Some(rest) = subject.strip_prefix("chore(release): ") {
        if !release_re().is_match(rest.as_bytes()) {
            return Err(format!(
                "commit-msg: 发布标题描述必须是 SemVer x.y.z，数字不能有前导零：{description}"
            ));
        }
    }
    if description
        .trim_start_matches([' ', '\t', '\n', '\r', '\u{000b}', '\u{000c}'])
        .starts_with(|c: char| c.is_ascii_uppercase())
    {
        return Err(format!(
            "commit-msg: 描述不要用 sentence/start/Pascal/UPPER case：{description}"
        ));
    }
    Ok(())
}

/// 解析 git commit-msg hook 的原始消息：去掉注释行与空行，首行标题、其余正文。
pub fn parse_message_file(content: &str) -> (String, String) {
    let lines: Vec<&str> = content
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .collect();
    let subject = lines.first().copied().unwrap_or("").to_string();
    let body = if lines.len() > 1 {
        lines[1..].join("\n")
    } else {
        String::new()
    };
    (subject, body)
}

/// 只有 feat、fix（可带 scope 与 !）和 chore(release) 类型允许改动 CHANGELOG.md。
pub fn can_edit_changelog(subject: &str) -> bool {
    let prefix = subject.split_once(": ").map(|(p, _)| p).unwrap_or("");
    let (kind, rest) = match prefix.find(['(', '!']) {
        Some(idx) => (&prefix[..idx], &prefix[idx..]),
        None => (prefix, ""),
    };
    if matches!(kind, "feat" | "fix") {
        return true;
    }
    if kind != "chore" {
        return false;
    }
    let Some(after_open) = rest.strip_prefix('(') else {
        return false;
    };
    let Some(close_idx) = after_open.find(')') else {
        return false;
    };
    let scope = &after_open[..close_idx];
    let tail = &after_open[close_idx + 1..];
    scope == "release" && (tail.is_empty() || tail == "!")
}

pub fn check_changelog_permission(subject: &str, touches_changelog: bool) -> Result<(), String> {
    if touches_changelog && !can_edit_changelog(subject) {
        return Err(
            "guardrails: 只有 feat/fix/chore(release) 类型的提交可以写入或修改 CHANGELOG.md\n\
             请从提交中移除 CHANGELOG.md 改动，保持原提交类型，不要通过修改提交类型绕过"
                .to_string(),
        );
    }
    Ok(())
}

pub fn commit_msg_hook(msg_file: &Path) -> i32 {
    let content = match std::fs::read_to_string(msg_file) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("commit-msg: 读取 {} 失败：{err}", msg_file.display());
            return 1;
        }
    };
    let (subject, body) = parse_message_file(&content);
    let mut diagnostics = Vec::new();
    if let Err(err) = check_message(&subject, &body) {
        diagnostics.push(err);
    }

    // 与 pre-commit 一致，清掉 git 注入的环境变量后按当前目录定位真实仓库与 index。
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_COMMON_DIR",
    ] {
        std::env::remove_var(key);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    if let Ok(repo) = git::discover_repo(&cwd) {
        match git::changelog_staged_changed(&repo) {
            Ok(touches) => {
                if let Err(err) = check_changelog_permission(&subject, touches) {
                    diagnostics.push(err);
                }
            }
            Err(err) => diagnostics.push(err),
        }
    }

    if diagnostics.is_empty() {
        0
    } else {
        eprintln!("{}", diagnostics.join("\n"));
        1
    }
}

pub fn check_commits(repo: &gix::Repository) -> (usize, usize) {
    let range = std::env::var("RANGE").unwrap_or_else(|_| "HEAD^!".to_string());
    let mut used_range = range.clone();
    let mut commits = git::commits_in_range(repo, &range);
    if commits.is_err() {
        println!("范围无法解析（{range}），退化为只查 HEAD");
        used_range = "HEAD^!".to_string();
        commits = git::commits_in_range(repo, "HEAD^!");
    }
    let commits = commits.unwrap_or_default();
    let (mut pass, mut fail) = (0, 0);
    for entry in commits {
        let touches = git::commit_touches_changelog(repo, entry.oid).unwrap_or(false);
        let outcome = check_message(&entry.subject, &entry.body)
            .and_then(|_| check_changelog_permission(&entry.subject, touches));
        if let Err(diagnostic) = outcome {
            fail += 1;
            println!("FAIL {} {}\n{diagnostic}", entry.short, entry.subject);
        } else {
            pass += 1;
            println!("ok   {} {}", entry.short, entry.subject);
        }
    }
    println!("范围 {used_range}：{pass} 条合规，{fail} 条不合规");
    (pass, fail)
}
