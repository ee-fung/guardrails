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
check '首次复制 AGENTS.md' cmp -s "$ROOT/AGENTS.md" "$target/AGENTS.md"
check '配置 hook 目录' test "$(git -C "$target" config core.hooksPath)" = .githooks
check '安装后检查通过' bash -c "cd '$target' && bash checks/run.sh >/dev/null"
check '不复制安装器自测' test ! -e "$target/checks/install/run.sh"
check '不复制模板仓库卫生规则' test ! -e "$target/checks/hygiene/run.sh"
check '不复制模板的忽略规则' test ! -e "$target/.gitignore"
check '不跟踪安装的护栏文件' test -z "$(git -C "$target" ls-files .githooks checks .markdownlint.json AGENTS.md)"
check '忽略安装的护栏文件' sh -c "cd '$target' && git check-ignore -q .githooks/pre-commit && git check-ignore -q checks/run.sh && git check-ignore -q checks/docs/lint.py && git check-ignore -q .markdownlint.json && git check-ignore -q AGENTS.md"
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
printf '# 本地代理说明\n' >"$target/AGENTS.md"
output=$(bash "$ROOT/install.sh" "$target" 2>&1)
status=$?
check '无 force 时安装仍成功' test "$status" -eq 0
check '无 force 时保留已有文件' grep -q '^# 本地 hook$' "$target/.githooks/pre-commit"
check '无 force 时保留已有 AGENTS.md' grep -Fqx '# 本地代理说明' "$target/AGENTS.md"
check '报告跳过已有文件' grep -q '^skip  .githooks/pre-commit' <<<"$output"

output=$(bash "$ROOT/install.sh" --force "$target" 2>&1)
status=$?
check 'force 安装成功' test "$status" -eq 0
check 'force 覆盖已有文件' cmp -s "$ROOT/.githooks/pre-commit" "$target/.githooks/pre-commit"
check 'force 覆盖 AGENTS.md' cmp -s "$ROOT/AGENTS.md" "$target/AGENTS.md"

printf '{}\n' >"$target/.markdownlint.json"
output=$(bash "$ROOT/install.sh" "$target" 2>&1)
status=$?
check '无 force 安装保留已有 markdownlint 配置' test "$status" -eq 0
check '无 force 报告跳过 markdownlint 配置' grep -q '^skip  .markdownlint.json' <<<"$output"
check '无 force 时 markdownlint 配置内容不变' grep -Fqx '{}' "$target/.markdownlint.json"
output=$(bash "$ROOT/install.sh" --force "$target" 2>&1)
status=$?
check 'force 覆盖 markdownlint 配置后安装成功' test "$status" -eq 0
check 'force 覆盖 markdownlint 配置' cmp -s "$ROOT/.markdownlint.json" "$target/.markdownlint.json"

nomd="$tmp/nomd"
mkdir -p "$nomd"
git init -q "$nomd"
git -C "$nomd" config user.name 'Guardrail Test'
git -C "$nomd" config user.email 'guardrail@example.com'
printf 'MIT\n' >"$nomd/LICENSE"
git -C "$nomd" add .
git -C "$nomd" commit -q -m 'feat: no docs'
output=$(bash "$ROOT/install.sh" "$nomd" 2>&1)
status=$?
check '没有 Markdown 文件的仓库安装成功' test "$status" -eq 0

printf '没有标题的文档\n' >"$target/README.md"
output=$(bash "$ROOT/install.sh" --force "$target" 2>&1)
status=$?
check '目标检查失败时安装返回失败' test "$status" -ne 0
check '检查失败仍保留安装结果' test "$(git -C "$target" config core.hooksPath)" = .githooks
check '重复安装不重复登记忽略' test "$(grep -Fxc 'checks/run.sh' "$target/.git/info/exclude")" -eq 1

legacy="$tmp/legacy"
mkdir -p "$legacy/checks/product" "$legacy/.githooks"
git init -q "$legacy"
git -C "$legacy" config user.name 'Guardrail Test'
git -C "$legacy" config user.email 'guardrail@example.com'
cp "$ROOT/checks/run.sh" "$legacy/checks/run.sh"
cp "$ROOT/.markdownlint.json" "$legacy/.markdownlint.json"
cp "$ROOT/.githooks/pre-commit" "$legacy/.githooks/pre-commit"
printf '#!/usr/bin/env bash\nprintf "# summary pass=1 fail=0\\n"\n' >"$legacy/checks/product/run.sh"
printf 'MIT\n' >"$legacy/LICENSE"
printf '# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n' >"$legacy/README.md"
git -C "$legacy" add .
git -C "$legacy" commit -q -m 'feat: legacy with tracked guardrails'
output=$(bash "$ROOT/install.sh" --force "$legacy" 2>&1)
status=$?
check '旧仓库同步成功' test "$status" -eq 0
check '旧仓库移除已跟踪的护栏文件' test -z "$(git -C "$legacy" ls-files .githooks checks/commit checks/docs checks/run.sh .markdownlint.json)"
check '旧仓库护栏文件仍在本地' test -f "$legacy/checks/docs/lint.py" -a -f "$legacy/.githooks/commit-msg"
check '旧仓库保留自有检查的跟踪' test "$(git -C "$legacy" ls-files checks/product/run.sh)" = checks/product/run.sh


custom="$tmp/custom"
mkdir -p "$custom/.githooks"
git init -q "$custom"
git -C "$custom" config user.name 'Guardrail Test'
git -C "$custom" config user.email 'guardrail@example.com'
printf '# 自定义 hook\n' >"$custom/.githooks/pre-commit"
printf '# 自定义代理说明\n' >"$custom/AGENTS.md"
printf 'MIT\n' >"$custom/LICENSE"
printf '# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n' >"$custom/README.md"
git -C "$custom" add .
git -C "$custom" commit -q -m 'feat: custom hook'
output=$(bash "$ROOT/install.sh" "$custom" 2>&1)
status=$?
check '无 force 安装保留已跟踪的自定义文件' test "$(git -C "$custom" ls-files .githooks/pre-commit)" = .githooks/pre-commit
check '无 force 安装保留已跟踪 AGENTS.md 的内容' grep -Fqx '# 自定义代理说明' "$custom/AGENTS.md"
check '无 force 安装保留已跟踪 AGENTS.md 的索引' test "$(git -C "$custom" ls-files AGENTS.md)" = AGENTS.md
check '无 force 不忽略已跳过的自定义文件' sh -c "! grep -Fxq .githooks/pre-commit '$custom/.git/info/exclude' && ! grep -Fxq AGENTS.md '$custom/.git/info/exclude'"
check '跳过自定义文件后安装仍成功' test "$status" -eq 0

history="$tmp/history"
mkdir -p "$history"
git init -q "$history"
git -C "$history" config user.name 'Guardrail Test'
git -C "$history" config user.email 'guardrail@example.com'
printf 'MIT\n' >"$history/LICENSE"
printf '# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n' >"$history/README.md"
git -C "$history" add .
git -C "$history" commit -q -m 'update stuff'
printf 'MIT License\n' >"$history/LICENSE"
git -C "$history" commit -q -am 'feat: good head'
output=$(bash "$ROOT/install.sh" "$history" 2>&1)
status=$?
check '旧历史坏提交不阻塞首次安装' test "$status" -eq 0

syncrepo="$tmp/syncrepo"
mkdir -p "$syncrepo"
git init -q "$syncrepo"
git -C "$syncrepo" config user.name 'Guardrail Test'
git -C "$syncrepo" config user.email 'guardrail@example.com'
printf 'MIT\n' >"$syncrepo/LICENSE"
printf '# 目标\n\n## 许可\n\nMIT，见[LICENSE](LICENSE)。\n' >"$syncrepo/README.md"
git -C "$syncrepo" add .
git -C "$syncrepo" commit -q -m 'feat: initialize sync target'
notgit="$tmp/notgit"
mkdir -p "$notgit"
manifest="$tmp/downstreams.txt"
printf '# comment\r\n%s\r\n%s\r\n%s\r' "$tmp/missing-dir" "$notgit" "$syncrepo" >"$manifest"
output=$(bash "$ROOT/sync.sh" "$manifest" 2>&1)
status=$?
check 'sync 有失败时返回非零' test "$status" -ne 0
check 'sync 汇总成功失败跳过' grep -q '下游 3 个：成功 1，失败 1，跳过 1' <<<"$output"
check 'sync 给有效仓库安装 hook' test "$(git -C "$syncrepo" config core.hooksPath)" = .githooks
check 'sync force 同步 AGENTS.md' cmp -s "$ROOT/AGENTS.md" "$syncrepo/AGENTS.md"
manifest_ok="$tmp/downstreams-ok.txt"
printf '# comment\r\n%s' "$tmp/missing-dir" >"$manifest_ok"
output=$(bash "$ROOT/sync.sh" "$manifest_ok" 2>&1)
status=$?
check 'sync 只有跳过时返回零' test "$status" -eq 0
check 'sync 报告跳过数' grep -q '下游 1 个：成功 0，失败 0，跳过 1' <<<"$output"

printf '# summary pass=%d fail=%d\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
