#!/usr/bin/env bash
set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)
force=0
if [ "${1:-}" = "--force" ]; then force=1; shift; fi
repo=${1:?用法: install.sh [--force] <仓库路径>}
if [ $# -gt 1 ]; then
    echo "多余参数：${*:2}（--force 要写在仓库路径前面）" >&2
    exit 2
fi
repo=$(cd "$repo" 2>/dev/null && pwd) || { echo "目录不存在：$1" >&2; exit 1; }

git -C "$repo" rev-parse --git-dir >/dev/null 2>&1 || { echo "不是 git 仓库：$repo" >&2; exit 1; }

copied=0 skipped=0 copy_failed=0
managed=()
install_file() {
    local rel=$1 src="$here/$1" dst="$repo/$1"
    if [ -e "$dst" ] && [ "$force" -eq 0 ]; then
        skipped=$((skipped + 1)); printf 'skip  %s（已存在）\n' "$rel"
        return 0
    fi
    if ! mkdir -p "$(dirname "$dst")" || ! cp "$src" "$dst"; then
        copy_failed=$((copy_failed + 1)); printf 'FAIL  %s（复制失败）\n' "$rel" >&2
        return 1
    fi
    managed+=("$rel")
    copied=$((copied + 1)); printf 'copy  %s\n' "$rel"
}

while IFS= read -r src; do
    install_file "${src#"$here"/}"
done < <({
    find "$here/checks" \( -path "$here/checks/install" -o -path "$here/checks/hygiene" -o -name __pycache__ \) \
        -prune -o -type f -print
    find "$here/.githooks" -type f
} | sort)

install_file "AGENTS.md" || true
install_file ".markdownlint.json" || true

exclude=$(git -C "$repo" rev-parse --git-path info/exclude)
case "$exclude" in /*) ;; *) exclude="$repo/$exclude" ;; esac
mkdir -p "$(dirname "$exclude")"
[ -e "$exclude" ] || : > "$exclude"
if [ -s "$exclude" ] && [ "$(tail -c 1 "$exclude" | wc -l)" -eq 0 ]; then
    printf '\n' >> "$exclude"
fi
if [ "${#managed[@]}" -gt 0 ]; then
    for rel in "${managed[@]}"; do
        grep -Fxq "$rel" "$exclude" || printf '%s\n' "$rel" >> "$exclude"
    done
    git -C "$repo" rm --cached -q --ignore-unmatch -- "${managed[@]}"
fi

[ ! -d "$repo/checks" ] || find "$repo/checks" -type f -name '*.sh' -exec chmod +x {} +
[ ! -d "$repo/.githooks" ] || chmod +x "$repo/.githooks/"*
git -C "$repo" config core.hooksPath .githooks
printf 'hook  core.hooksPath=.githooks\n'
printf 'ignore  .git/info/exclude（%d 个路径，不随仓库提交）\n' "${#managed[@]}"
printf 'copy  %d 个文件，skip %d 个\n\n' "$copied" "$skipped"

out=$(cd "$repo" && bash checks/run.sh 2>&1)
rc=$?
printf '%s\n' "$out" | grep -E '^(FAIL|!!|# total)' | head -20
printf '\n%s\n' "$(printf '%s\n' "$out" | tail -1)"
[ "$copy_failed" -eq 0 ] || rc=1
exit "$rc"
