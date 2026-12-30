use std::path::{Path, PathBuf};

use crate::install;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SyncStats {
    pub total: usize,
    pub pass: usize,
    pub fail: usize,
    pub skip: usize,
}

impl SyncStats {
    pub fn ok(self) -> bool {
        self.fail == 0
    }

    pub fn summary_line(self) -> String {
        format!(
            "下游 {} 个：成功 {}，失败 {}，跳过 {}",
            self.total, self.pass, self.fail, self.skip
        )
    }
}

pub fn manifest_path(manifest: Option<&Path>) -> PathBuf {
    match manifest {
        Some(m) => m.to_path_buf(),
        None => {
            let local = PathBuf::from("downstreams.txt");
            if local.is_file() {
                local
            } else {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("downstreams.txt")
            }
        }
    }
}

pub fn execute(manifest: Option<&Path>) -> Result<SyncStats, String> {
    let path = manifest_path(manifest);
    let abs = std::path::absolute(&path).map_err(|err| format!("清单路径解析失败：{err}"))?;
    let content =
        std::fs::read_to_string(&abs).map_err(|_| format!("清单不存在：{}", abs.display()))?;
    let base_dir = abs.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut stats = SyncStats::default();

    for raw in content.lines() {
        let entry = raw.trim_end_matches('\r');
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        stats.total += 1;
        let candidate = if Path::new(entry).is_absolute() {
            PathBuf::from(entry)
        } else {
            base_dir.join(entry)
        };
        if !candidate.is_dir() {
            stats.skip += 1;
            println!("skip  {entry}（目录不存在）");
            continue;
        }
        match install::install(&candidate, true) {
            Ok(report) if report.ok() => {
                stats.pass += 1;
                println!("ok    {entry}  {}", report.summary_line());
            }
            Ok(report) => {
                stats.fail += 1;
                println!("FAIL  {entry}");
                println!("        {}", report.summary_line());
            }
            Err(err) => {
                stats.fail += 1;
                println!("FAIL  {entry}\n        {err}");
            }
        }
    }
    println!("\n{}", stats.summary_line());
    Ok(stats)
}

pub fn run(manifest: Option<&Path>) -> i32 {
    match execute(manifest) {
        Ok(stats) => {
            if stats.ok() {
                0
            } else {
                1
            }
        }
        Err(err) => {
            eprintln!("{err}");
            2
        }
    }
}
