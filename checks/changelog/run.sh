#!/usr/bin/env bash
set -u
export PYTHONDONTWRITEBYTECODE=1
ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$ROOT" || exit 1

pass=0 fail=0 skip=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

expect_changelog() {
    local name=$1 expected=$2 content=$3 actual=fail
    printf '%s\n' "$content" >"$tmp/CHANGELOG.md"
    python3 checks/changelog/validate.py "$tmp/CHANGELOG.md" >/dev/null 2>&1 && actual=pass
    if [ "$actual" = "$expected" ]; then
        pass=$((pass + 1)); printf 'ok: %s\n' "$name"
    else
        fail=$((fail + 1)); printf 'FAIL: %s (expected %s, got %s)\n' "$name" "$expected" "$actual"
    fi
}

valid='# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- next

## [1.0.0+build.2] - 2024-02-29

## [1.0.0+build.1] - 2024-02-28

## [1.0.0-rc.1] - 2024-02-27

### Fixed
- fix

## [1.0.0-beta.11] - 2024-02-26

## [1.0.0-beta.2] - 2024-02-25

## [0.9.0] - 2023-12-31'

expect_changelog 'valid changelog without links or tags' pass "$valid"
reverse=${valid/1.0.0+build.2/1.0.0+swap}
reverse=${reverse/1.0.0+build.1/1.0.0+build.2}
reverse=${reverse/1.0.0+swap/1.0.0+build.1}
expect_changelog 'build metadata does not affect precedence' pass "$reverse"
expect_changelog 'missing required H1' fail "${valid/\# Changelog/\# Other}"
expect_changelog 'duplicate H1' fail "${valid/\# Changelog/\# Changelog
# Changelog}"
expect_changelog 'duplicate Unreleased' fail "${valid/\### Added/## [Unreleased]

### Added}"
expect_changelog 'Unreleased must lead' fail '# Changelog

## [1.0.0] - 2024-01-01

## [Unreleased]'
expect_changelog 'missing Unreleased' fail '# Changelog

## [1.0.0] - 2024-01-01'
expect_changelog 'malformed release heading' fail "${valid/0.9.0/0.9}"
expect_changelog 'numeric prerelease identifiers reject leading zeroes' fail "${valid/1.0.0-rc.1/1.0.0-01}"
expect_changelog 'impossible ISO date' fail "${valid/2024-02-29/2023-02-29}"
expect_changelog 'duplicate version' fail "${valid/0.9.0/1.0.0-rc.1}"
expect_changelog 'releases must be newest first' fail "${valid/0.9.0/2.0.0}"
expect_changelog 'unknown category' fail "${valid/\### Added/\### Other}"
expect_changelog 'empty entry' fail "${valid/- next/- }"
expect_changelog 'category without an entry' fail "${valid/- next/No list entry.}"
expect_changelog 'missing standard preamble' fail '# Changelog

## [Unreleased]'
expect_changelog 'nonstandard preamble' fail "${valid/All notable changes to this project will be documented in this file./Old description.}"
expect_changelog 'extra content before first H2' fail '# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

补充说明。

## [Unreleased]'

if [ ! -f CHANGELOG.md ]; then
    skip=1
    printf 'skip: CHANGELOG.md is absent\n'
elif out=$(python3 checks/changelog/validate.py CHANGELOG.md 2>&1); then
    pass=$((pass + 1)); printf 'ok: CHANGELOG.md follows Keep a Changelog and SemVer\n'
else
    fail=$((fail + 1)); printf 'FAIL: CHANGELOG.md\n%s\n' "$out"
fi

printf '# summary pass=%d fail=%d skip=%d\n' "$pass" "$fail" "$skip"
[ "$fail" -eq 0 ]
