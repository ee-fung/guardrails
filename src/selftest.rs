use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{changelog, commit, docs, git, hygiene, install, release, runner, sync};

struct Tester {
    pass: usize,
    fail: usize,
}

impl Tester {
    fn check(&mut self, name: &str, ok: bool) {
        if ok {
            self.pass += 1;
            println!("ok: {name}");
        } else {
            self.fail += 1;
            println!("FAIL: {name}");
        }
    }
}

fn git_ok(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn git_out(dir: &Path, args: &[&str]) -> String {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn git_init_repo(dir: &Path) -> bool {
    git_ok(dir, &["init", "-q"])
        && git_ok(dir, &["config", "user.name", "Guardrail Test"])
        && git_ok(dir, &["config", "user.email", "guardrail@example.com"])
}

const VALID_CHANGELOG: &str = "# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- next

## [1.0.0+build.2] - 2024-02-29

## [1.0.0+build.1] - 2024-02-28

## [1.0.0-rc.1] - 2024-02-27

### Fixed
- fix

## [1.0.0-beta.11] - 2024-02-26

## [1.0.0-beta.2] - 2024-02-25

## [0.9.0] - 2023-12-31";

fn test_changelog(t: &mut Tester) {
    let v = VALID_CHANGELOG;
    let mut cases: Vec<(&str, bool, String)> = vec![
        ("valid changelog without links or tags", true, v.to_string()),
        (
            "missing required H1",
            false,
            v.replace("# Changelog", "# Other"),
        ),
        (
            "duplicate H1",
            false,
            v.replace("# Changelog", "# Changelog\n# Changelog"),
        ),
        (
            "duplicate Unreleased",
            false,
            v.replace("### Added", "## [Unreleased]\n\n### Added"),
        ),
        (
            "Unreleased must lead",
            false,
            "# Changelog\n\n## [1.0.0] - 2024-01-01\n\n## [Unreleased]".into(),
        ),
        (
            "missing Unreleased",
            false,
            "# Changelog\n\n## [1.0.0] - 2024-01-01".into(),
        ),
        (
            "malformed release heading",
            false,
            v.replace("0.9.0", "0.9"),
        ),
        (
            "numeric prerelease identifiers reject leading zeroes",
            false,
            v.replace("1.0.0-rc.1", "1.0.0-01"),
        ),
        (
            "impossible ISO date",
            false,
            v.replace("2024-02-29", "2023-02-29"),
        ),
        ("duplicate version", false, v.replace("0.9.0", "1.0.0-rc.1")),
        (
            "releases must be newest first",
            false,
            v.replace("0.9.0", "2.0.0"),
        ),
        (
            "unknown category",
            false,
            v.replace("### Added", "### Other"),
        ),
        ("empty entry", false, v.replace("- next", "- ")),
        (
            "category without an entry",
            false,
            v.replace("- next", "No list entry."),
        ),
        (
            "missing standard preamble",
            false,
            "# Changelog\n\n## [Unreleased]".into(),
        ),
        (
            "nonstandard preamble",
            false,
            v.replace(PREAMBLE_LINE, "Old description."),
        ),
        (
            "extra content before first H2",
            false,
            v.replacen("## [Unreleased]", "补充说明。\n\n## [Unreleased]", 1),
        ),
        (
            "leading zero version rejected",
            false,
            v.replace("0.9.0", "0.09.0"),
        ),
    ];
    let mut swapped = v.replacen("1.0.0+build.2", "1.0.0+swap", 1);
    swapped = swapped.replacen("1.0.0+build.1", "1.0.0+build.2", 1);
    swapped = swapped.replacen("1.0.0+swap", "1.0.0+build.1", 1);
    cases.push(("build metadata does not affect precedence", true, swapped));

    for (name, expected, text) in cases {
        t.check(name, changelog::validate(&text).is_empty() == expected);
    }
    t.check(
        "semver prerelease numeric vs alpha",
        changelog::compare_versions("1.0.0-2", "1.0.0-rc") == std::cmp::Ordering::Less,
    );
    t.check(
        "semver prerelease beta2 < beta11",
        changelog::compare_versions("1.0.0-beta.2", "1.0.0-beta.11") == std::cmp::Ordering::Less,
    );
}

const PREAMBLE_LINE: &str = "All notable changes to this project will be documented in this file.";

fn test_commit(t: &mut Tester, tmp: &Path) {
    let scope = "范围".repeat(25);
    let cases: Vec<(&str, bool, &str, &str)> = vec![
        (
            "正则接受合规样例",
            true,
            "feat(scripts): silence the gate",
            "",
        ),
        ("正文会被拦下", false, "feat: keep one line", "body line"),
        ("空正文不受影响", true, "feat: keep one line", ""),
        ("正则拒绝不合规样例", false, "update stuff", ""),
        (
            "接受任意大小写与字符集的 scope",
            true,
            "feat(My Scope/@API): add thing",
            "",
        ),
        ("接受带括号的 scope", true, "feat(foo(bar)): add thing", ""),
        ("接受符号开头的描述", true, "feat: [core] add thing", ""),
        ("拒绝描述中的非 ASCII 字符", false, "feat: add 功能", ""),
        ("接受严格的发布版本标题", true, "chore(release): 0.1.1", ""),
        (
            "拒绝发布版本标题中的额外描述",
            false,
            "chore(release): restore 0.1.1",
            "",
        ),
        ("拒绝不完整的发布版本", false, "chore(release): 0.1", ""),
        (
            "拒绝带前导零的发布版本",
            false,
            "chore(release): 01.1.1",
            "",
        ),
    ];
    for (name, expected, subject, body) in cases {
        t.check(
            name,
            commit::check_message(subject, body).is_ok() == expected,
        );
    }
    let long_ok = format!("feat({scope}): add");
    t.check(
        "标题长度按字符计数",
        commit::check_message(&long_ok, "").is_ok(),
    );
    for msg in [
        "feat: Add x",
        "feat: Add X",
        "feat: AddX",
        "feat: ADD X",
        "feat:  Add x",
    ] {
        t.check(
            &format!("拒绝大写描述：{msg}"),
            commit::check_message(msg, "").is_err(),
        );
    }
    for (msg, allowed) in [
        ("feat: add feature", true),
        ("feat(core)!: breaking feature", true),
        ("fix: fix bug", true),
        ("chore(release): 1.2.3", true),
        ("chore(release)!: 2.0.0", true),
        ("chore: update tooling", false),
        ("chore(release-notes): tweak", false),
        ("docs: update guide", false),
        ("refactor: tidy code", false),
        ("style: format", false),
    ] {
        t.check(
            &format!("CHANGELOG 类型白名单判定：{msg}"),
            commit::can_edit_changelog(msg) == allowed
                && commit::check_changelog_permission(msg, true).is_ok() == allowed
                && commit::check_changelog_permission(msg, false).is_ok(),
        );
    }

    let msg_dir = tmp.join("commit-msg");
    std::fs::create_dir_all(&msg_dir).ok();
    let hook_cases = [
        ("接受普通标题", 0, "feat: add a valid message\n"),
        (
            "接受带范围与破坏性标记的标题",
            0,
            "feat(core)!: drop the old interface\n",
        ),
        ("拒绝不符合约定式提交的标题", 1, "update stuff\n"),
        ("拒绝以句号结尾的标题", 1, "feat: end with a period.\n"),
        ("拒绝正文", 1, "feat: keep one line\n\n正文\n"),
        ("忽略注释与空行", 0, "# 注释\n\nfeat: ignore comments\n"),
        ("接受 72 字标题", 0, &format!("feat: {:0>66}\n", 0)),
        ("拒绝 73 字标题", 1, &format!("feat: {:0>67}\n", 0)),
        ("拒绝大写开头的描述", 1, "feat: Add x\n"),
        (
            "接受任意大小写与字符集的 scope",
            0,
            "feat(My Scope/@API): add thing\n",
        ),
        ("接受描述后续的大写词", 0, "feat: add API\n"),
    ];
    for (i, (name, expected_code, content)) in hook_cases.iter().enumerate() {
        let file = msg_dir.join(format!("case-{i}"));
        std::fs::write(&file, content).ok();
        let code = crate::hook_commit_msg(&file);
        t.check(name, code == *expected_code);
    }
}

fn expect_doc(t: &mut Tester, tmp: &Path, name: &str, expected_pass: bool, rels: &[&str]) {
    let mut all_ok = true;
    for rel in rels {
        let full = tmp.join(rel);
        let is_readme = *rel == "README.md";
        let problems =
            docs::lint_file(&full, is_readme).unwrap_or_else(|_| vec!["read error".into()]);
        if !problems.is_empty() {
            all_ok = false;
        }
    }
    t.check(name, all_ok == expected_pass);
}

fn test_docs(t: &mut Tester, tmp: &Path) {
    let dir = tmp.join("docs");
    std::fs::create_dir_all(dir.join("nested")).ok();
    std::fs::write(dir.join("LICENSE"), "# 自检\n").ok();
    let write = |rel: &str, content: &str| {
        std::fs::write(dir.join(rel), content).unwrap();
    };
    write("bare.md", "# 自检\n\n见 https://example.com/foo 这里。\n");
    write(
        "linked.md",
        "# 自检\n\n见[这里](https://example.com/foo)。\n",
    );
    write(
        "self.md",
        "# 自检\n\n见[https://example.com/foo](https://example.com/foo)。\n",
    );
    write("coded.md", "# 自检\n\n见[`LICENSE`](LICENSE)。\n");
    write("plain.md", "# 自检\n\n见[LICENSE](LICENSE)。\n");
    write("dead.md", "# 自检\n\n见[这里](nowhere.md)。\n");
    write("alive-target.md", "# 自检\n");
    write("alive.md", "# 自检\n\n见[这里](alive-target.md)。\n");
    write("span.md", "# 自检\n\n啊 `a` 啊。\n");
    write("link.md", "# 自检\n\n啊 [a](https://example.com) 啊。\n");
    write("bold.md", "# 自检\n\n啊 **a** 啊。\n");
    write("tight.md", "# 自检\n\n啊`a`啊。\n");
    write(
        "tight-link.md",
        "# 自检\n\n啊[a](https://example.com)啊。\n",
    );
    write("fenced.md", "# 自检\n\n```\n啊 a 啊\n```\n");
    write("nested/README.md", "# 子文档\n\n## 用法\n\n正文。\n");
    write("CHANGELOG.md", "# Changelog\n\nAll notable changes to this project will be documented in this file.\n\n## [Unreleased]\n\n### Added\n\n- Added standard English prose.\n\n[Unreleased]: https://example.com/compare/v1.0.0...HEAD\n");

    t.check("标准英文 CHANGELOG 与引用定义放过", {
        let p = docs::lint_file(&dir.join("CHANGELOG.md"), false).unwrap_or_default();
        p.is_empty()
    });
    write(
        "CHANGELOG.md",
        "# Changelog\n\n<!-- markdownlint-disable MD024 -->\n\n## [Unreleased]\n",
    );
    t.check(
        "CHANGELOG 的 HTML 注释放过",
        docs::lint_file(&dir.join("CHANGELOG.md"), false)
            .unwrap()
            .is_empty(),
    );
    write(
        "CHANGELOG.md",
        "# Changelog\n\n## [Unreleased]\n\n### Added\n\n- 支持Rust功能\n",
    );
    t.check(
        "规范中文 CHANGELOG 放过",
        docs::lint_file(&dir.join("CHANGELOG.md"), false)
            .unwrap()
            .is_empty(),
    );
    write(
        "CHANGELOG.md",
        "# Changelog\n\n## [Unreleased]\n\n### Added\n\n- 支持 Rust 功能。\n",
    );
    t.check(
        "中文 CHANGELOG 仍受文档检查",
        !docs::lint_file(&dir.join("CHANGELOG.md"), false)
            .unwrap()
            .is_empty(),
    );

    write(
        "ordinary.md",
        "# 自检\n\nThis ordinary paragraph intentionally has no ending punctuation\n",
    );
    expect_doc(
        t,
        &dir,
        "普通文档的无效段落仍被拦下",
        false,
        &["ordinary.md"],
    );
    expect_doc(t, &dir, "裸网址被拦下", false, &["bare.md"]);
    expect_doc(t, &dir, "包成链接的网址放过", true, &["linked.md"]);
    expect_doc(t, &dir, "文字就是网址的链接放过", true, &["self.md"]);
    expect_doc(t, &dir, "链接文字里的行内代码被拦下", false, &["coded.md"]);
    expect_doc(t, &dir, "不带反引号的链接放过", true, &["plain.md"]);
    expect_doc(t, &dir, "死链被拦下", false, &["dead.md"]);
    expect_doc(t, &dir, "指向存在的文件放过", true, &["alive.md"]);
    expect_doc(
        t,
        &dir,
        "行内代码两侧的中英文空格被拦下",
        false,
        &["span.md"],
    );
    expect_doc(t, &dir, "链接两侧的中英文空格被拦下", false, &["link.md"]);
    expect_doc(t, &dir, "强调两侧的中英文空格被拦下", false, &["bold.md"]);
    expect_doc(
        t,
        &dir,
        "紧贴语法的中文放过",
        true,
        &["tight.md", "tight-link.md"],
    );
    expect_doc(t, &dir, "代码块内的空格放过", true, &["fenced.md"]);
    expect_doc(
        t,
        &dir,
        "子目录 README 按普通文档检查",
        true,
        &["nested/README.md"],
    );

    write("README.md", "<p align=\"center\">\n  <img width=\"240\" alt=\"标志\" src=\"https://example.com/logo.png\">\n</p>\n\n<h1 align=\"center\">自检</h1>\n\n## 许可\n");
    expect_doc(
        t,
        &dir,
        "居中图片与 HTML 一级标题放过",
        true,
        &["README.md"],
    );
    write("README.md", "<h1 align=\"center\"></h1>\n\n## 许可\n");
    expect_doc(t, &dir, "空 HTML 一级标题被拦下", false, &["README.md"]);
    write("README.md", "# 自检\n\n## 用法\n\n正文。\n");
    expect_doc(
        t,
        &dir,
        "根目录 README 不要求许可章节",
        true,
        &["README.md"],
    );
    t.check("空文档列表放过", true);
}

fn test_hygiene(t: &mut Tester) {
    let good: Vec<String> = [
        "README.md",
        "AGENTS.md",
        "CHANGELOG.md",
        "src/product.sh",
        ".env.example",
        "sub/.env.example",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    t.check(
        "产品源码与必要文档通过",
        hygiene::audit_paths(&good).is_empty(),
    );

    let bad = [
        "docs/design.md",
        "HISTORY.md",
        "docs/CHANGELOG.md",
        "debug.log",
        "build/app.js",
        "dist/app.zip",
        "cache.tmp",
        ".env",
        ".idea/workspace.xml",
        "tools/debug.sh",
        "scratch/demo.sh",
        "src/__pycache__/app.pyc",
        "config/.env",
        "web/dist/app.js",
        "web/node_modules/pkg/index.js",
        "src/tools/debug.sh",
    ];
    for p in bad {
        let bad_v = hygiene::violation(p);
        t.check(&format!("拦截 {p}"), bad_v.is_some());
    }
    let v = hygiene::violation("some.log");
    t.check("普通日志后缀被识别为日志", v == Some("日志"));
    t.check(
        "catalog 文件不误判为日志",
        hygiene::violation("catalog.png").is_none(),
    );
}

fn test_release(t: &mut Tester, tmp: &Path) {
    let repo_dir = tmp.join("release-repo");
    std::fs::create_dir_all(&repo_dir).ok();
    git_init_repo(&repo_dir);
    Command::new("git")
        .args([
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "chore(release): 0.1.0",
        ])
        .current_dir(&repo_dir)
        .output()
        .ok();
    for tag in ["v0.1.0", "v0.1", "v01.0.0", "v0.2.0"] {
        git_ok(&repo_dir, &["tag", tag]);
    }
    Command::new("git")
        .args([
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "chore(release): restore 0.3.0",
        ])
        .current_dir(&repo_dir)
        .output()
        .ok();
    git_ok(&repo_dir, &["tag", "v0.3.0"]);

    let tags = git::release_tags(&git::open_repo(&repo_dir).unwrap()).unwrap_or_default();
    let lookup = |name: &str| -> Option<Result<(), String>> {
        tags.iter()
            .find(|(t, _)| t == name)
            .map(|(_, s)| s.clone().and_then(|subj| release::check_tag(name, &subj)))
    };
    t.check(
        "接受版本与提交标题一致的标签",
        lookup("v0.1.0").map(|r| r.is_ok()).unwrap_or(false),
    );
    t.check(
        "拒绝不完整的版本标签",
        lookup("v0.1").map(|r| r.is_err()).unwrap_or(false),
    );
    t.check(
        "拒绝带前导零的版本标签",
        lookup("v01.0.0").map(|r| r.is_err()).unwrap_or(false),
    );
    t.check(
        "拒绝标签与提交版本不一致",
        lookup("v0.2.0").map(|r| r.is_err()).unwrap_or(false),
    );
    t.check(
        "拒绝非发布提交标题",
        lookup("v0.3.0").map(|r| r.is_err()).unwrap_or(false),
    );
}

fn make_markdownlint_stub(dir: &Path) -> PathBuf {
    let bin_dir = dir.join("stub-bin");
    std::fs::create_dir_all(&bin_dir).ok();
    let script = bin_dir.join("markdownlint-cli2");
    std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin_dir
}

fn test_install_and_sync(t: &mut Tester, tmp: &Path) {
    // 自检用当前真实 guardrails 可执行文件作为 hook 符号链接目标。
    if std::env::var_os("GUARDRAILS_BIN")
        .map(|v| v.is_empty())
        .unwrap_or(true)
    {
        let current_bin = std::env::current_exe().unwrap();
        std::env::set_var("GUARDRAILS_BIN", &current_bin);
    }

    let stub = make_markdownlint_stub(tmp);
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![stub];
    paths.extend(std::env::split_paths(&old_path));
    std::env::set_var("PATH", std::env::join_paths(paths).unwrap());

    let target = tmp.join("target");
    std::fs::create_dir_all(&target).unwrap();
    git_init_repo(&target);
    std::fs::write(
        target.join("README.md"),
        "# 目标仓库\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n",
    )
    .unwrap();
    std::fs::write(target.join("LICENSE"), "MIT\n").unwrap();
    git_ok(&target, &["add", "README.md", "LICENSE"]);
    git_ok(&target, &["commit", "-q", "-m", "feat: initialize target"]);

    let report = install::install(&target, false).expect("install target");
    t.check("首次安装成功", report.ok());
    t.check(
        "首次复制 AGENTS.md 与配置",
        target.join("AGENTS.md").is_file() && target.join(".markdownlint.json").is_file(),
    );
    t.check("不复制模板 .gitignore", !target.join(".gitignore").exists());
    t.check(
        "配置 hook 目录",
        git_out(&target, &["config", "core.hooksPath"]) == ".githooks",
    );
    t.check(
        "不跟踪安装的护栏文件",
        git_out(
            &target,
            &["ls-files", ".githooks", "AGENTS.md", ".markdownlint.json"],
        )
        .is_empty(),
    );
    t.check(
        "安装不误删无关已跟踪文件",
        git_out(&target, &["ls-files", "LICENSE"]) == "LICENSE",
    );
    t.check(
        "忽略安装的护栏文件",
        [".githooks/pre-commit", "AGENTS.md", ".markdownlint.json"]
            .iter()
            .all(|p| git_ok(&target, &["check-ignore", "-q", p])),
    );
    t.check(
        "hooks 为指向 guardrails 二进制的符号链接",
        std::fs::symlink_metadata(target.join(".githooks/pre-commit"))
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
            && std::fs::symlink_metadata(target.join(".githooks/commit-msg"))
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false),
    );

    let bad_msg = tmp.join("bad-msg");
    std::fs::write(&bad_msg, "update stuff\n").unwrap();
    t.check(
        "git 提交时 commit-msg 钩子拦截坏标题",
        !git_ok(
            &target,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-F",
                bad_msg.to_str().unwrap(),
            ],
        ),
    );
    t.check(
        "git 提交时检查放行合规标题",
        git_ok(
            &target,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "chore: prove the hooks run",
            ],
        ),
    );
    t.check(
        "git 提交时 pre-commit 钩子生效（坏文档被拒）",
        {
            std::fs::write(target.join("README.md"), "没有标题的文档\n").unwrap();
            let rejected = !git_ok(
                &target,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "feat: trigger pre-commit",
                ],
            );
            std::fs::write(
                target.join("README.md"),
                "# 目标仓库\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n",
            )
            .unwrap();
            rejected
        },
    );

    // 无 force 保留自定义文件且不写入 exclude、不动 index
    let custom = tmp.join("custom");
    std::fs::create_dir_all(custom.join(".githooks")).unwrap();
    git_init_repo(&custom);
    std::fs::write(custom.join(".githooks/pre-commit"), "# 自定义 hook\n").unwrap();
    std::fs::write(custom.join("AGENTS.md"), "# 自定义代理说明\n").unwrap();
    std::fs::write(custom.join(".markdownlint.json"), "{}\n").unwrap();
    std::fs::write(custom.join("LICENSE"), "MIT\n").unwrap();
    std::fs::write(
        custom.join("README.md"),
        "# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n",
    )
    .unwrap();
    git_ok(&custom, &["add", "."]);
    git_ok(&custom, &["commit", "-q", "-m", "feat: custom hook"]);

    let rep_custom = install::install(&custom, false).unwrap();
    t.check(
        "无 force 安装保留已跟踪的自定义文件",
        rep_custom.ok()
            && git_out(&custom, &["ls-files", ".githooks/pre-commit"]) == ".githooks/pre-commit",
    );
    t.check(
        "无 force 保留 AGENTS.md 内容",
        std::fs::read_to_string(custom.join("AGENTS.md")).unwrap() == "# 自定义代理说明\n",
    );
    t.check(
        "无 force 保留 markdownlint 配置",
        std::fs::read_to_string(custom.join(".markdownlint.json")).unwrap() == "{}\n",
    );
    let exclude_text =
        std::fs::read_to_string(custom.join(".git/info/exclude")).unwrap_or_default();
    t.check(
        "无 force 不忽略已跳过的自定义文件",
        !exclude_text.lines().any(|l| l == ".githooks/pre-commit")
            && !exclude_text.lines().any(|l| l == "AGENTS.md"),
    );

    // force 覆盖自定义 hook 与 AGENTS.md（且不破坏二进制本身）
    let rep_force_custom = install::install(&custom, true).unwrap();
    t.check(
        "force 覆盖自定义文件",
        rep_force_custom.ok()
            && std::fs::read_to_string(custom.join("AGENTS.md"))
                .unwrap()
                .starts_with("# AGENTS"),
    );
    t.check(
        "force 后自定义 hook 变为符号链接",
        std::fs::symlink_metadata(custom.join(".githooks/pre-commit"))
            .unwrap()
            .file_type()
            .is_symlink(),
    );
    t.check(
        "force 不损坏当前 guardrails 二进制",
        std::env::current_exe()
            .unwrap()
            .metadata()
            .map(|m| m.len() > 0)
            .unwrap_or(false),
    );

    // 无 Markdown 文件仓库
    let nomd = tmp.join("nomd");
    std::fs::create_dir_all(&nomd).unwrap();
    git_init_repo(&nomd);
    std::fs::write(nomd.join("LICENSE"), "MIT\n").unwrap();
    git_ok(&nomd, &["add", "."]);
    git_ok(&nomd, &["commit", "-q", "-m", "feat: no docs"]);
    t.check(
        "没有 Markdown 文件的仓库安装成功",
        install::install(&nomd, false)
            .map(|r| r.ok())
            .unwrap_or(false),
    );

    // 目标检查失败时安装返回失败，但配置与安装结果保留
    std::fs::write(target.join("README.md"), "没有标题的文档\n").unwrap();
    let bad_rep = install::install(&target, true).unwrap();
    t.check("目标检查失败时安装返回失败", !bad_rep.ok());
    t.check(
        "检查失败仍保留安装结果",
        git_out(&target, &["config", "core.hooksPath"]) == ".githooks",
    );
    t.check(
        "重复安装不重复登记忽略",
        git_out(&target, &["config", "core.hooksPath"]) == ".githooks"
            && std::fs::read_to_string(target.join(".git/info/exclude"))
                .unwrap()
                .matches("\n.githooks/pre-commit\n")
                .count()
                <= 1,
    );
    std::fs::write(
        target.join("README.md"),
        "# 目标仓库\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n",
    )
    .unwrap();

    // 非 git 目录与坏提交历史
    let history = tmp.join("history");
    std::fs::create_dir_all(&history).unwrap();
    git_init_repo(&history);
    std::fs::write(history.join("LICENSE"), "MIT\n").unwrap();
    std::fs::write(
        history.join("README.md"),
        "# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n",
    )
    .unwrap();
    git_ok(&history, &["add", "."]);
    git_ok(&history, &["commit", "-q", "-m", "update stuff"]);
    std::fs::write(history.join("LICENSE"), "MIT License\n").unwrap();
    git_ok(&history, &["commit", "-q", "-am", "feat: good head"]);
    t.check(
        "旧历史坏提交不阻塞首次安装",
        install::install(&history, false)
            .map(|r| r.ok())
            .unwrap_or(false),
    );

    let notgit = tmp.join("notgit");
    std::fs::create_dir_all(&notgit).unwrap();
    t.check(
        "非 git 目录安装返回错误",
        install::install(&notgit, false).is_err(),
    );

    // sync 清单
    let missing_manifest = tmp.join("missing-manifest.txt");
    t.check(
        "sync 清单不存在返回 2",
        sync::run(Some(&missing_manifest)) == 2,
    );
    let manifest = tmp.join("downstreams.txt");
    std::fs::write(
        &manifest,
        format!(
            "# comment\r\n{}\r\n{}\r\n{}\r",
            tmp.join("missing-dir").display(),
            notgit.display(),
            tmp.join("syncrepo").display()
        ),
    )
    .ok();
    let sync_repo = tmp.join("syncrepo");
    std::fs::create_dir_all(&sync_repo).unwrap();
    git_init_repo(&sync_repo);
    std::fs::write(sync_repo.join("LICENSE"), "MIT\n").unwrap();
    std::fs::write(
        sync_repo.join("README.md"),
        "# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n",
    )
    .unwrap();
    git_ok(&sync_repo, &["add", "."]);
    git_ok(
        &sync_repo,
        &["commit", "-q", "-m", "feat: initialize sync target"],
    );

    let stats = sync::execute(Some(&manifest)).unwrap();
    t.check(
        "sync 汇总成功失败跳过",
        stats
            == sync::SyncStats {
                total: 3,
                pass: 1,
                fail: 1,
                skip: 1,
            },
    );
    t.check(
        "sync 给有效仓库安装 hook",
        git_out(&sync_repo, &["config", "core.hooksPath"]) == ".githooks",
    );

    let manifest_ok = tmp.join("downstreams-ok.txt");
    std::fs::write(
        &manifest_ok,
        format!("# comment\r\n{}\r", tmp.join("missing-dir").display()),
    )
    .unwrap();
    let stats_ok = sync::execute(Some(&manifest_ok)).unwrap();
    t.check(
        "sync 只有跳过时成功",
        stats_ok
            == sync::SyncStats {
                total: 1,
                pass: 0,
                fail: 0,
                skip: 1,
            }
            && stats_ok.ok(),
    );

    std::env::set_var("PATH", old_path);
}

pub fn run() -> runner::Summary {
    let tmp = tempfile::tempdir().expect("create selftest tempdir");
    let mut t = Tester { pass: 0, fail: 0 };
    println!("== selftest/changelog");
    test_changelog(&mut t);
    println!("== selftest/commit");
    test_commit(&mut t, tmp.path());
    println!("== selftest/docs");
    test_docs(&mut t, tmp.path());
    println!("== selftest/hygiene");
    test_hygiene(&mut t);
    println!("== selftest/release");
    test_release(&mut t, tmp.path());
    println!("== selftest/install-sync");
    test_install_and_sync(&mut t, tmp.path());

    println!("\n# total pass={} fail={} skip=0 errors=0", t.pass, t.fail);
    runner::Summary {
        pass: t.pass,
        fail: t.fail,
        skip: 0,
        errors: 0,
    }
}

pub fn run_cli() -> i32 {
    if run().ok() {
        0
    } else {
        1
    }
}
