#!/usr/bin/env bash
set -u
export PYTHONDONTWRITEBYTECODE=1
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$ROOT" || exit 1

pass=0 fail=0 skip=0
runner=()
if command -v markdownlint-cli2 >/dev/null 2>&1; then
    runner=(markdownlint-cli2)
else
    fail=$((fail + 1))
    printf 'FAIL: 没有 markdownlint-cli2，请全局安装：npm install -g markdownlint-cli2\n'
fi

mapfile -t files < <(git ls-files '*.md')
if [ "${#runner[@]}" -gt 0 ]; then
    if [ "${#files[@]}" -eq 0 ]; then
        printf 'ok: 没有 markdown 文件\n'
        pass=$((pass + 1))
    elif out=$("${runner[@]}" "${files[@]}" 2>&1); then
        pass=$((pass + 1)); printf 'ok: %d 份文档通过 markdownlint\n' "${#files[@]}"
    else
        fail=$((fail + 1))
        printf 'FAIL: markdownlint\n%s\n' "$out" | tail -30
    fi
fi

if [ "${#files[@]}" -gt 0 ]; then
    if out=$(python3 checks/docs/lint.py --all-docs "${files[@]}" 2>&1); then
        pass=$((pass + 1))
        printf 'ok: README 与 %d 份文档符合排版规则\n' "${#files[@]}"
    else
        fail=$((fail + 1))
        printf '%s\n' "$out" | grep -v '^# summary' | head -20
    fi
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
printf '# 自检\n' > "$tmp/LICENSE"
expect_docs() {
    local name=$1 expected=$2
    shift 2
    local actual=fail
    (cd "$tmp" && python3 "$ROOT/checks/docs/lint.py" --all-docs "$@" >/dev/null 2>&1) && actual=pass
    if [ "$actual" = "$expected" ]; then
        pass=$((pass + 1)); printf 'ok: %s\n' "$name"
    else
        fail=$((fail + 1)); printf 'FAIL: %s\n' "$name"
    fi
}
printf '# 自检\n\n见 https://example.com/foo 这里。\n' > "$tmp/bare.md"
printf '# 自检\n\n见[这里](https://example.com/foo)。\n' > "$tmp/linked.md"
printf '# 自检\n\n见[https://example.com/foo](https://example.com/foo)。\n' > "$tmp/self.md"
printf '# 自检\n\n见[`LICENSE`](LICENSE)。\n' > "$tmp/coded.md"
printf '# 自检\n\n见[LICENSE](LICENSE)。\n' > "$tmp/plain.md"
printf '# 自检\n\n见[这里](nowhere.md)。\n' > "$tmp/dead.md"
printf '# 自检\n' > "$tmp/alive-target.md"
printf '# 自检\n\n见[这里](alive-target.md)。\n' > "$tmp/alive.md"
printf '# 自检\n\n啊 `a` 啊。\n' > "$tmp/span.md"
printf '# 自检\n\n啊 [a](https://example.com) 啊。\n' > "$tmp/link.md"
printf '# 自检\n\n啊 **a** 啊。\n' > "$tmp/bold.md"
printf '# 自检\n\n啊`a`啊。\n' > "$tmp/tight.md"
printf '# 自检\n\n啊[a](https://example.com)啊。\n' > "$tmp/tight-link.md"
printf '# 自检\n\n```\n啊 a 啊\n```\n' > "$tmp/fenced.md"
mkdir -p "$tmp/nested"
printf '# 子文档\n\n## 用法\n\n正文。\n' > "$tmp/nested/README.md"
printf '# Changelog\n\nAll notable changes to this project will be documented in this file.\n\n## [Unreleased]\n\n### Added\n\n- Added standard English prose.\n\n[Unreleased]: https://example.com/compare/v1.0.0...HEAD\n' > "$tmp/CHANGELOG.md"
printf '# 自检\n\nThis ordinary paragraph intentionally has no ending punctuation\n' > "$tmp/ordinary.md"

expect_docs '标准英文 CHANGELOG 与引用定义放过' pass "$tmp/CHANGELOG.md"
printf '# Changelog\n\n<!-- markdownlint-disable MD024 -->\n\n## [Unreleased]\n' > "$tmp/CHANGELOG.md"
expect_docs 'CHANGELOG 的 HTML 注释放过' pass "$tmp/CHANGELOG.md"
printf '# Changelog\n\n## [Unreleased]\n\n### Added\n\n- 支持Rust功能\n' > "$tmp/CHANGELOG.md"
expect_docs '规范中文 CHANGELOG 放过' pass "$tmp/CHANGELOG.md"
printf '# Changelog\n\n## [Unreleased]\n\n### Added\n\n- 支持 Rust 功能。\n' > "$tmp/CHANGELOG.md"
expect_docs '中文 CHANGELOG 仍受文档检查' fail "$tmp/CHANGELOG.md"
expect_docs '普通文档的无效段落仍被拦下' fail "$tmp/ordinary.md"
expect_docs '裸网址被拦下' fail "$tmp/bare.md"
expect_docs '包成链接的网址放过' pass "$tmp/linked.md"
expect_docs '文字就是网址的链接放过' pass "$tmp/self.md"
expect_docs '链接文字里的行内代码被拦下' fail "$tmp/coded.md"
expect_docs '不带反引号的链接放过' pass "$tmp/plain.md"
expect_docs '死链被拦下' fail "$tmp/dead.md"
expect_docs '指向存在的文件放过' pass "$tmp/alive.md"
expect_docs '行内代码两侧的中英文空格被拦下' fail "$tmp/span.md"
expect_docs '链接两侧的中英文空格被拦下' fail "$tmp/link.md"
expect_docs '强调两侧的中英文空格被拦下' fail "$tmp/bold.md"
expect_docs '紧贴语法的中文放过' pass "$tmp/tight.md" "$tmp/tight-link.md"
expect_docs '代码块内的空格放过' pass "$tmp/fenced.md"
expect_docs '子目录 README 按普通文档检查' pass "$tmp/nested/README.md"
printf '<p align="center">\n  <img width="240" alt="标志" src="https://example.com/logo.png">\n</p>\n\n<h1 align="center">自检</h1>\n\n## 许可\n' > "$tmp/README.md"
expect_docs '居中图片与 HTML 一级标题放过' pass "$tmp/README.md"
printf '<h1 align="center"></h1>\n\n## 许可\n' > "$tmp/README.md"
expect_docs '空 HTML 一级标题被拦下' fail "$tmp/README.md"
printf '# 自检\n\n## 用法\n\n正文。\n' > "$tmp/README.md"
expect_docs '根目录 README 不要求许可章节' pass "$tmp/README.md"
expect_docs '空文档列表放过' pass

printf '# summary pass=%d fail=%d skip=%d\n' "$pass" "$fail" "$skip"
[ "$fail" -eq 0 ]
