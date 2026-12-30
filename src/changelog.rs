use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

const PREAMBLE: [&str; 2] = [
    "All notable changes to this project will be documented in this file.",
    "The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).",
];

fn version_body() -> String {
    let number = r"(?:0|[1-9][0-9]*)";
    let pre = r"(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)";
    format!(
        r"{number}\.{number}\.{number}(?:-{pre}(?:\.{pre})*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
    )
}

fn version_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let number = r"(?:0|[1-9][0-9]*)";
        let pre = r"(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)";
        Regex::new(&format!(
            r"^(?P<major>{number})\.(?P<minor>{number})\.(?P<patch>{number})(?:-(?P<prerelease>{pre}(?:\.{pre})*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
        ))
        .expect("valid version regex")
    })
}

fn release_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(&format!(
            r"^## \[(?P<version>{})\] - (?P<date>[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}})$",
            version_body()
        ))
        .expect("valid release heading regex")
    })
}

fn is_category(line: &str) -> bool {
    matches!(
        line,
        "### Added"
            | "### Changed"
            | "### Deprecated"
            | "### Removed"
            | "### Fixed"
            | "### Security"
    )
}

fn cmp_numeric_text(a: &str, b: &str) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

pub fn compare_versions(left: &str, right: &str) -> Ordering {
    let lc = version_re().captures(left);
    let rc = version_re().captures(right);
    let (Some(lc), Some(rc)) = (lc, rc) else {
        return left.cmp(right);
    };
    for key in ["major", "minor", "patch"] {
        let ord = cmp_numeric_text(&lc[key], &rc[key]);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    let a_pre = lc.name("prerelease").map(|m| m.as_str());
    let b_pre = rc.name("prerelease").map(|m| m.as_str());
    match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => {
            let a_parts: Vec<&str> = a.split('.').collect();
            let b_parts: Vec<&str> = b.split('.').collect();
            for (av, bv) in a_parts.iter().zip(b_parts.iter()) {
                if av == bv {
                    continue;
                }
                let an = av.bytes().all(|c| c.is_ascii_digit());
                let bn = bv.bytes().all(|c| c.is_ascii_digit());
                if an != bn {
                    return if an {
                        Ordering::Less
                    } else {
                        Ordering::Greater
                    };
                }
                return if an {
                    cmp_numeric_text(av, bv)
                } else {
                    av.cmp(bv)
                };
            }
            a_parts.len().cmp(&b_parts.len())
        }
    }
}

fn valid_iso_date(date: &str) -> bool {
    let mut parts = date.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let (Ok(year), Ok(month), Ok(day)) = (y.parse::<u32>(), m.parse::<u32>(), d.parse::<u32>())
    else {
        return false;
    };
    if year < 1 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day >= 1 && day <= days_in_month
}

/// 对应 Python ITEM_RE `^\s*[-+*](?:\s+(.*))?$` 的 fullmatch 结果：None 表示不是列表项，Some(非空内容) 表示有内容的列表项。
fn list_item(line: &str) -> Option<Option<String>> {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    match chars.next() {
        Some('-' | '+' | '*') => {}
        _ => return None,
    }
    let rest = &trimmed[1..];
    if rest.is_empty() {
        return Some(None);
    }
    let first = rest.chars().next().unwrap_or(' ');
    if !first.is_whitespace() {
        return None;
    }
    let content = rest.trim();
    if content.is_empty() {
        Some(None)
    } else {
        Some(Some(content.to_string()))
    }
}

pub fn validate(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut h1s: Vec<usize> = Vec::new();
    let mut h2s: Vec<(usize, &str)> = Vec::new();
    let mut unreleased: Vec<usize> = Vec::new();
    let mut releases: Vec<(usize, &str)> = Vec::new();
    let mut categories: Vec<(usize, bool)> = Vec::new();
    let mut current_category: Option<usize> = None;
    let mut seen_versions: HashMap<&str, usize> = HashMap::new();

    for (idx, &line) in lines.iter().enumerate() {
        let number = idx + 1;
        if line.starts_with('#') && !line.starts_with("##") {
            h1s.push(number);
            current_category = None;
        } else if line.starts_with("##") && !line.starts_with("###") {
            h2s.push((number, line));
            current_category = None;
            if line == "## [Unreleased]" {
                unreleased.push(number);
                continue;
            }
            let Some(caps) = release_re().captures(line) else {
                errors.push(format!("{number}: invalid release heading: {line}"));
                continue;
            };
            let Some(version_match) = caps.name("version") else {
                continue;
            };
            let version = version_match.as_str();
            if let Some(&first_line) = seen_versions.get(version) {
                errors.push(format!(
                    "{number}: duplicate version {version} (first at line {first_line})"
                ));
            }
            seen_versions.insert(version, number);
            let date = caps.name("date").map(|m| m.as_str()).unwrap_or("");
            if !valid_iso_date(date) {
                errors.push(format!("{number}: invalid ISO date: {date}"));
            }
            releases.push((number, version));
        } else if line.starts_with("###") && !line.starts_with("####") {
            if !is_category(line) {
                errors.push(format!("{number}: invalid category: {line}"));
                current_category = None;
            } else {
                categories.push((number, false));
                current_category = Some(categories.len() - 1);
            }
        } else if let Some(ci) = current_category {
            if let Some(item) = list_item(line) {
                match item {
                    Some(_) => categories[ci].1 = true,
                    None => errors.push(format!("{number}: empty changelog entry")),
                }
            }
        }
    }

    if h1s.len() != 1 || lines.get(h1s[0] - 1).copied() != Some("# Changelog") {
        errors.push("expected exactly one H1: # Changelog".to_string());
    }
    if unreleased.len() != 1 {
        errors.push("expected exactly one H2: ## [Unreleased]".to_string());
    }
    if h2s.first().map(|(_, l)| *l) != Some("## [Unreleased]") {
        errors.push("## [Unreleased] must be the first H2 section".to_string());
    }
    if h1s.len() == 1 && !h2s.is_empty() {
        let start = h1s[0];
        let end = h2s[0].0.saturating_sub(1);
        let slice = if start <= end {
            lines.get(start..end).unwrap_or(&[])
        } else {
            &[]
        };
        let preamble: Vec<&str> = slice
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if preamble.as_slice() != PREAMBLE {
            errors.push("changelog preamble below H1 does not match the standard text".to_string());
        }
    }

    for ((prev_line, prev), (num, version)) in releases.iter().zip(releases.iter().skip(1)) {
        if compare_versions(prev, version) == Ordering::Less {
            errors.push(format!(
                "{num}: {version} is newer than {prev} at line {prev_line}; releases must be newest first"
            ));
        }
    }
    for (number, has_entry) in categories {
        if !has_entry {
            errors.push(format!("{number}: category has no nonempty entries"));
        }
    }
    errors
}

pub fn validate_file(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(validate(&text))
}
