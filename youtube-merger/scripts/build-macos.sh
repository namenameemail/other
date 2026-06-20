#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

LOG_DIR="$ROOT/build-logs"
mkdir -p "$LOG_DIR"
STAMP="$(date +%Y-%m-%d_%H-%M-%S)"
LOG_FILE="$LOG_DIR/build-${STAMP}-macos.log"
LATEST="$LOG_DIR/latest.log"

exec > >(tee -a "$LOG_FILE") 2>&1

finish() {
  local code=$?
  cp -f "$LOG_FILE" "$LATEST"
  echo ""
  if [[ $code -eq 0 ]]; then
    echo "Build OK. Log: $LATEST"
  else
    echo "Build failed (exit $code). Log: $LATEST"
  fi
  exit "$code"
}
trap finish EXIT

echo "=== youtube-merger build (macos) ==="
echo "started: $(date -Iseconds)"
echo "project: $ROOT"
echo "log: $LOG_FILE"
echo ""

if command -v node >/dev/null 2>&1; then
  echo "node: $(node --version)"
else
  echo "node: not found"
fi
if command -v rustc >/dev/null 2>&1; then
  echo "rust: $(rustc --version)"
  echo "host: $(rustc --print host-tuple 2>/dev/null || true)"
else
  echo "rust: not found"
fi
echo "uname: $(uname -a)"
echo ""
echo "First build can take 10-30 minutes."
echo ""

bash scripts/setup-deps.sh

echo ""
echo "=== tauri build ==="
npm run tauri build

BUNDLE="$ROOT/src-tauri/target/release/bundle"
echo ""
echo "=== artifacts ==="
if [[ -d "$BUNDLE/macos" ]]; then
  find "$BUNDLE/macos" -maxdepth 2 \( -name '*.app' -o -name '*.dmg' \) -print 2>/dev/null || true
fi
if [[ -d "$BUNDLE/dmg" ]]; then
  find "$BUNDLE/dmg" -name '*.dmg' -print 2>/dev/null || true
fi

echo ""
echo "Unsigned build. If Gatekeeper blocks: right-click -> Open, or:"
echo "  xattr -cr \"path/to/YouTube Merger.app\""
