#!/usr/bin/env bash
# Fail if the release binary requires SSSE3, SSE4.1, SSE4.2, or AVX (x86_64 baseline).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${1:-$ROOT/target/release/purr-pause}"

if [[ ! -f "$BIN" ]]; then
  echo "check-isa: binary not found: $BIN" >&2
  echo "Build first: cargo build --release" >&2
  exit 1
fi

FORBIDDEN_HDR='(SSSE3|SSE4\.1|SSE4_1|SSE4\.2|SSE4_2|\bAVX\b)'

# ELF attribute / note sections (when present).
scan_headers() {
  local label="$1"
  shift
  local out
  out="$("$@" 2>/dev/null || true)"
  if echo "$out" | grep -qiE "$FORBIDDEN_HDR"; then
    echo "check-isa: forbidden required ISA ($label):" >&2
    echo "$out" | grep -iE "$FORBIDDEN_HDR" >&2
    return 1
  fi
  return 0
}

if command -v readelf >/dev/null 2>&1; then
  scan_headers "readelf -A" readelf -A "$BIN"
  scan_headers "readelf -n" readelf -n "$BIN"
elif command -v objdump >/dev/null 2>&1; then
  scan_headers "objdump -p" objdump -p "$BIN"
  scan_headers "objdump -x" objdump -x "$BIN"
else
  echo "check-isa: need readelf or objdump on PATH" >&2
  exit 1
fi

# Disassembly: x86_64 ELFs often omit extension markers in headers.
if ! command -v objdump >/dev/null 2>&1; then
  echo "check-isa: objdump required for instruction scan" >&2
  exit 1
fi

SSSE3_RE='\b(pshufb|phadd[bwd]?|palignr|pabs[bwd]|pmaddubsw|pmulhrsw|psign[bwd])\b'
SSE41_RE='\b(pblendvb|pmulld|pminsd|pmaxsd|pminsw|pmaxsw|pmuldq|packusdw|pmaxuw|pminuw|pmaxud|pminud|roundps|roundpd|blendvps|blendvpd)\b'
SSE42_RE='\b(pcmpestri|pcmpestrm|pcmpistri|pcmpistrm)\b'
# 256-bit YMM operands imply mandatory AVX for those instructions.
AVX_RE='(%ymm|vperm2f128|vinsertf128|vextractf128)'

DIS="$(objdump -d "$BIN" 2>/dev/null || true)"
if [[ -z "$DIS" ]]; then
  echo "check-isa: objdump -d produced no output for $BIN" >&2
  exit 1
fi

check_mnemonics() {
  local label="$1"
  local re="$2"
  if echo "$DIS" | grep -iE "$re" | head -5 | grep -q .; then
    echo "check-isa: forbidden $label instructions in disassembly:" >&2
    echo "$DIS" | grep -iE "$re" | head -10 >&2
    return 1
  fi
  return 0
}

check_mnemonics "SSSE3" "$SSSE3_RE"
check_mnemonics "SSE4.1" "$SSE41_RE"
check_mnemonics "SSE4.2" "$SSE42_RE"
check_mnemonics "AVX (256-bit ymm)" "$AVX_RE"

echo "check-isa: ok — $BIN has no required SSSE3, SSE4.1, SSE4.2, or AVX markers or mnemonics"