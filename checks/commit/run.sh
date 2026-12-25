#!/usr/bin/env bash
set -u
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$ROOT" || exit 1
. "$ROOT/checks/commit/validate.sh"

range=${RANGE:-HEAD^!}
if ! git rev-list "$range" >/dev/null 2>&1; then
    printf '范围无法解析（%s），退化为只查 HEAD\n' "$range"
    range="HEAD^!"
fi

pass=0 fail=0
while IFS= read -r sha; do
    [ -n "$sha" ] || continue
    short=$(git log -1 --format=%h "$sha")
    subject=$(git log -1 --format=%s "$sha")
    body=$(git log -1 --format=%b "$sha")
    if diagnostic=$(check_commit_message "$subject" "$body" 2>&1); then
        pass=$((pass + 1)); printf 'ok   %s %s\n' "$short" "$subject"
    else
        fail=$((fail + 1)); printf 'FAIL %s %s\n%s\n' "$short" "$subject" "$diagnostic"
    fi
done < <(git rev-list "$range")

printf '范围 %s：%d 条合规，%d 条不合规\n' "$range" "$pass" "$fail"

expect_commit() {
    local name=$1 expected=$2 subject=$3 body=$4
    local actual=fail
    check_commit_message "$subject" "$body" >/dev/null 2>&1 && actual=pass
    if [ "$actual" = "$expected" ]; then
        pass=$((pass + 1)); printf 'ok   %s\n' "$name"
    else
        fail=$((fail + 1)); printf 'FAIL %s\n' "$name"
    fi
}

expect_commit '正则接受合规样例' pass "feat(scripts): silence the gate" ''
expect_commit '正文会被拦下' fail "feat: keep one line" "body line"
expect_commit '空正文不受影响' pass "feat: keep one line" ''
expect_commit '正则拒绝不合规样例' fail "update stuff" ''
expect_commit '接受任意大小写与字符集的 scope' pass "feat(My Scope/@API): add thing" ''
expect_commit '接受带括号的 scope' pass "feat(foo(bar)): add thing" ''
scope=$(printf '范围%.0s' {1..25})
expect_commit '标题长度按字符计数' pass "feat($scope): add" ''
LC_ALL=C expect_commit '标题长度按字符计数（C locale）' pass "feat($scope): add" ''
expect_commit '接受符号开头的描述' pass "feat: [core] add thing" ''
expect_commit '拒绝描述中的非 ASCII 字符' fail "feat: add 功能" ''
for msg in "feat: Add x" "feat: Add X" "feat: AddX" "feat: ADD X" "feat:  Add x"; do
    expect_commit "拒绝大写描述：$msg" fail "$msg" ''
done
expect_commit '接受严格的发布版本标题' pass 'chore(release): 0.1.1' ''
expect_commit '拒绝发布版本标题中的额外描述' fail 'chore(release): restore 0.1.1' ''
expect_commit '拒绝不完整的发布版本' fail 'chore(release): 0.1' ''
expect_commit '拒绝带前导零的发布版本' fail 'chore(release): 01.1.1' ''

hook="$ROOT/.githooks/commit-msg"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
expect_status() {
    local name=$1 expected=$2 file=$3 actual=0
    bash "$hook" "$file" >"$tmp/output" 2>&1 || actual=$?
    if [ "$actual" -eq "$expected" ]; then
        pass=$((pass + 1)); printf 'ok: %s\n' "$name"
    else
        fail=$((fail + 1))
        printf 'FAIL: %s，期望退出码 %d，实际 %d\n%s\n' \
            "$name" "$expected" "$actual" "$(cat "$tmp/output")"
    fi
}

printf 'feat: add a valid message\n' >"$tmp/valid"
printf 'feat(core)!: drop the old interface\n' >"$tmp/breaking"
printf 'update stuff\n' >"$tmp/invalid"
printf 'feat: end with a period.\n' >"$tmp/period"
printf 'feat: keep one line\n\n正文\n' >"$tmp/body"
printf '# 注释\n\nfeat: ignore comments\n' >"$tmp/comments"
printf 'feat: %066d\n' 0 >"$tmp/length-72"
printf 'feat: %067d\n' 0 >"$tmp/length-73"
printf 'feat: Add x\n' >"$tmp/case"
printf 'feat(My Scope/@API): add thing\n' >"$tmp/scope"
printf 'feat: add API\n' >"$tmp/later-uppercase"

expect_status '接受普通标题' 0 "$tmp/valid"
expect_status '接受带范围与破坏性标记的标题' 0 "$tmp/breaking"
expect_status '拒绝不符合约定式提交的标题' 1 "$tmp/invalid"
expect_status '拒绝以句号结尾的标题' 1 "$tmp/period"
expect_status '拒绝正文' 1 "$tmp/body"
expect_status '忽略注释与空行' 0 "$tmp/comments"
expect_status '接受 72 字标题' 0 "$tmp/length-72"
expect_status '拒绝 73 字标题' 1 "$tmp/length-73"
expect_status '拒绝大写开头的描述' 1 "$tmp/case"
expect_status '接受任意大小写与字符集的 scope' 0 "$tmp/scope"
expect_status '接受描述后续的大写词' 0 "$tmp/later-uppercase"

printf '# summary pass=%d fail=%d\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
