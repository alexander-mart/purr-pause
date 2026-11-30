#!/usr/bin/env bash
set -euo pipefail

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "error: dpkg-deb not found; install dpkg-deb to build a local .deb package" >&2
  exit 1
fi

if [[ $# -lt 1 ]] || [[ -z "${1:-}" ]]; then
  echo "usage: $0 PATH_TO_PURR_PAUSE_BINARY" >&2
  exit 1
fi

binary="$1"
if [[ ! -f "$binary" ]]; then
  echo "error: no such file: $binary" >&2
  exit 1
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

version="$(grep -E '^version\s*=' "${root}/Cargo.toml" | head -1 | sed -E 's/.*"([^"]+)".*/\1/')"
pkg_name="purr-pause"
arch="amd64"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mkdir -p "${work}/${pkg_name}_${version}_${arch}/DEBIAN"
mkdir -p "${work}/${pkg_name}_${version}_${arch}/usr/bin"
mkdir -p "${work}/${pkg_name}_${version}_${arch}/usr/share/applications"

install -m 755 "$binary" "${work}/${pkg_name}_${version}_${arch}/usr/bin/purr-pause"
install -m 644 "${script_dir}/purr-pause.desktop" \
  "${work}/${pkg_name}_${version}_${arch}/usr/share/applications/purr-pause.desktop"

cat > "${work}/${pkg_name}_${version}_${arch}/DEBIAN/control" <<EOF
Package: ${pkg_name}
Version: ${version}
Architecture: ${arch}
Maintainer: local
Depends: libc6
Description: Lightweight native Linux break reminder
EOF

out="${root}/${pkg_name}_${version}_${arch}.deb"
dpkg-deb --build --root-owner-group "${work}/${pkg_name}_${version}_${arch}" "$out"
echo "built: $out"