#!/bin/bash
# Builds "Mac Stats.app". Run:  ./build.sh            (builds it here)
#                               ./build.sh --install  (also copies it to Applications and opens it)
set -euo pipefail
cd "$(dirname "$0")"

if ! xcode-select -p >/dev/null 2>&1; then
  echo "Apple's Command Line Tools are needed. Run: xcode-select --install   then run this script again."
  exit 1
fi
if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust isn't installed. Install it from https://rustup.rs  then open a new Terminal window and run this script again."
  exit 1
fi

echo "Building (the first build downloads libraries and takes a minute or two)…"
cargo build --release

APP="Mac Stats.app"
rm -rf "./$APP"
mkdir -p "./$APP/Contents/MacOS"
cp target/release/mac-stats "./$APP/Contents/MacOS/mac-stats"
cp Info.plist "./$APP/Contents/Info.plist"
codesign --force --sign - "./$APP" >/dev/null 2>&1 || true
echo "Built: $(pwd)/$APP"

if [ "${1:-}" = "--install" ]; then
  pkill -x mac-stats 2>/dev/null || true
  rm -rf "/Applications/Mac Stats.app"
  cp -R "./$APP" /Applications/
  open "/Applications/Mac Stats.app"
  echo "Installed to Applications and started. Look for it at the right of your menu bar."
fi
