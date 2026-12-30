use std::path::Path;

use crate::{changelog, commit, docs, git, hygiene, release};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub pass: usize,
    pub fail: usize,
    pub skip: usize,
    pub errors: usize,
}

impl Summary {
    pub fn ok(self) -> bool {
        self.fail == 0 && self.errors == 0
    }
}

fn run_part(total: &mut Summary, name: &str, check: fn(&Path) -> Summary, root: &Path) {
    println!("== {name}");
    let part = check(root);
    total.pass += part.pass;
    total.fail += part.fail;
    total.skip += part.skip;
    total.errors += part.errors;
    println!(
        "# summary pass={} fail={} skip={}",
        part.pass, part.fail, part.skip
    );
}

fn check_changelog(root: &Path) -> Summary {
    let path = root.join("CHANGELOG.md");
    if !path.is_file() {
        println!("skip: CHANGELOG.md is absent");
        return Summary {
            pass: 0,
            fail: 0,
            skip: 1,
            errors: 0,
        };
    }
    match changelog::validate_file(&path) {
        Ok(errors) if errors.is_empty() => {
            println!("ok: CHANGELOG.md 符合 Keep a Changelog 与 SemVer");
            Summary {
                pass: 1,
                fail: 0,
                skip: 0,
                errors: 0,
            }
        }
        Ok(errors) => {
            println!("FAIL: CHANGELOG.md");
            for e in errors {
                println!("{}: {}", path.display(), e);
            }
            Summary {
                pass: 0,
                fail: 1,
                skip: 0,
                errors: 0,
            }
        }
        Err(err) => {
            println!("FAIL: {err}");
            Summary {
                pass: 0,
                fail: 1,
                skip: 0,
                errors: 0,
            }
        }
    }
}

fn check_commit(root: &Path) -> Summary {
    match git::open_repo(root) {
        Ok(repo) => {
            let (pass, fail) = commit::check_commits(&repo);
            Summary {
                pass,
                fail,
                skip: 0,
                errors: 0,
            }
        }
        Err(err) => {
            println!("FAIL: {err}");
            Summary {
                pass: 0,
                fail: 1,
                skip: 0,
                errors: 0,
            }
        }
    }
}

fn check_docs(root: &Path) -> Summary {
    let md_files: Vec<String> = git::open_repo(root)
        .ok()
        .and_then(|r| git::tracked_paths(&r).ok())
        .map(|paths| paths.into_iter().filter(|p| p.ends_with(".md")).collect())
        .unwrap_or_default();
    let (pass, fail) = docs::run_docs_check(root, &md_files);
    Summary {
        pass,
        fail,
        skip: 0,
        errors: 0,
    }
}

fn check_hygiene(root: &Path) -> Summary {
    match git::open_repo(root) {
        Ok(repo) => {
            let (pass, fail) = hygiene::run_hygiene_check(root, &repo);
            Summary {
                pass,
                fail,
                skip: 0,
                errors: 0,
            }
        }
        Err(err) => {
            println!("FAIL: {err}");
            Summary {
                pass: 0,
                fail: 1,
                skip: 0,
                errors: 1,
            }
        }
    }
}

fn check_release(root: &Path) -> Summary {
    let tags = git::open_repo(root)
        .ok()
        .and_then(|r| git::release_tags(&r).ok());
    let Some(tags) = tags else {
        println!("FAIL: 读取标签失败");
        return Summary {
            pass: 0,
            fail: 1,
            skip: 0,
            errors: 1,
        };
    };
    if tags.is_empty() {
        println!("skip: 没有本地 v* 标签");
        return Summary {
            pass: 0,
            fail: 0,
            skip: 1,
            errors: 0,
        };
    }
    let (mut pass, mut fail) = (0, 0);
    for (tag, subject) in tags {
        let outcome = subject.and_then(|s| release::check_tag(&tag, &s));
        match outcome {
            Ok(()) => {
                pass += 1;
                println!("ok: {tag}");
            }
            Err(err) => {
                fail += 1;
                println!("FAIL: {tag}\n{err}");
            }
        }
    }
    Summary {
        pass,
        fail,
        skip: 0,
        errors: 0,
    }
}

pub fn run(repo_root: &Path, include_hygiene: bool) -> Summary {
    let repo = match git::discover_repo(repo_root) {
        Ok(repo) => repo,
        Err(err) => {
            eprintln!("{err}");
            return Summary {
                pass: 0,
                fail: 0,
                skip: 0,
                errors: 1,
            };
        }
    };
    let root = git::repo_work_dir(&repo).unwrap_or_else(|_| repo_root.to_path_buf());

    let mut total = Summary::default();
    run_part(&mut total, "changelog", check_changelog, &root);
    run_part(&mut total, "commit", check_commit, &root);
    run_part(&mut total, "docs", check_docs, &root);
    if include_hygiene {
        run_part(&mut total, "hygiene", check_hygiene, &root);
    }
    run_part(&mut total, "release", check_release, &root);

    println!(
        "\n# total pass={} fail={} skip={} errors={}",
        total.pass, total.fail, total.skip, total.errors
    );
    total
}
