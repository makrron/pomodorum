#!/usr/bin/env python3
"""Generate public HTTPS Tauri v2 updater manifest (latest.json) from signed release assets."""

from __future__ import annotations

import argparse
import datetime as dt
import glob
import json
import os


def read_sig(sig_path: str) -> str:
    with open(sig_path, "r", encoding="utf-8") as f:
        return f.read().strip()


def find_signed_pair(assets_dir: str, pattern: str) -> tuple[str, str] | None:
    for candidate in sorted(glob.glob(os.path.join(assets_dir, pattern))):
        if candidate.endswith(".sig"):
            continue
        sig_path = f"{candidate}.sig"
        if os.path.isfile(sig_path):
            return os.path.basename(candidate), read_sig(sig_path)
    return None


def build_platforms(assets_dir: str, base_url: str, tag: str) -> dict[str, dict[str, str]]:
    platforms: dict[str, dict[str, str]] = {}
    base = f"{base_url.rstrip('/')}/{tag}"

    linux_pair = find_signed_pair(assets_dir, "*.AppImage")
    if linux_pair:
        name, sig = linux_pair
        platforms["linux-x86_64"] = {"url": f"{base}/{name}", "signature": sig}

    win_pair = find_signed_pair(assets_dir, "*-setup.exe")
    if win_pair:
        name, sig = win_pair
        platforms["windows-x86_64"] = {"url": f"{base}/{name}", "signature": sig}

    mac_pair = find_signed_pair(assets_dir, "*.app.tar.gz")
    if mac_pair:
        name, sig = mac_pair
        entry = {"url": f"{base}/{name}", "signature": sig}
        platforms["darwin-aarch64"] = entry
        platforms["darwin-x86_64"] = entry

    return platforms


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True, help="Release tag (e.g. v0.3.1)")
    parser.add_argument("--assets-dir", required=True, help="Directory with release assets")
    parser.add_argument(
        "--base-url",
        required=True,
        help="Public HTTPS releases/download base URL (e.g. https://github.com/owner/repo/releases/download)",
    )
    args = parser.parse_args()

    if not args.base_url.startswith("https://"):
        raise SystemExit(f"Error: --base-url must start with https:// (got {args.base_url!r})")

    version = args.tag.lstrip("v")
    pub_date = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    notes = f"Pomodorum {args.tag}"

    platforms = build_platforms(args.assets_dir, args.base_url, args.tag)
    if not platforms:
        print(
            "[generate-updater-manifest] No signed updater artifacts (.sig) found; skipping latest.json generation."
        )
        return 0

    payload = {
        "version": version,
        "notes": notes,
        "pub_date": pub_date,
        "platforms": platforms,
    }
    out_path = os.path.join(args.assets_dir, "latest.json")
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(payload, f, indent=2)
        f.write("\n")

    print(
        f"[generate-updater-manifest] Wrote {out_path} with platforms: {', '.join(sorted(platforms))}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
