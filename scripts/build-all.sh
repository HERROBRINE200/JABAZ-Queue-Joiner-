#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
mkdir -p "$DIST_DIR"

echo "=== [1/4] Running Rust workspace unit & integration tests ==="
cargo test --workspace --manifest-path "$ROOT_DIR/Cargo.toml"

echo "=== [2/4] Running contract parity & CPS isolation checks ==="
python3 "$ROOT_DIR/tests/contract/verify_contracts.py"

echo "=== [3/4] Running Android unit & notification tests + building APK ==="
pushd "$ROOT_DIR/apps/android" >/dev/null
./gradlew testDebugUnitTest assembleDebug assembleRelease --no-daemon
cp -f app/build/outputs/apk/debug/app-debug.apk "$DIST_DIR/jabaz-queue-joiner-android-debug.apk"
if [ -f app/build/outputs/apk/release/app-release.apk ]; then
  cp -f app/build/outputs/apk/release/app-release.apk "$DIST_DIR/jabaz-queue-joiner-android-release.apk"
elif [ -f app/build/outputs/apk/release/app-release-unsigned.apk ]; then
  cp -f app/build/outputs/apk/release/app-release-unsigned.apk "$DIST_DIR/jabaz-queue-joiner-android-release-unsigned.apk"
fi
popd >/dev/null

echo "=== [4/4] Building Windows Desktop (.exe & NSIS Installer) ==="
pushd "$ROOT_DIR/apps/desktop" >/dev/null
npm install --no-audit --no-fund
if [[ "$(uname -s)" == "MINGW"* || "$(uname -s)" == "CYGWIN"* ]]; then
  npm run tauri build
  WIN_OUT="$ROOT_DIR/apps/desktop/src-tauri/target/release"
  cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml" -p jabaz-discord --bin jabaz-bot-relay
  cp -f "$ROOT_DIR/target/release/jabaz-bot-relay.exe" "$DIST_DIR/jabaz-bot-relay-windows-x64.exe"
else
  export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/xwin}"
  npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc
  WIN_OUT="$ROOT_DIR/apps/desktop/src-tauri/target/x86_64-pc-windows-msvc/release"
  cargo xwin build --release --manifest-path "$ROOT_DIR/Cargo.toml" --target x86_64-pc-windows-msvc -p jabaz-discord --bin jabaz-bot-relay
  cp -f "$ROOT_DIR/target/x86_64-pc-windows-msvc/release/jabaz-bot-relay.exe" "$DIST_DIR/jabaz-bot-relay-windows-x64.exe"
fi
cp -f "$WIN_OUT/jabaz-queue-joiner.exe" "$DIST_DIR/jabaz-queue-joiner-windows-x64.exe"
cp -f "$WIN_OUT/bundle/nsis/"*-setup.exe "$DIST_DIR/"
popd >/dev/null

echo "=== Build Complete! Artifacts in $DIST_DIR ==="
ls -lh "$DIST_DIR"
