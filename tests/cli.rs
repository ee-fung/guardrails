use std::process::Command;

#[test]
fn selftest_suite_passes() {
    // 集成测试环境把 hook 符号链接指向真实的 guardrails 二进制，而非测试 harness。
    std::env::set_var("GUARDRAILS_BIN", env!("CARGO_BIN_EXE_guardrails"));
    let summary = guardrails::selftest::run();
    assert_eq!(summary.fail, 0, "selftest failures: {summary:?}");
    assert!(summary.pass >= 120);
}

#[test]
fn cli_help_and_check_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_guardrails");
    let help = Command::new(bin).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("check"));

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .unwrap()
        .success());
    Command::new("git")
        .args(["config", "user.name", "T"])
        .current_dir(root)
        .status()
        .unwrap();
    Command::new("git")
        .args(["config", "user.email", "t@example.com"])
        .current_dir(root)
        .status()
        .unwrap();
    std::fs::write(root.join("LICENSE"), "MIT\n").unwrap();
    std::fs::write(root.join("README.md"), "# 示例\n\n## 用法\n\n正文。\n").unwrap();
    Command::new("git")
        .args(["add", "."])
        .current_dir(root)
        .status()
        .unwrap();
    Command::new("git")
        .args(["commit", "-q", "-m", "feat: init"])
        .current_dir(root)
        .status()
        .unwrap();

    let good = Command::new(bin).arg("check").arg(root).output().unwrap();
    assert!(
        good.status.success(),
        "stdout: {}",
        String::from_utf8_lossy(&good.stdout)
    );
    let good_out = String::from_utf8_lossy(&good.stdout);
    assert!(good_out
        .lines()
        .last()
        .unwrap()
        .starts_with("# total pass="));

    std::fs::write(root.join("README.md"), "没有一级标题\n").unwrap();
    let bad = Command::new(bin).arg("check").arg(root).output().unwrap();
    assert!(!bad.status.success(), "bad README should fail check");
    assert!(String::from_utf8_lossy(&bad.stdout).contains("R"));
}

#[test]
fn repo_docs_pass_own_lint_rules() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let agents = guardrails::docs::lint_file(&repo.join("AGENTS.md"), false).unwrap();
    assert!(agents.is_empty(), "AGENTS.md lint problems: {agents:?}");
    let readme = guardrails::docs::lint_file(&repo.join("README.md"), true).unwrap();
    assert!(readme.is_empty(), "README.md lint problems: {readme:?}");
}

#[test]
fn changelog_and_semver_unit_cases() {
    use guardrails::changelog::{compare_versions, validate};
    use std::cmp::Ordering;
    assert_eq!(compare_versions("1.0.0", "1.0.0-rc.1"), Ordering::Greater);
    assert_eq!(
        compare_versions("1.0.0-alpha.2", "1.0.0-alpha.10"),
        Ordering::Less
    );
    assert_eq!(
        compare_versions("99999999999999999999.0.0", "2.0.0"),
        Ordering::Greater
    );
    assert_eq!(validate("# Changelog\n\n## [Unreleased]\n").len(), 1);
}

fn run_git(root: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_repo(root: &std::path::Path) {
    run_git(root, &["init", "-q"]);
    run_git(root, &["config", "user.name", "T"]);
    run_git(root, &["config", "user.email", "t@example.com"]);
}

fn commit_with_date(root: &std::path::Path, msg: &str, date: &str) -> String {
    let out = Command::new("git")
        .args(["commit", "-q", "--allow-empty", "-m", msg])
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(out.status.success());
    run_git(root, &["rev-parse", "HEAD"])
}

#[test]
fn untrack_invalidates_cache_tree_for_write_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    std::fs::write(root.join("AGENTS.md"), "old").unwrap();
    std::fs::write(root.join("README.md"), "readme").unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "fn a(){}").unwrap();
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-q", "-m", "feat: add files"]);
    // 强制 git 生成并写入 TREE 缓存扩展，模拟真实已提交仓库
    run_git(root, &["write-tree"]);

    let repo = guardrails::git::open_repo(root).unwrap();
    guardrails::git::untrack_paths(&repo, &["AGENTS.md".to_string()]).unwrap();
    assert_eq!(run_git(root, &["ls-files", "AGENTS.md"]), "");
    assert_eq!(run_git(root, &["ls-files", "README.md"]), "README.md");
    let tree_files = run_git(root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(
        tree_files.contains("AGENTS.md"),
        "HEAD tree still has AGENTS.md: {tree_files}"
    );
    let new_tree = run_git(root, &["write-tree"]);
    let entries = run_git(root, &["ls-tree", "-r", "--name-only", &new_tree]);
    assert!(
        !entries.lines().any(|l| l == "AGENTS.md"),
        "write-tree kept AGENTS.md: {entries}"
    );
    assert!(entries.lines().any(|l| l == "README.md") && entries.lines().any(|l| l == "src/a.rs"));
}

#[test]
fn commits_in_range_matches_git_rev_list() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    let root_sha = commit_with_date(root, "update bad root", "2025-01-01T12:00:00Z");
    run_git(root, &["tag", "-a", "vbase", "-m", "tag msg", &root_sha]);

    // main 上的新时间戳分支点（from 时间晚于 topic 提交时间，专门触发时间截断陷阱）
    run_git(root, &["checkout", "-q", "-b", "mainline"]);
    let main_sha = commit_with_date(root, "chore: main newer timestamp", "2025-01-20T12:00:00Z");

    // 旧时间戳分支（比 from 早 14 天）
    run_git(root, &["checkout", "-q", "-b", "topic", &root_sha]);
    commit_with_date(root, "fix: topic one", "2025-01-06T12:00:00Z");
    let topic_sha = commit_with_date(root, "fix: topic two", "2025-01-07T12:00:00Z");
    run_git(
        root,
        &["tag", "-a", "vtopic", "-m", "annotated", &topic_sha],
    );

    // 多行首段 subject 按 %s 折叠
    let out = Command::new("git")
        .args([
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "feat: add x\nmore detail",
        ])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(out.status.success());
    run_git(root, &["tag", "vhead"]);

    let repo = guardrails::git::open_repo(root).unwrap();
    for range in [
        format!("{main_sha}..{topic_sha}"),
        "vbase..vhead".to_string(),
        "vbase..HEAD".to_string(),
        "vtopic^!".to_string(),
        "vtopic^@".to_string(),
        "vbase...vhead".to_string(),
        "HEAD~2...vtopic".to_string(),
        "HEAD^!".to_string(),
    ] {
        let git_shas: Vec<String> = run_git(root, &["rev-list", &range])
            .lines()
            .filter(|l| !l.is_empty())
            .map(|s| run_git(root, &["rev-parse", "--short=7", s]))
            .collect();
        let mut expected: Vec<String> = git_shas;
        expected.sort();
        let mut actual: Vec<String> = guardrails::git::commits_in_range(&repo, &range)
            .unwrap_or_else(|e| panic!("range {range} failed: {e}"))
            .into_iter()
            .map(|entry| entry.short)
            .collect();
        actual.sort();
        assert_eq!(actual, expected, "range {range} mismatch");
    }

    let subjects: Vec<String> = guardrails::git::commits_in_range(&repo, "vhead^!")
        .unwrap()
        .into_iter()
        .map(|entry| entry.subject)
        .collect();
    assert_eq!(subjects, vec!["feat: add x more detail".to_string()]);
}

#[test]
fn changelog_edge_cases_never_panic() {
    use guardrails::changelog::validate;
    assert!(!validate("## [Unreleased]\n\n# Changelog\n").is_empty());
    let zero_year = "# Changelog\n\nAll notable changes to this project will be documented in this file.\n\nThe format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).\n\n## [Unreleased]\n\n### Added\n- x\n\n## [0.1.0] - 0000-01-01\n";
    assert!(validate(zero_year)
        .iter()
        .any(|e| e.contains("invalid ISO date: 0000-01-01")));
}

#[test]
fn worktree_install_writes_shared_config() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("main");
    std::fs::create_dir_all(&main).unwrap();
    init_repo(&main);
    std::fs::write(main.join("README.md"), "# 标题\n").unwrap();
    std::fs::write(main.join("LICENSE"), "MIT\n").unwrap();
    run_git(&main, &["add", "."]);
    run_git(&main, &["commit", "-q", "-m", "feat: init"]);

    let wt = tmp.path().join("wt");
    run_git(
        &main,
        &["worktree", "add", wt.to_str().unwrap(), "-b", "wt-branch"],
    );
    std::env::set_var("GUARDRAILS_BIN", env!("CARGO_BIN_EXE_guardrails"));
    let report = guardrails::install::install(&wt, true);
    assert!(report.is_ok(), "worktree install failed: {report:?}");
    assert_eq!(run_git(&main, &["config", "core.hooksPath"]), ".githooks");
}

#[test]
fn hygiene_and_docs_small_rule_edges() {
    assert!(guardrails::hygiene::violation("src/.o").is_some());
    assert!(guardrails::hygiene::violation("src/.pyc").is_some());
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("LICENSE"), "MIT\n").unwrap();
    let f = tmp.path().join("t.md");
    std::fs::write(&f, "# 标题\n\n说明 < 临时 \"引用\" > 内容。\n").unwrap();
    let problems = guardrails::docs::lint_file(&f, false).unwrap();
    assert!(
        !problems.iter().any(|p| p.contains("R11")),
        "unexpected R11: {problems:?}"
    );
}

#[test]
fn changelog_permission_rules() {
    use guardrails::commit::{can_edit_changelog, check_changelog_permission};
    for s in [
        "feat: add x",
        "feat(ui)!: break api",
        "fix(parser): handle empty",
        "chore(release): 1.2.3",
        "chore(release)!: 2.0.0",
    ] {
        assert!(can_edit_changelog(s), "{s} should be allowed");
        assert!(check_changelog_permission(s, true).is_ok());
    }
    for s in [
        "chore: update scripts",
        "chore(release-notes): edit",
        "docs: update changelog wording",
        "refactor: extract helper",
        "perf: speed up loop",
        "test: add cases",
        "style: fmt",
        "build: bump gradle",
        "ci: adjust workflow",
    ] {
        assert!(!can_edit_changelog(s), "{s} should be denied");
        assert!(check_changelog_permission(s, false).is_ok());
        let err = check_changelog_permission(s, true).unwrap_err();
        assert!(
            err.contains("保持原提交类型"),
            "missing direction in: {err}"
        );
        assert!(
            err.contains("不要通过修改提交类型绕过"),
            "missing warning in: {err}"
        );
    }
}

#[test]
fn commit_msg_hook_blocks_non_whitelist_changelog_edits() {
    let bin = env!("CARGO_BIN_EXE_guardrails");
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    std::fs::write(root.join("README.md"), "# 标题\n").unwrap();
    std::fs::write(root.join("LICENSE"), "MIT\n").unwrap();
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-q", "-m", "feat: initial commit"]);

    let valid_cl = |extra: &str| {
        format!("# Changelog\n\nAll notable changes to this project will be documented in this file.\n\nThe format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).\n\n## [Unreleased]\n\n### Added\n- item{extra}\n")
    };

    // 直接调用 commit-msg 子命令：staged CHANGELOG 时 chore/docs 被拒，feat/chore(release) 放行
    std::fs::write(root.join("CHANGELOG.md"), valid_cl("")).unwrap();
    run_git(root, &["add", "CHANGELOG.md"]);
    let msg = root.join("msg.txt");
    for (subject, allowed) in [
        ("chore: touch changelog", false),
        ("docs: touch changelog", false),
        ("chore(release): 1.0.0", true),
        ("feat: touch changelog", true),
    ] {
        std::fs::write(&msg, format!("{subject}\n")).unwrap();
        let out = Command::new(bin)
            .arg("commit-msg")
            .arg(&msg)
            .current_dir(root)
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            allowed,
            "{subject}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if !allowed {
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains("不要通过修改提交类型绕过"), "{err}");
        }
    }

    // 装上符号链接 hook 后，真实 git commit 会被 commit-msg 拦截，提交类型改对则放行
    let githooks = root.join(".githooks");
    std::fs::create_dir_all(&githooks).unwrap();
    std::os::unix::fs::symlink(bin, githooks.join("commit-msg")).unwrap();
    std::os::unix::fs::symlink(bin, githooks.join("pre-commit")).unwrap();
    run_git(root, &["config", "core.hooksPath", ".githooks"]);
    // commit-msg 已能拦；pre-commit 也跑，但 HEAD^! 初始提交不碰 CHANGELOG，不会误伤

    let head_before = run_git(root, &["rev-parse", "HEAD"]);
    assert!(!git_commit_raw(
        root,
        &["commit", "-q", "-m", "chore: bad changelog edit"]
    ));
    assert_eq!(
        run_git(root, &["rev-parse", "HEAD"]),
        head_before,
        "bad commit should not land"
    );
    assert!(git_commit_raw(
        root,
        &["commit", "-q", "-m", "feat: good changelog edit"]
    ));

    // 用 --no-verify 构造一个已落库的非白名单 CHANGELOG 提交，验证 guardrails check 范围检查也能抓出
    assert!(git_commit_raw(
        root,
        &[
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "chore: empty"
        ]
    ));
    std::fs::write(root.join("CHANGELOG.md"), valid_cl("\n- second")).unwrap();
    run_git(root, &["add", "CHANGELOG.md"]);
    assert!(git_commit_raw(
        root,
        &[
            "commit",
            "-q",
            "--no-verify",
            "-m",
            "docs: sneaky changelog edit"
        ]
    ));
    let check = Command::new(bin)
        .arg("check")
        .arg(root)
        .env("RANGE", "HEAD^!")
        .output()
        .unwrap();
    assert!(!check.status.success());
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(stdout.contains("不要通过修改提交类型绕过"), "{stdout}");

    // 未暂存（只在工作区改）的 CHANGELOG 不属于本次提交，不应误伤
    std::fs::write(root.join("CHANGELOG.md"), valid_cl("\n- unstaged")).unwrap();
    std::fs::write(&msg, "chore: only unrelated staged file\n").unwrap();
    std::fs::write(root.join("README.md"), "# 标题\n\n改动。\n").unwrap();
    run_git(root, &["add", "README.md"]);
    let out = Command::new(bin)
        .arg("commit-msg")
        .arg(&msg)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "unstaged CHANGELOG must not fail: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn git_commit_raw(root: &std::path::Path, args: &[&str]) -> bool {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
        .status
        .success()
}
