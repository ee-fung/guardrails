#!/usr/bin/env bash
set -u
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)

check_release_tag() {
    local repo=$1 tag=$2 version subject
    if [[ ! $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
        printf '标签必须是 vX.Y.Z，数字不能有前导零：%s\n' "$tag" >&2
        return 1
    fi
    version=${tag#v}
    if ! subject=$(git -C "$repo" log -1 --format=%s "$tag^{commit}" 2>/dev/null); then
        printf '标签未指向提交：%s\n' "$tag" >&2
        return 1
    fi
    if [ "$subject" != "chore(release): $version" ]; then
        printf '标签 %s 的提交标题必须是 chore(release): %s，实际为：%s\n' \
            "$tag" "$version" "$subject" >&2
        return 1
    fi
}

pass=0 fail=0 skip=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
git init -q "$tmp/repo"
git -C "$tmp/repo" config user.name 'Guardrail Test'
git -C "$tmp/repo" config user.email 'guardrail@example.com'
git -C "$tmp/repo" commit -q --allow-empty -m 'chore(release): 0.1.0'
git -C "$tmp/repo" tag v0.1.0
git -C "$tmp/repo" tag v0.1
git -C "$tmp/repo" tag v01.0.0
git -C "$tmp/repo" tag v0.2.0
git -C "$tmp/repo" commit -q --allow-empty -m 'chore(release): restore 0.3.0'
git -C "$tmp/repo" tag v0.3.0

expect_tag() {
    local name=$1 expected=$2 tag=$3 actual=fail
    check_release_tag "$tmp/repo" "$tag" >/dev/null 2>&1 && actual=pass
    if [ "$actual" = "$expected" ]; then
        pass=$((pass + 1)); printf 'ok: %s\n' "$name"
    else
        fail=$((fail + 1)); printf 'FAIL: %s\n' "$name"
    fi
}

expect_tag '接受版本与提交标题一致的标签' pass v0.1.0
expect_tag '拒绝不完整的版本标签' fail v0.1
expect_tag '拒绝带前导零的版本标签' fail v01.0.0
expect_tag '拒绝标签与提交版本不一致' fail v0.2.0
expect_tag '拒绝非发布提交标题' fail v0.3.0

found=0
while IFS= read -r tag; do
    [ -n "$tag" ] || continue
    found=1
    if diagnostic=$(check_release_tag "$ROOT" "$tag" 2>&1); then
        pass=$((pass + 1)); printf 'ok: %s\n' "$tag"
    else
        fail=$((fail + 1)); printf 'FAIL: %s\n%s\n' "$tag" "$diagnostic"
    fi
done < <(git -C "$ROOT" tag --list 'v*')
if [ "$found" -eq 0 ]; then
    skip=1
    printf 'skip: 没有本地 v* 标签\n'
fi

printf '# summary pass=%d fail=%d skip=%d\n' "$pass" "$fail" "$skip"
[ "$fail" -eq 0 ]
