#!/usr/bin/env bash
set -u

ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)

audit() {
    local repo=$1 path failed=0
    while IFS= read -r -d '' path; do
        case "${path,,}" in
            readme.*|agents.md|changelog.md|.env.example|*/.env.example) ;;
            *.md|*.markdown|*.rst|*.adoc|docs/*|doc/*|changelog*|contributing*|history*|todo*|notes*)
                printf 'FAIL: 非必要文档 %s\n' "$path"; failed=1 ;;
            *.log|*.log.*|logs/*|*/logs/*)
                printf 'FAIL: 日志 %s\n' "$path"; failed=1 ;;
            build/*|dist/*|out/*|target/*|coverage/*|node_modules/*|*/build/*|*/dist/*|*/out/*|*/target/*|*/coverage/*|*/node_modules/*|.next/*|.nuxt/*|.cache/*|.pytest_cache/*|.mypy_cache/*|.ruff_cache/*|__pycache__/*|*/.next/*|*/.nuxt/*|*/.cache/*|*/.pytest_cache/*|*/.mypy_cache/*|*/.ruff_cache/*|*/__pycache__/*|*.pyc|*.apk|*.jar|*.class|*.dex|*.keystore|*.o|*.a|*.so|*.dylib|*.dll|*.exe)
                printf 'FAIL: 构建产物或依赖目录 %s\n' "$path"; failed=1 ;;
            *.tmp|*.temp|*.bak|*.orig|*.rej|*.swp|*.swo|*~|.ds_store|thumbs.db|*/.ds_store|*/thumbs.db|.env|.env.*|*/.env|*/.env.*|tmp/*|temp/*|*/tmp/*|*/temp/*)
                printf 'FAIL: 临时文件或本地配置 %s\n' "$path"; failed=1 ;;
            tools/*|scripts/*|hack/*|scratch/*|sandbox/*|experiment/*|experiments/*|prototype/*|prototypes/*|work/*|*/tools/*|*/scripts/*|*/hack/*|*/scratch/*|*/sandbox/*|*/experiment/*|*/experiments/*|*/prototype/*|*/prototypes/*|*/work/*|.idea/*|.vscode/*|*/.idea/*|*/.vscode/*)
                printf 'FAIL: 非产品工具或编辑器配置 %s\n' "$path"; failed=1 ;;
        esac
    done < <(git -C "$repo" ls-files -z)
    return "$failed"
}

pass=0 fail=0
if audit "$ROOT"; then
    pass=$((pass + 1)); printf 'ok: 已跟踪文件通过仓库卫生检查\n'
else
    fail=$((fail + 1))
fi

pycache=$(find "$ROOT" -path "$ROOT/.git" -prune -o \( -type d -name __pycache__ -o -type f -name '*.pyc' \) -print -quit)
if [ -n "$pycache" ]; then
    fail=$((fail + 1)); printf 'FAIL: Python 字节码缓存 %s\n' "${pycache#"$ROOT"/}"
else
    pass=$((pass + 1)); printf 'ok: 没有 Python 字节码缓存\n'
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fixture="$tmp/fixture"
git init -q "$fixture"
mkdir -p "$fixture/src"
printf 'ok\n' >"$fixture/README.md"
printf 'ok\n' >"$fixture/AGENTS.md"
printf 'ok\n' >"$fixture/CHANGELOG.md"
printf 'ok\n' >"$fixture/src/product.sh"
printf 'ok\n' >"$fixture/.env.example"
mkdir -p "$fixture/sub"
printf 'ok\n' >"$fixture/sub/.env.example"
git -C "$fixture" add .
if audit "$fixture"; then
    pass=$((pass + 1)); printf 'ok: 产品源码与必要文档通过\n'
else
    fail=$((fail + 1)); printf 'FAIL: 产品源码或必要文档被误判\n'
fi

bad_paths=(
    docs/design.md HISTORY.md docs/CHANGELOG.md debug.log build/app.js dist/app.zip
    cache.tmp .env .idea/workspace.xml tools/debug.sh scratch/demo.sh
    src/__pycache__/app.pyc config/.env web/dist/app.js
    web/node_modules/pkg/index.js src/tools/debug.sh
)
for path in "${bad_paths[@]}"; do
    git -C "$fixture" rm -rq --cached .
    mkdir -p "$fixture/$(dirname "$path")"
    printf 'bad\n' >"$fixture/$path"
    git -C "$fixture" add "$path"
    if output=$(audit "$fixture" 2>&1); then
        fail=$((fail + 1)); printf 'FAIL: 未拦截 %s\n' "$path"
    elif grep -Fq "$path" <<<"$output"; then
        pass=$((pass + 1)); printf 'ok: 拦截 %s\n' "$path"
    else
        fail=$((fail + 1)); printf 'FAIL: 未报告 %s\n' "$path"
    fi
done

printf '# summary pass=%d fail=%d\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
