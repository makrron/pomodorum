#!/usr/bin/env bash
# Installs pinned QA inspection binaries (cargo-deny, cargo-audit, cargo-llvm-cov,
# gitleaks, opengrep) into BIN_DIR (defaults to ~/.local/bin or CARGO_HOME/bin).
# Uses musl/static x86_64 Linux binaries so it works on Ubuntu, GitHub Actions,
# and Alpine Linux runners without compiling from source.
set -euo pipefail

CARGO_DENY_VERSION="${CARGO_DENY_VERSION:-0.22.3}"
CARGO_AUDIT_VERSION="${CARGO_AUDIT_VERSION:-0.23.0}"
CARGO_LLVM_COV_VERSION="${CARGO_LLVM_COV_VERSION:-0.9.4}"
GITLEAKS_VERSION="${GITLEAKS_VERSION:-8.30.1}"
OPENGREP_VERSION="${OPENGREP_VERSION:-2.2.0}"

BIN_DIR="${QA_BIN_DIR:-${CARGO_HOME:-$HOME/.cargo}/bin}"
mkdir -p "$BIN_DIR"

REQUESTED_TOOLS=()
WITH_LLVM_TOOLS=false

while [ "$#" -gt 0 ]; do
  case "$1" in
    --bin-dir)
      shift
      BIN_DIR="$1"
      mkdir -p "$BIN_DIR"
      ;;
    --with-llvm-tools)
      WITH_LLVM_TOOLS=true
      ;;
    cargo-deny|cargo-audit|cargo-llvm-cov|gitleaks|opengrep|all)
      REQUESTED_TOOLS+=("$1")
      ;;
    -h|--help)
      cat <<'EOF'
Usage: install-qa-tools.sh [--bin-dir DIR] [--with-llvm-tools] [all|cargo-deny|cargo-audit|cargo-llvm-cov|gitleaks|opengrep ...]
EOF
      exit 0
      ;;
    *)
      echo "Error: Unknown argument '$1'" >&2
      exit 1
      ;;
  esac
  shift
done

if [ "${#REQUESTED_TOOLS[@]}" -eq 0 ]; then
  REQUESTED_TOOLS=(all)
fi

want_tool() {
  local target="$1"
  for t in "${REQUESTED_TOOLS[@]}"; do
    if [ "$t" = "all" ] || [ "$t" = "$target" ]; then
      return 0
    fi
  done
  return 1
}

ARCH="$(uname -m)"
OS="$(uname -s)"
if [ "$OS" != "Linux" ] || [ "$ARCH" != "x86_64" ]; then
  echo "Error: install-qa-tools.sh currently supports Linux x86_64 (detected ${OS}/${ARCH})." >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

install_tar_binary() {
  local name="$1"
  local url="$2"
  local binary_name="$3"

  if [ -x "${BIN_DIR}/${binary_name}" ] || command -v "$binary_name" >/dev/null 2>&1; then
    echo "[install-qa-tools] ${binary_name} already available."
    return 0
  fi

  echo "[install-qa-tools] Downloading ${name}..."
  local archive="${TMP_DIR}/${name}.tar.gz"
  curl -fsSL "$url" -o "$archive"
  local extract_dir="${TMP_DIR}/${name}"
  mkdir -p "$extract_dir"
  tar -xzf "$archive" -C "$extract_dir"
  local found
  found="$(find "$extract_dir" -type f -name "$binary_name" | head -n 1)"
  if [ -z "$found" ]; then
    echo "Error: Binary '${binary_name}' not found inside ${url}" >&2
    exit 1
  fi
  install -m 0755 "$found" "${BIN_DIR}/${binary_name}"
  echo "[install-qa-tools] Installed ${BIN_DIR}/${binary_name}"
}

if want_tool cargo-deny; then
  install_tar_binary \
    "cargo-deny" \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/${CARGO_DENY_VERSION}/cargo-deny-${CARGO_DENY_VERSION}-x86_64-unknown-linux-musl.tar.gz" \
    "cargo-deny"
fi

if want_tool cargo-audit; then
  install_tar_binary \
    "cargo-audit" \
    "https://github.com/rustsec/rustsec/releases/download/cargo-audit/v${CARGO_AUDIT_VERSION}/cargo-audit-x86_64-unknown-linux-musl-v${CARGO_AUDIT_VERSION}.tgz" \
    "cargo-audit"
fi

if want_tool cargo-llvm-cov; then
  install_tar_binary \
    "cargo-llvm-cov" \
    "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v${CARGO_LLVM_COV_VERSION}/cargo-llvm-cov-x86_64-unknown-linux-musl.tar.gz" \
    "cargo-llvm-cov"
  if [ "$WITH_LLVM_TOOLS" = true ] && command -v rustup >/dev/null 2>&1; then
    rustup component add llvm-tools-preview
  fi
fi

if want_tool gitleaks; then
  install_tar_binary \
    "gitleaks" \
    "https://github.com/gitleaks/gitleaks/releases/download/v${GITLEAKS_VERSION}/gitleaks_${GITLEAKS_VERSION}_linux_x64.tar.gz" \
    "gitleaks"
fi

if want_tool opengrep; then
  if [ -x "${BIN_DIR}/opengrep" ] || command -v opengrep >/dev/null 2>&1; then
    echo "[install-qa-tools] opengrep already available."
  else
    echo "[install-qa-tools] Downloading opengrep v${OPENGREP_VERSION}..."
    curl -fsSL \
      "https://github.com/opengrep/opengrep/releases/download/v${OPENGREP_VERSION}/opengrep_linux_x86" \
      -o "${TMP_DIR}/opengrep"
    install -m 0755 "${TMP_DIR}/opengrep" "${BIN_DIR}/opengrep"
    echo "[install-qa-tools] Installed ${BIN_DIR}/opengrep"
  fi
fi
