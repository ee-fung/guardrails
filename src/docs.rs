use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

const CJK_CLASS: &str = r"\u{3000}-\u{303f}\u{4e00}-\u{9fff}\u{ff00}-\u{ffef}";
const PUNCT_END: &str = "。！？：；.?!";

struct Rx {
    list: Regex,
    link_def: Regex,
    html_comment: Regex,
    html_h1: Regex,
    tag: Regex,
    broad_tag: Regex,
    img_inline: Regex,
    img_ref: Regex,
    link_inline: Regex,
    link_ref: Regex,
    code_span: Regex,
    autolink: Regex,
    emphasis: Regex,
    backtick_mask: Regex,
    r4: Regex,
    cjk: Regex,
    han: Regex,
    link_href: Regex,
    bare_url: Regex,
    scheme: Regex,
    repo_file: Regex,
}

fn rx() -> &'static Rx {
    static RX: OnceLock<Rx> = OnceLock::new();
    RX.get_or_init(|| {
        let cjk_class = CJK_CLASS;
        Rx {
            list: Regex::new(r"^\s*(?:[-*+]|\d+[.)])\s+").expect("list regex"),
            link_def: Regex::new(r"^\s*\[[^\]]+\]:\s+\S+").expect("link def regex"),
            html_comment: Regex::new(r"^\s*<!--.*-->\s*$").expect("comment regex"),
            html_h1: Regex::new(r"(?i)^\s*<h1\b[^>]*>(.*?)</h1>\s*$").expect("html h1 regex"),
            tag: Regex::new(r"</?[A-Za-z][^>]*>").expect("tag regex"),
            broad_tag: Regex::new(r"<[^>]*>").expect("broad tag regex"),
            img_inline: Regex::new(r"!\[[^\]]*\]\([^)]*\)").expect("img inline"),
            img_ref: Regex::new(r"!\[[^\]]*\]\[[^\]]*\]").expect("img ref"),
            link_inline: Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("link inline"),
            link_ref: Regex::new(r"\[([^\]]*)\]\[[^\]]*\]").expect("link ref"),
            code_span: Regex::new(r"`([^`]*)`").expect("code span"),
            autolink: Regex::new(r"<([a-zA-Z][a-zA-Z0-9+.-]*:[^>]*)>").expect("autolink"),
            emphasis: Regex::new(r"[*_~]{1,3}").expect("emphasis"),
            backtick_mask: Regex::new(r"`[^`]*`").expect("backtick mask"),
            r4: Regex::new(&format!(
                r"([{cjk_class}])\s+([A-Za-z0-9])|([A-Za-z0-9])\s+([{cjk_class}])"
            ))
            .expect("r4 regex"),
            cjk: Regex::new(&format!(r"[{cjk_class}]")).expect("cjk regex"),
            han: Regex::new(r"[\u{4e00}-\u{9fff}]").expect("han range"),
            link_href: Regex::new(r"\[([^\]]*)\]\(([^)\s]+)\)").expect("link href"),
            bare_url: Regex::new(r"https?://[^\s)\]<>\u{3000}-\u{303f}]+").expect("bare url"),
            scheme: Regex::new(r"^[a-zA-Z][a-zA-Z0-9+.-]*:").expect("scheme regex"),
            repo_file: Regex::new(r"`([\w./-]+\.(?:md|sh|py|txt|java|xml))`").expect("repo file"),
        }
    })
}

fn h1_text(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix("# ") {
        return Some(rest.to_string());
    }
    rx().html_h1
        .captures(line)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

fn rendered(line: &str) -> String {
    let r = rx();
    let s = r.img_inline.replace_all(line, "◎");
    let s = r.img_ref.replace_all(&s, "◎");
    let s = r.link_inline.replace_all(&s, "$1");
    let s = r.link_ref.replace_all(&s, "$1");
    let s = r.code_span.replace_all(&s, "$1");
    let s = r.autolink.replace_all(&s, "$1");
    let s = r.tag.replace_all(&s, "◎");
    r.emphasis.replace_all(&s, "").into_owned()
}

fn take_chars(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

fn last_char(text: &str) -> Option<char> {
    text.trim_end().chars().next_back()
}

fn lint_text(text: &str, path_label: &str, repo_dir: &Path, readme: bool) -> Vec<String> {
    let r = rx();
    let mut problems = Vec::new();

    let mut prose: Vec<(usize, &str)> = Vec::new();
    let mut in_fence = false;
    for (idx, line) in text.lines().enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            prose.push((idx + 1, line));
        }
    }

    let h1s: Vec<(usize, String)> = prose
        .iter()
        .filter_map(|(i, l)| h1_text(l).map(|t| (*i, t)))
        .collect();
    if readme {
        if h1s.is_empty() {
            problems.push(format!("{path_label}: 缺少一级标题"));
        } else if r.broad_tag.replace_all(&h1s[0].1, "").trim().is_empty() {
            problems.push(format!("{path_label}:{}: R1 一级标题为空", h1s[0].0));
        }
        if !repo_dir.join("LICENSE").exists() {
            problems.push(format!("{path_label}: LICENSE 文件不存在"));
        }
    }

    for (i, line) in prose {
        let stripped = line.trim();
        if stripped.is_empty() || r.link_def.is_match(line) || r.html_comment.is_match(line) {
            continue;
        }
        let code = r.backtick_mask.replace_all(line, "◎");
        let short = take_chars(stripped, 60);

        let rend = rendered(line);
        for _ in r.r4.find_iter(&rend) {
            problems.push(format!(
                "{path_label}:{i}: R4 中文与英文、数字之间不应有空格：`{short}`"
            ));
        }
        if stripped.starts_with('#') {
            if let Some(last) = stripped.chars().next_back() {
                if "。，、；：！？,.;:!?".contains(last) {
                    problems.push(format!(
                        "{path_label}:{i}: R5 标题不应以标点结尾：`{stripped}`"
                    ));
                }
            }
        }
        if r.list.is_match(line) {
            if let Some(last) = last_char(&code) {
                if "。，；：,;:".contains(last) {
                    problems.push(format!(
                        "{path_label}:{i}: R6 列表项不应以标点结尾：`{short}`"
                    ));
                }
            }
        }

        if !stripped.starts_with(['#', '-', '*', '+', '>', '|', '!', '<'])
            && !r.list.is_match(line)
            && code.trim().chars().count() >= 20
        {
            if let Some(last) = last_char(&code) {
                if !(PUNCT_END.contains(last) || ")）」".contains(last)) {
                    problems.push(format!("{path_label}:{i}: R7 段落应以标点结尾：`{short}`"));
                }
            }
        }

        let linked = r
            .broad_tag
            .replace_all(&r.link_inline.replace_all(&code, "◎"), "◎")
            .into_owned();
        for m in r.bare_url.find_iter(&linked) {
            problems.push(format!(
                "{path_label}:{i}: R9 网址要包成 [文字]({}…)：`{short}`",
                take_chars(m.as_str(), 24)
            ));
        }

        let html_free = r.broad_tag.replace_all(&code, "◎");
        if (html_free.contains('"') || html_free.contains('\'')) && r.cjk.is_match(&rend) {
            problems.push(format!(
                "{path_label}:{i}: R11 引号用中文弯引号，不用英文直引号：`{short}`"
            ));
        }

        for cap in r.code_span.captures_iter(line) {
            let inner = &cap[1];
            if r.han.is_match(inner) {
                problems.push(format!(
                    "{path_label}:{i}: R10 行内代码里有中文，改用引号：`{}`",
                    take_chars(inner, 30)
                ));
            }
        }

        for cap in r.link_inline.captures_iter(line) {
            let label = &cap[1];
            if label.contains('`') {
                problems.push(format!(
                    "{path_label}:{i}: R12 链接文字不要用行内代码：[{}](…)",
                    take_chars(label, 30)
                ));
            }
        }

        for cap in r.link_href.captures_iter(&code) {
            let target = cap[2]
                .split('#')
                .next()
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("");
            if target.is_empty() || r.scheme.is_match(target) || target.starts_with('/') {
                continue;
            }
            if !repo_dir.join(target).exists() {
                problems.push(format!(
                    "{path_label}:{i}: R13 链接指向不存在的文件：[{target}]({target})"
                ));
            }
        }

        if !stripped.starts_with('|') && !stripped.starts_with('#') {
            for cap in r.repo_file.captures_iter(&code) {
                let target = &cap[1];
                if !repo_dir.join(target).exists() {
                    continue;
                }
                if !line.contains(&format!("[`{target}`]"))
                    && !line.contains(&format!("[{target}]"))
                {
                    problems.push(format!(
                        "{path_label}:{i}: R8 仓库内文件应写成链接：[{target}]({target})"
                    ));
                }
            }
        }
    }
    problems
}

pub fn lint_file(path: &Path, readme: bool) -> Result<Vec<String>, String> {
    let abs: PathBuf = std::path::absolute(path)
        .map_err(|err| format!("解析路径 {} 失败：{err}", path.display()))?;
    let text = std::fs::read_to_string(&abs).map_err(|err| format!("{}: {err}", abs.display()))?;
    let repo_dir = abs.parent().unwrap_or(Path::new(".")).to_path_buf();
    let label = path.to_string_lossy().into_owned();
    Ok(lint_text(&text, &label, &repo_dir, readme))
}

/// 对应原 `checks/docs/run.sh`：先跑外部 markdownlint-cli2，再跑 R1–R13 规则。
pub fn run_docs_check(repo_root: &Path, md_files: &[String]) -> (usize, usize) {
    let mut pass = 0;
    let mut fail = 0;

    if find_in_path("markdownlint-cli2").is_some() {
        if md_files.is_empty() {
            pass += 1;
            println!("ok: 没有 markdown 文件");
        } else {
            let result = std::process::Command::new("markdownlint-cli2")
                .args(md_files)
                .current_dir(repo_root)
                .output();
            match result {
                Ok(out) if out.status.success() => {
                    pass += 1;
                    println!("ok: {} 份文档通过 markdownlint", md_files.len());
                }
                Ok(out) => {
                    fail += 1;
                    let text = format!(
                        "{}{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    println!("FAIL: markdownlint");
                    for line in text
                        .lines()
                        .rev()
                        .take(30)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                    {
                        println!("{line}");
                    }
                }
                Err(err) => {
                    fail += 1;
                    println!("FAIL: 运行 markdownlint-cli2 失败：{err}");
                }
            }
        }
    } else {
        fail += 1;
        println!("FAIL: 没有 markdownlint-cli2，请全局安装：npm install -g markdownlint-cli2");
    }

    if !md_files.is_empty() {
        let root_readme = std::path::absolute(repo_root.join("README.md")).ok();
        let mut problems = Vec::new();
        for rel in md_files {
            let full = repo_root.join(rel);
            if !full.exists() {
                problems.push(format!("{rel}: 文件不存在"));
                continue;
            }
            let is_readme = root_readme
                .as_ref()
                .map(|r| std::path::absolute(&full).ok().as_ref() == Some(r))
                .unwrap_or(false);
            match lint_file(&full, is_readme) {
                Ok(mut list) => problems.append(&mut list),
                Err(err) => problems.push(err),
            }
        }
        if problems.is_empty() {
            pass += 1;
            println!("ok: README 与 {} 份文档符合排版规则", md_files.len());
        } else {
            fail += 1;
            for p in problems.iter().take(20) {
                println!("{p}");
            }
        }
    }
    (pass, fail)
}

pub fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if candidate
                    .metadata()
                    .map(|m| m.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
                {
                    return Some(candidate);
                }
            }
            #[cfg(not(unix))]
            {
                return Some(candidate);
            }
        }
    }
    None
}
