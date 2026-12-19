#!/usr/bin/env python3
"""Package or stage apps/pomodorum-extension for release and AMO signing."""

from __future__ import annotations

import argparse
import json
import os
import shutil
import zipfile


def collect_extension_files(ext_dir: str) -> list[tuple[str, str]]:
    files: list[tuple[str, str]] = []
    for root, _, names in os.walk(ext_dir):
        for name in sorted(names):
            if name == "README.md" or name.endswith(".d.ts"):
                continue
            full_path = os.path.join(root, name)
            rel_path = os.path.relpath(full_path, ext_dir)
            files.append((full_path, rel_path))
    return sorted(files)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "out_dir",
        nargs="?",
        default="release-out",
        help="Output directory for .zip/.xpi bundles",
    )
    parser.add_argument(
        "--stage-dir",
        help="Copy clean extension files into this directory instead of creating archives",
    )
    args = parser.parse_args()

    ext_dir = os.path.join("apps", "pomodorum-extension")
    manifest_path = os.path.join(ext_dir, "manifest.json")
    with open(manifest_path, "r", encoding="utf-8") as f:
        version = json.load(f)["version"]

    files = collect_extension_files(ext_dir)

    if args.stage_dir:
        os.makedirs(args.stage_dir, exist_ok=True)
        for full_path, rel_path in files:
            dest = os.path.join(args.stage_dir, rel_path)
            os.makedirs(os.path.dirname(dest), exist_ok=True)
            shutil.copy2(full_path, dest)
        print(f"Staged {len(files)} files in {args.stage_dir} (version {version})")
        return 0

    os.makedirs(args.out_dir, exist_ok=True)
    for ext in ("zip", "xpi"):
        out_path = os.path.join(args.out_dir, f"pomodorum-extension-v{version}.{ext}")
        with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            for full_path, rel_path in files:
                zf.write(full_path, rel_path)
        print(f"Packaged {out_path} ({len(files)} files)")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
