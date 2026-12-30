use std::path::PathBuf;

use clap::{Parser, Subcommand};
use guardrails::{hook_commit_msg, hook_pre_commit, install, runner, selftest, sync};

#[derive(Parser)]
#[command(
    name = "guardrails",
    version,
    about = "个人自用 lint 规则与仓库检查工具"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 检查仓库（默认当前目录）：changelog、commit、docs、release
    Check {
        path: Option<PathBuf>,
        /// 额外运行仓库卫生检查
        #[arg(long)]
        hygiene: bool,
    },
    /// 把 hooks 符号链接、AGENTS.md、markdownlint 配置安装到目标 git 仓库
    Install {
        /// 覆盖目标仓库已存在的同名文件
        #[arg(long)]
        force: bool,
        repo: PathBuf,
    },
    /// 按清单（默认 ./downstreams.txt）批量 force 同步到下游仓库
    Sync { manifest: Option<PathBuf> },
    /// 运行全部规则 fixture 自检
    Selftest,
    /// git commit-msg hook 入口
    CommitMsg { file: PathBuf },
    /// git pre-commit hook 入口
    PreCommit,
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(argv0) = args
        .first()
        .and_then(|a| PathBuf::from(a).file_name().map(|s| s.to_owned()))
    {
        let code = match argv0.to_str() {
            Some("pre-commit") => Some(hook_pre_commit()),
            Some("commit-msg") => {
                let file = args.get(1).map(PathBuf::from);
                Some(match file {
                    Some(f) => hook_commit_msg(&f),
                    None => {
                        eprintln!("commit-msg 需要消息文件路径");
                        2
                    }
                })
            }
            _ => None,
        };
        if let Some(code) = code {
            std::process::exit(code);
        }
    }

    let cli = Cli::parse();
    let code = match cli.command {
        Command::Check { path, hygiene } => {
            let root = path.unwrap_or_else(|| PathBuf::from("."));
            if runner::run(&root, hygiene).ok() {
                0
            } else {
                1
            }
        }
        Command::Install { force, repo } => install::install_cli(force, &repo),
        Command::Sync { manifest } => sync::run(manifest.as_deref()),
        Command::Selftest => selftest::run_cli(),
        Command::CommitMsg { file } => hook_commit_msg(&file),
        Command::PreCommit => hook_pre_commit(),
    };
    std::process::exit(code);
}
