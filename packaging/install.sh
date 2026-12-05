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
root="$(cd "${script_dir}/.." && pwd)"
version="$(grep -E '^version\s*=' "${root}/Cargo.toml" | head -1 | sed -E 's/.*"([^"]+)".*/\1/')"

bin_dest="${HOME}/.local/bin/purr-pause"
icon_dir="${HOME}/.local/share/icons/hicolor/256x256/apps"
icon_dest="${icon_dir}/purr-pause.png"
desk_dest="${HOME}/.local/share/applications/purr-pause.desktop"

mkdir -p "${HOME}/.local/bin"
mkdir -p "${HOME}/.local/share/applications"
mkdir -p "${icon_dir}"
mkdir -p "${HOME}/.local/share/icons/hicolor/48x48/apps"

install -m 755 "$binary" "${bin_dest}"
install -m 644 "${script_dir}/purr-pause.png" "${icon_dest}"
install -m 644 "${script_dir}/purr-pause-48.png" \
  "${HOME}/.local/share/icons/hicolor/48x48/apps/purr-pause.png"
sed -e "s|@VERSION@|${version}|" \
  -e "s|@EXEC@|${bin_dest}|" \
  "${script_dir}/purr-pause.desktop" > "${desk_dest}"
chmod 644 "${desk_dest}"

plank_root="${HOME}/.config/plank"
plank_found=0
if [[ -d "${plank_root}" ]]; then
  while IFS= read -r -d '' item; do
    base="$(basename "${item}")"
    if [[ "${base}" != *purr-pause* ]] && ! grep -q 'purr-pause' "${item}"; then
      continue
    fi
    plank_found=1
    if grep -q '^Launcher=' "${item}"; then
      sed -i "s|^Launcher=.*|Launcher=file://${desk_dest}|" "${item}"
    else
      printf 'Launcher=file://%s\n' "${desk_dest}" >> "${item}"
    fi
    if grep -q '^Icon=' "${item}"; then
      sed -i 's|^Icon=.*|Icon=purr-pause|' "${item}"
    else
      printf 'Icon=purr-pause\n' >> "${item}"
    fi
  done < <(find "${plank_root}" -type f -name '*.dockitem' -print0)
  launchers="${plank_root}/dock1/launchers"
  if [[ "${plank_found}" -eq 0 && -d "${launchers}" ]]; then
    cat > "${launchers}/purr-pause.dockitem" <<EOF
[PlankDockItemPreferences]
Launcher=file://${desk_dest}
EOF
  fi
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${HOME}/.local/share/applications" || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" || true
fi

echo "installed: ${bin_dest} (${version})"
