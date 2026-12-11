#!/usr/bin/env bash
set -u
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)

pass=0 fail=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
target="$tmp/target"
mkdir -p "$target" "$tmp/bin"
git init -q "$target"
git -C "$target" config user.name 'Guardrail Test'
git -C "$target" config user.email 'guardrail@example.com'
printf '# 目标仓库\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n' >"$target/README.md"
printf 'MIT\n' >"$target/LICENSE"
git -C "$target" add README.md LICENSE
git -C "$target" commit -q -m 'feat: initialize target'
printf '#!/bin/sh\nexit 0\n' >"$tmp/bin/markdownlint-cli2"
chmod +x "$tmp/bin/markdownlint-cli2"
export PATH="$tmp/bin:$PATH"

check() {
    local name=$1
    shift
    if "$@"; then
        pass=$((pass + 1)); printf 'ok: %s\n' "$name"
    else
        fail=$((fail + 1)); printf 'FAIL: %s\n' "$name"
    fi
}

output=$(bash "$ROOT/install.sh" "$target" 2>&1)
status=$?
check '首次安装成功' test "$status" -eq 0
check '安装总入口' cmp -s "$ROOT/checks/run.sh" "$target/checks/run.sh"
check '配置 hook 目录' test "$(git -C "$target" config core.hooksPath)" = .githooks
check '安装后检查通过' bash -c "cd '$target' && bash checks/run.sh >/dev/null"
check '不复制安装器自测' test ! -e "$target/checks/install/run.sh"
check '不复制模板仓库卫生规则' test ! -e "$target/checks/hygiene/run.sh"
check '不复制模板的忽略规则' test ! -e "$target/.gitignore"
printf 'update stuff\n' >"$tmp/bad-msg"
if git -C "$target" commit -q --allow-empty -F "$tmp/bad-msg" >/dev/null 2>&1; then
    fail=$((fail + 1)); printf 'FAIL: git 提交时 commit-msg 钩子未生效\n'
else
    pass=$((pass + 1)); printf 'ok: git 提交时 commit-msg 钩子生效\n'
fi
if git -C "$target" commit -q --allow-empty -m 'chore: prove the hooks run' >/dev/null 2>&1; then
    pass=$((pass + 1)); printf 'ok: git 提交时检查放行合规标题\n'
else
    fail=$((fail + 1)); printf 'FAIL: git 提交时合规标题被拒\n'
fi

printf '没有标题的文档\n' >"$target/README.md"
if (cd "$target" && bash .githooks/pre-commit >/dev/null 2>&1); then
    fail=$((fail + 1)); printf 'FAIL: 提交前 hook 未拦截无效文档\n'
else
    pass=$((pass + 1)); printf 'ok: 提交前 hook 拦截无效文档\n'
fi
git -C "$target" show HEAD:README.md >"$target/README.md"

printf '# 本地 hook\n' >"$target/.githooks/pre-commit"
output=$(bash "$ROOT/install.sh" "$target" 2>&1)
status=$?
check '无 force 时安装仍成功' test "$status" -eq 0
check '无 force 时保留已有文件' grep -q '^# 本地 hook$' "$target/.githooks/pre-commit"
check '报告跳过已有文件' grep -q '^skip  .githooks/pre-commit' <<<"$output"

output=$(bash "$ROOT/install.sh" --force "$target" 2>&1)
status=$?
check 'force 安装成功' test "$status" -eq 0
check 'force 覆盖已有文件' cmp -s "$ROOT/.githooks/pre-commit" "$target/.githooks/pre-commit"

printf '没有标题的文档\n' >"$target/README.md"
output=$(bash "$ROOT/install.sh" --force "$target" 2>&1)
status=$?
check '目标检查失败时安装返回失败' test "$status" -ne 0
check '检查失败仍保留安装结果' test "$(git -C "$target" config core.hooksPath)" = .githooks

printf '# summary pass=%d fail=%d\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
