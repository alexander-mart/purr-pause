#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]] || [[ -z "${1:-}" ]]; then
  echo "usage: $0 PATH_TO_PURR_PAUSE_BINARY" >&2
  echo "Pass the path to an already-built purr-pause executable." >&2
  exit 1
fi

binary="$1"
if [[ ! -f "$binary" ]]; then
  echo "error: no such file: $binary" >&2
  exit 1
fi

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

mkdir -p "${HOME}/.local/bin"
mkdir -p "${HOME}/.local/share/applications"

install -m 755 "$binary" "${HOME}/.local/bin/purr-pause"
install -m 644 "${script_dir}/purr-pause.desktop" \
  "${HOME}/.local/share/applications/purr-pause.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${HOME}/.local/share/applications" || true
fi

echo "installed: ${HOME}/.local/bin/purr-pause"