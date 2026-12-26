#!/usr/bin/env bash
count_subject_chars() {
    local count
    count=$(printf '%s' "$1" | LC_ALL=C tr -d '\200-\277' | LC_ALL=C wc -c)
    printf '%s' "${count// /}"
}

check_commit_message() {
    local subject=$1 body=$2
    local types='feat|fix|docs|style|refactor|perf|test|build|ci|revert|chore'
    local pattern="^($types)(\(.*\))?!?: ([ -~]*[^[:space:]][ -~]*)$"
    local max_length=72 length
    length=$(count_subject_chars "$subject")
    if [ "$length" -gt "$max_length" ]; then
        printf 'commit-msg: 标题 %d 字符，超过 %d\n' "$length" "$max_length" >&2
        return 1
    fi
    if [ -n "$body" ]; then
        printf 'commit-msg: 只写一行标题，不要正文与脚注（当前多了 %d 行）\n' \
            "$(printf '%s\n' "$body" | wc -l)" >&2
        printf '           破坏性变更用 !，例如 feat(scripts)!: drop the legacy flag\n' >&2
        return 1
    fi
    case "$subject" in
        *.) printf 'commit-msg: 标题不要以句号结尾：%s\n' "$subject" >&2; return 1 ;;
    esac
    local LC_ALL=C
    if [[ ! $subject =~ $pattern ]]; then
        cat >&2 <<EOF
commit-msg: 标题不符合约定式提交：$subject

期望：<type>(<scope>)!: <description>
类型：$(printf '%s' "$types" | tr '|' ' ')
描述：仅允许可打印 ASCII，且不能全为空白
示例：feat(scripts): silence the shell install gate with one property
EOF
        return 1
    fi
    local description=${BASH_REMATCH[3]}
    if [[ $subject == 'chore(release): '* &&
        ! $description =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
        printf 'commit-msg: 发布标题描述必须是 SemVer x.y.z，数字不能有前导零：%s\n' "$description" >&2
        return 1
    fi
    if [[ $description =~ ^[[:space:]]*[A-Z] ]]; then
        printf 'commit-msg: 描述不要用 sentence/start/Pascal/UPPER case：%s\n' "$description" >&2
        return 1
    fi
}
