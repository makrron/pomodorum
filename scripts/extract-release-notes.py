#!/usr/bin/env python3
"""Extrae la sección de notas de release de CHANGELOG.md para un tag SemVer dado."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path


def extract_section(changelog_text: str, tag: str) -> str | None:
    clean_ver = tag.strip()
    if clean_ver.startswith("public-"):
        clean_ver = clean_ver[len("public-") :]
    clean_ver = clean_ver.lstrip("vV")
    if not clean_ver:
        return None

    heading_re = re.compile(
        rf"^##\s+\[?v?{re.escape(clean_ver)}\]?(?:\s*[-—–]\s*.*)?\s*$"
    )
    lines = changelog_text.splitlines()
    start_idx: int | None = None
    for idx, line in enumerate(lines):
        if heading_re.match(line.strip()):
            start_idx = idx + 1
            break

    if start_idx is None:
        return None

    body_lines: list[str] = []
    for line in lines[start_idx:]:
        if line.startswith("## "):
            break
        body_lines.append(line)

    body = "\n".join(body_lines).strip()
    return body if body else None


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Extract release notes for a specific version from CHANGELOG.md"
    )
    parser.add_argument("--changelog", default="CHANGELOG.md", help="Path to CHANGELOG.md")
    parser.add_argument("--tag", required=True, help="Release tag (e.g. v0.4.4)")
    parser.add_argument("--output", default="", help="Optional output file path")
    args = parser.parse_args()

    changelog_path = Path(args.changelog)
    if not changelog_path.is_file():
        return 1

    section = extract_section(changelog_path.read_text(encoding="utf-8"), args.tag)
    if not section:
        return 1

    output_text = section + "\n"
    if args.output:
        Path(args.output).write_text(output_text, encoding="utf-8")
    else:
        sys.stdout.write(output_text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
