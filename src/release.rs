use regex::Regex;
use std::sync::OnceLock;

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$").expect("tag regex")
    })
}

pub fn check_tag(tag: &str, subject: &str) -> Result<(), String> {
    if !tag_re().is_match(tag) {
        return Err(format!("标签必须是 vX.Y.Z，数字不能有前导零：{tag}"));
    }
    let version = &tag[1..];
    let expected = format!("chore(release): {version}");
    if subject != expected {
        return Err(format!(
            "标签 {tag} 的提交标题必须是 chore(release): {version}，实际为：{subject}"
        ));
    }
    Ok(())
}
