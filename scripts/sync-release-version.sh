#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="${REPO_ROOT:-.}"
JSON_TOOL="${JSON_TOOL:-auto}"
SEMVER_REGEX='^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$'

CHECK_MODE=false
SYNC_LOCKFILES=false
RAW_TAG=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --check)
      CHECK_MODE=true
      ;;
    --sync-lockfiles)
      SYNC_LOCKFILES=true
      ;;
    -h|--help)
      cat <<'EOF'
Usage:
  sync-release-version.sh --check
  sync-release-version.sh [TAG] [--sync-lockfiles]
EOF
      exit 0
      ;;
    -*)
      echo "Error: Unknown option '$1'." >&2
      exit 1
      ;;
    *)
      if [ -n "$RAW_TAG" ]; then
        echo "Error: Unexpected extra argument '$1'." >&2
        exit 1
      fi
      RAW_TAG="$1"
      ;;
  esac
  shift
done

resolve_json_tool() {
  if [ "$JSON_TOOL" = "auto" ]; then
    for candidate in jq node python3; do
      if command -v "$candidate" >/dev/null 2>&1; then
        JSON_TOOL="$candidate"
        return 0
      fi
    done
    echo "Error: One of 'jq', 'node', or 'python3' is required to inspect and update JSON manifests." >&2
    exit 1
  fi

  case "$JSON_TOOL" in
    jq|node|python3)
      if ! command -v "$JSON_TOOL" >/dev/null 2>&1; then
        echo "Error: Requested JSON_TOOL='${JSON_TOOL}' is not installed or not in PATH." >&2
        exit 1
      fi
      ;;
    *)
      echo "Error: Unsupported JSON_TOOL='${JSON_TOOL}' (expected auto, jq, node, or python3)." >&2
      exit 1
      ;;
  esac
}

resolve_json_tool

TAURI_CONF="${REPO_ROOT%/}/apps/pomodorum-client/src-tauri/tauri.conf.json"
PACKAGE_JSON="${REPO_ROOT%/}/apps/pomodorum-client/package.json"
PACKAGE_LOCK="${REPO_ROOT%/}/apps/pomodorum-client/package-lock.json"
TAURI_CARGO="${REPO_ROOT%/}/apps/pomodorum-client/src-tauri/Cargo.toml"
ROOT_CARGO="${REPO_ROOT%/}/Cargo.toml"
ROOT_LOCK="${REPO_ROOT%/}/Cargo.lock"
TAURI_LOCK="${REPO_ROOT%/}/apps/pomodorum-client/src-tauri/Cargo.lock"
EXTENSION_MANIFEST="${REPO_ROOT%/}/apps/pomodorum-extension/manifest.json"

read_toml_section_version() {
  local file="$1"
  local section="$2"

  if [ ! -f "$file" ]; then
    return 1
  fi

  awk -v target_sec="$section" '
    BEGIN { in_sec = 0; found = "" }
    {
      trimmed = $0
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", trimmed)
      if (trimmed ~ /^\[.*\]$/) {
        in_sec = (trimmed == target_sec) ? 1 : 0
        next
      }
      if (in_sec && found == "" && $0 ~ /^[[:space:]]*version[[:space:]]*=[[:space:]]*"[^"]*"/) {
        line = $0
        sub(/^[^"]*"/, "", line)
        sub(/".*$/, "", line)
        found = line
      }
    }
    END {
      if (found == "") {
        exit 2
      }
      print found
    }
  ' "$file"
}

read_json_version() {
  local file="$1"
  local mode="$2"

  if [ ! -f "$file" ]; then
    return 1
  fi

  case "$JSON_TOOL" in
    jq)
      if [ "$mode" = "lock_root" ]; then
        jq -er '.packages[""].version // empty' "$file" 2>/dev/null
      else
        jq -er '.version // empty' "$file" 2>/dev/null
      fi
      ;;
    node)
      node -e '
        const fs = require("fs");
        const data = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
        const val = process.argv[2] === "lock_root"
          ? (data.packages && data.packages[""] && data.packages[""].version)
          : data.version;
        if (typeof val !== "string" || !val) process.exit(1);
        process.stdout.write(val + "\n");
      ' "$file" "$mode" 2>/dev/null
      ;;
    python3)
      python3 -c '
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    data = json.load(f)
val = data.get("packages", {}).get("", {}).get("version") if sys.argv[2] == "lock_root" else data.get("version")
if not isinstance(val, str) or not val:
    sys.exit(1)
print(val)
' "$file" "$mode" 2>/dev/null
      ;;
  esac
}

read_cargo_lock_mismatches() {
  local file="$1"
  local expected="$2"

  awk -v expected="$expected" '
    BEGIN { in_pkg = 0; is_local = 0; pkg_name = ""; count = 0; mismatches = 0 }
    {
      if ($0 == "[[package]]") {
        in_pkg = 1; is_local = 0; pkg_name = ""; next
      }
      if (in_pkg && $0 ~ /^name = "pomodorum-[^"]*"$/) {
        is_local = 1
        pkg_name = $0
        sub(/^name = "/, "", pkg_name)
        sub(/"$/, "", pkg_name)
        next
      }
      if (in_pkg && is_local && $0 ~ /^version = "[^"]*"$/) {
        ver = $0
        sub(/^version = "/, "", ver)
        sub(/"$/, "", ver)
        count++
        if (ver != expected) {
          printf "  - %s (%s) => %s\n", FILENAME, pkg_name, ver > "/dev/stderr"
          mismatches++
        }
        is_local = 0
        next
      }
    }
    END {
      if (count < 1) {
        printf "  - %s => no pomodorum-* packages found\n", FILENAME > "/dev/stderr"
        exit 2
      }
      if (mismatches > 0) {
        exit 1
      }
    }
  ' "$file"
}

check_versions() {
  local v_root_cargo v_tauri_cargo v_tauri_conf v_pkg_json v_pkg_lock v_pkg_lock_root
  local failed=0

  v_root_cargo="$(read_toml_section_version "$ROOT_CARGO" '[workspace.package]' || echo "<missing>")"
  v_tauri_cargo="$(read_toml_section_version "$TAURI_CARGO" '[package]' || echo "<missing>")"
  v_tauri_conf="$(read_json_version "$TAURI_CONF" root || echo "<missing>")"
  v_pkg_json="$(read_json_version "$PACKAGE_JSON" root || echo "<missing>")"

  if [ -f "$PACKAGE_LOCK" ]; then
    v_pkg_lock="$(read_json_version "$PACKAGE_LOCK" root || echo "<missing>")"
    v_pkg_lock_root="$(read_json_version "$PACKAGE_LOCK" lock_root || echo "<missing>")"
  else
    v_pkg_lock=""
    v_pkg_lock_root=""
  fi

  local entries=(
    "${ROOT_CARGO} ([workspace.package]):${v_root_cargo}"
    "${TAURI_CARGO} ([package]):${v_tauri_cargo}"
    "${TAURI_CONF} (.version):${v_tauri_conf}"
    "${PACKAGE_JSON} (.version):${v_pkg_json}"
  )

  if [ -f "$PACKAGE_LOCK" ]; then
    entries+=(
      "${PACKAGE_LOCK} (.version):${v_pkg_lock}"
      "${PACKAGE_LOCK} (.packages[\"\"].version):${v_pkg_lock_root}"
    )
  fi

  local expected="$v_root_cargo"
  if [ -f "$EXTENSION_MANIFEST" ]; then
    local v_ext
    v_ext="$(read_json_version "$EXTENSION_MANIFEST" root || echo "<missing>")"
    entries+=("${EXTENSION_MANIFEST} (.version):${v_ext}:${expected%%-*}")
  fi

  for entry in "${entries[@]}"; do
    local label="${entry%%:*}"
    local rest="${entry#*:}"
    local val expected_for_entry
    if [[ "$rest" == *:* ]]; then
      val="${rest%%:*}"
      expected_for_entry="${rest#*:}"
    else
      val="$rest"
      expected_for_entry="$expected"
    fi
    if [[ ! "$val" =~ $SEMVER_REGEX ]]; then
      echo "Error: Invalid or missing SemVer in ${label}: '${val}'." >&2
      failed=1
    elif [ "$val" != "$expected_for_entry" ]; then
      failed=1
    fi
  done

  if [ "$failed" -ne 0 ]; then
    echo "Error: Manifest versions are missing, invalid, or out of sync:" >&2
    for entry in "${entries[@]}"; do
      local label="${entry%%:*}"
      local val="${entry#*:}"
      echo "  - ${label} => ${val}" >&2
    done
    exit 1
  fi

  local lock_failed=0
  for lockfile in "$ROOT_LOCK" "$TAURI_LOCK"; do
    if [ -f "$lockfile" ]; then
      if ! read_cargo_lock_mismatches "$lockfile" "$expected"; then
        lock_failed=1
      fi
    fi
  done

  if [ "$lock_failed" -ne 0 ]; then
    echo "Error: Cargo.lock workspace package versions do not match '${expected}'." >&2
    exit 1
  fi

  echo "[sync-release-version] OK: all manifests and lockfiles are synchronized at '${expected}' (json=${JSON_TOOL})."
}

update_json_version() {
  local file="$1"
  local mode="$2"
  local target_ver="${3:-$SEMVER}"
  local tmp_file
  local status=0

  if [ ! -f "$file" ]; then
    echo "Error: Missing JSON manifest: ${file}" >&2
    exit 1
  fi

  tmp_file="$(mktemp "${file}.XXXXXX")"
  case "$JSON_TOOL" in
    jq)
      local jq_filter='.version = $ver'
      if [ "$mode" = "lock" ]; then
        jq_filter='.version = $ver | if (.packages | type == "object") and (.packages[""] | type == "object") then .packages[""].version = $ver else . end'
      fi
      jq --arg ver "$target_ver" "$jq_filter" "$file" > "$tmp_file" || status=$?
      ;;
    node)
      node -e '
        const fs = require("fs");
        const data = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
        const mode = process.argv[2];
        const ver = process.argv[3];
        data.version = ver;
        if (mode === "lock" && data.packages && typeof data.packages === "object" && data.packages[""] && typeof data.packages[""] === "object") {
          data.packages[""].version = ver;
        }
        process.stdout.write(JSON.stringify(data, null, 2) + "\n");
      ' "$file" "$mode" "$target_ver" > "$tmp_file" || status=$?
      ;;
    python3)
      python3 -c '
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    data = json.load(f)
mode, ver = sys.argv[2], sys.argv[3]
data["version"] = ver
if mode == "lock" and isinstance(data.get("packages"), dict) and isinstance(data["packages"].get(""), dict):
    data["packages"][""]["version"] = ver
print(json.dumps(data, indent=2, ensure_ascii=False))
' "$file" "$mode" "$target_ver" > "$tmp_file" || status=$?
      ;;
  esac

  if [ "$status" -ne 0 ]; then
    rm -f "$tmp_file"
    echo "Error: Failed to update JSON version in ${file} using ${JSON_TOOL}" >&2
    exit 1
  fi
  mv "$tmp_file" "$file"
}

update_toml_section_version() {
  local file="$1"
  local section="$2"
  local tmp_file
  local status=0

  if [ ! -f "$file" ]; then
    echo "Error: Missing TOML manifest: ${file}" >&2
    exit 1
  fi

  tmp_file="$(mktemp "${file}.XXXXXX")"
  awk -v target_sec="$section" -v ver="$SEMVER" '
    BEGIN { in_sec = 0; replaced = 0 }
    {
      trimmed = $0
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", trimmed)
      if (trimmed ~ /^\[.*\]$/) {
        in_sec = (trimmed == target_sec) ? 1 : 0
        print
        next
      }
      if (in_sec && !replaced && $0 ~ /^[[:space:]]*version[[:space:]]*=[[:space:]]*"[^"]*"/) {
        print "version = \"" ver "\""
        replaced = 1
        next
      }
      print
    }
    END {
      if (replaced != 1) {
        exit 2
      }
    }
  ' "$file" > "$tmp_file" || status=$?

  if [ "$status" -ne 0 ]; then
    rm -f "$tmp_file"
    echo "Error: Expected exactly 1 version field in section ${section} of ${file} (awk exit ${status})." >&2
    exit 1
  fi

  mv "$tmp_file" "$file"
}

update_cargo_lock_versions() {
  local file="$1"
  local tmp_file
  local status=0

  if [ ! -f "$file" ]; then
    return 0
  fi

  tmp_file="$(mktemp "${file}.XXXXXX")"
  awk -v ver="$SEMVER" '
    BEGIN { in_pkg = 0; is_local = 0; count = 0 }
    {
      if ($0 == "[[package]]") {
        in_pkg = 1; is_local = 0; print; next
      }
      if (in_pkg && $0 ~ /^name = "pomodorum-[^"]*"$/) {
        is_local = 1; print; next
      }
      if (in_pkg && is_local && $0 ~ /^version = "[^"]*"$/) {
        print "version = \"" ver "\""
        is_local = 0; count++; next
      }
      print
    }
    END { if (count < 1) exit 2 }
  ' "$file" > "$tmp_file" || status=$?

  if [ "$status" -ne 0 ]; then
    rm -f "$tmp_file"
    echo "Error: Failed to update local pomodorum-* versions in ${file} (awk exit ${status})." >&2
    exit 1
  fi

  mv "$tmp_file" "$file"
}

if [ "$CHECK_MODE" = true ]; then
  if [ -n "$RAW_TAG" ] || [ "$SYNC_LOCKFILES" = true ]; then
    echo "Error: --check cannot be combined with a tag or --sync-lockfiles." >&2
    exit 1
  fi
  check_versions
  exit 0
fi

if [ -z "$RAW_TAG" ]; then
  RAW_TAG="${RELEASE_TAG:-}"
fi

if [ -z "$RAW_TAG" ]; then
  echo "[sync-release-version] No release tag provided; keeping repository manifest versions untouched."
  exit 0
fi

SEMVER="${RAW_TAG#v}"

if [[ ! "$SEMVER" =~ $SEMVER_REGEX ]]; then
  echo "Error: Invalid release version '${RAW_TAG}' (normalized '${SEMVER}'). Expected SemVer without '+' build metadata or extra '-' in prerelease (e.g. v0.1.1 or v0.1.1-alpha.1)." >&2
  exit 1
fi

if [[ "$SEMVER" =~ ^0\.1\.0- ]]; then
  echo "::warning::Version '${SEMVER}' maps to '0.1.0~...' in RPM/DEB, which sorts LOWER than '0.1.0-1' already published in v0.1.0-alpha.1..5. Tag 'v0.1.1' or higher so package managers offer an upgrade."
fi

update_json_version "$TAURI_CONF" root "$SEMVER"
update_json_version "$PACKAGE_JSON" root "$SEMVER"

if [ -f "$PACKAGE_LOCK" ]; then
  update_json_version "$PACKAGE_LOCK" lock "$SEMVER"
fi

if [ -f "$EXTENSION_MANIFEST" ]; then
  update_json_version "$EXTENSION_MANIFEST" root "${SEMVER%%-*}"
fi

update_toml_section_version "$TAURI_CARGO" '[package]'
update_toml_section_version "$ROOT_CARGO" '[workspace.package]'

update_cargo_lock_versions "$ROOT_LOCK"
update_cargo_lock_versions "$TAURI_LOCK"

echo "[sync-release-version] Applied version '${SEMVER}' (from tag '${RAW_TAG}', json=${JSON_TOOL}) to:"
echo "  - ${TAURI_CONF}"
echo "  - ${PACKAGE_JSON}"
if [ -f "$PACKAGE_LOCK" ]; then
  echo "  - ${PACKAGE_LOCK}"
fi
if [ -f "$EXTENSION_MANIFEST" ]; then
  echo "  - ${EXTENSION_MANIFEST}"
fi
echo "  - ${TAURI_CARGO} ([package])"
echo "  - ${ROOT_CARGO} ([workspace.package])"
if [ -f "$ROOT_LOCK" ]; then
  echo "  - ${ROOT_LOCK} (pomodorum-*)"
fi
if [ -f "$TAURI_LOCK" ]; then
  echo "  - ${TAURI_LOCK} (pomodorum-*)"
fi
