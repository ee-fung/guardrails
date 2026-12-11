#!/usr/bin/env bash
set -u

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
manifest=${1:-$here/downstreams.txt}
if [ ! -f "$manifest" ]; then
    printf '清单不存在：%s\n' "$manifest" >&2
    exit 2
fi

total=0 pass=0 fail=0 skip=0

while IFS= read -r entry || [ -n "$entry" ]; do
    entry=${entry%$'\r'}
    [ -n "$entry" ] || continue
    case "$entry" in '#'*) continue ;; esac
    total=$((total + 1))
    case "$entry" in
        /*) repo=$entry ;;
        *) repo=$here/$entry ;;
    esac
    if [ ! -d "$repo" ]; then
        skip=$((skip + 1)); printf 'skip  %s（目录不存在）\n' "$entry"
        continue
    fi
    if out=$(bash "$here/install.sh" --force "$repo" 2>&1); then
        pass=$((pass + 1))
        printf 'ok    %s  %s\n' "$entry" "$(printf '%s\n' "$out" | tail -1)"
    else
        fail=$((fail + 1)); printf 'FAIL  %s\n' "$entry"
        detail=$(printf '%s\n' "$out" | grep -E '^(FAIL|!!|# total)' | head -10)
        printf '%s\n' "${detail:-$(printf '%s\n' "$out" | tail -1)}" | sed 's/^/        /'
    fi
done <"$manifest"

printf '\n下游 %d 个：成功 %d，失败 %d，跳过 %d\n' "$total" "$pass" "$fail" "$skip"
[ "$fail" -eq 0 ]
