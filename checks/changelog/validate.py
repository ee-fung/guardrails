#!/usr/bin/env python3
import re
import sys
from datetime import date
from pathlib import Path

NUMBER = r"(?:0|[1-9][0-9]*)"
PRERELEASE_ID = rf"(?:{NUMBER}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
VERSION_BODY = (
    rf"(?P<major>{NUMBER})\.(?P<minor>{NUMBER})\.(?P<patch>{NUMBER})"
    rf"(?:-(?P<prerelease>{PRERELEASE_ID}(?:\.{PRERELEASE_ID})*))?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
)
VERSION_RE = re.compile(rf"^{VERSION_BODY}$")
RELEASE_RE = re.compile(
    rf"^## \[(?P<version>{VERSION_BODY})\] - "
    r"(?P<date>[0-9]{4}-[0-9]{2}-[0-9]{2})$"
)
CATEGORY_RE = re.compile(
    r"^### (?:Added|Changed|Deprecated|Removed|Fixed|Security)$"
)
PREAMBLE = (
    "All notable changes to this project will be documented in this file.",
    "The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), "
    "and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).",
)
H1_RE = re.compile(r"^#(?!#)")
H2_RE = re.compile(r"^##(?!#)")
H3_RE = re.compile(r"^###(?!#)")
ITEM_RE = re.compile(r"^\s*[-+*](?:\s+(.*))?$")


def compare_versions(left, right):
    a = VERSION_RE.fullmatch(left)
    b = VERSION_RE.fullmatch(right)
    for key in ("major", "minor", "patch"):
        av, bv = int(a[key]), int(b[key])
        if av != bv:
            return (av > bv) - (av < bv)

    a_pre, b_pre = a["prerelease"], b["prerelease"]
    if a_pre is None or b_pre is None:
        return (a_pre is None) - (b_pre is None)

    a_parts, b_parts = a_pre.split("."), b_pre.split(".")
    for av, bv in zip(a_parts, b_parts):
        if av == bv:
            continue
        a_numeric, b_numeric = av.isdigit(), bv.isdigit()
        if a_numeric != b_numeric:
            return -1 if a_numeric else 1
        if a_numeric:
            return (int(av) > int(bv)) - (int(av) < int(bv))
        return (av > bv) - (av < bv)
    return (len(a_parts) > len(b_parts)) - (len(a_parts) < len(b_parts))


def validate(text):
    errors = []
    lines = text.splitlines()
    h1s = []
    h2s = []
    unreleased = []
    releases = []
    categories = []
    current_category = None
    seen_versions = {}

    for number, line in enumerate(lines, 1):
        if H1_RE.match(line):
            h1s.append(number)
            current_category = None
        elif H2_RE.match(line):
            h2s.append((number, line))
            current_category = None
            if line == "## [Unreleased]":
                unreleased.append(number)
                continue
            match = RELEASE_RE.fullmatch(line)
            if not match:
                errors.append(f"{number}: invalid release heading: {line}")
                continue
            version = match["version"]
            if version in seen_versions:
                errors.append(
                    f"{number}: duplicate version {version} "
                    f"(first at line {seen_versions[version]})"
                )
            seen_versions[version] = number
            try:
                date.fromisoformat(match["date"])
            except ValueError:
                errors.append(f"{number}: invalid ISO date: {match['date']}")
            releases.append((number, version))
        elif H3_RE.match(line):
            if not CATEGORY_RE.fullmatch(line):
                errors.append(f"{number}: invalid category: {line}")
                current_category = None
            else:
                current_category = [number, False]
                categories.append(current_category)
        elif current_category is not None:
            item = ITEM_RE.fullmatch(line)
            if item:
                if item.group(1) and item.group(1).strip():
                    current_category[1] = True
                else:
                    errors.append(f"{number}: empty changelog entry")

    if len(h1s) != 1 or lines[h1s[0] - 1] != "# Changelog":
        errors.append("expected exactly one H1: # Changelog")
    if len(unreleased) != 1:
        errors.append("expected exactly one H2: ## [Unreleased]")
    if not h2s or h2s[0][1] != "## [Unreleased]":
        errors.append("## [Unreleased] must be the first H2 section")
    if len(h1s) == 1 and h2s:
        preamble = tuple(
            line.strip()
            for line in lines[h1s[0]:h2s[0][0] - 1]
            if line.strip()
        )
        if preamble != PREAMBLE:
            errors.append("changelog preamble below H1 does not match the standard text")

    for (previous_line, previous), (number, version) in zip(releases, releases[1:]):
        if compare_versions(previous, version) < 0:
            errors.append(
                f"{number}: {version} is newer than {previous} "
                f"at line {previous_line}; releases must be newest first"
            )
    for number, has_entry in categories:
        if not has_entry:
            errors.append(f"{number}: category has no nonempty entries")
    return errors


def main():
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} CHANGELOG.md", file=sys.stderr)
        return 2
    path = Path(sys.argv[1])
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as exc:
        print(f"{path}: {exc}", file=sys.stderr)
        return 1
    errors = validate(text)
    for error in errors:
        print(f"{path}:{error}", file=sys.stderr)
    return bool(errors)


if __name__ == "__main__":
    sys.exit(main())
