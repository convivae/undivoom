#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
APP_NAME="Undivoom"
APP_BUNDLE="$SCRIPT_DIR/dist/$APP_NAME.app"

# Prefer the caller's toolchain; also support rustup's usual install locations.
export PATH="$PATH:$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin"
for tool in cargo python3 swift swiftc; do
  if ! command -v "$tool" >/dev/null; then
    echo "Missing $tool. See apps/macos/README.md for build prerequisites." >&2
    exit 1
  fi
done

echo "1/4 Building Rust minitoo-cli (release)..."
(cd "$REPO_ROOT" && cargo build --locked --release --target-dir target -p minitoo-cli)

echo "2/4 Ensuring spp_bridge is compiled..."
python3 "$REPO_ROOT/scripts/minitoo.py" build-bridge

echo "3/4 Building SwiftUI menu bar app (release)..."
(cd "$SCRIPT_DIR" && swift build -c release)

echo "4/4 Assembling $APP_BUNDLE..."
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources/bin"

cp "$SCRIPT_DIR/.build/release/$APP_NAME" "$APP_BUNDLE/Contents/MacOS/$APP_NAME"
cp "$REPO_ROOT/target/release/minitoo" "$APP_BUNDLE/Contents/Resources/bin/minitoo"
cp "$REPO_ROOT/scripts/bin/spp_bridge" "$APP_BUNDLE/Contents/Resources/bin/spp_bridge"
chmod +x \
  "$APP_BUNDLE/Contents/MacOS/$APP_NAME" \
  "$APP_BUNDLE/Contents/Resources/bin/minitoo" \
  "$APP_BUNDLE/Contents/Resources/bin/spp_bridge"

cat > "$APP_BUNDLE/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>Undivoom</string>
  <key>CFBundleExecutable</key>
  <string>Undivoom</string>
  <key>CFBundleIdentifier</key>
  <string>dev.undivoom.macos</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Undivoom</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.0</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSBluetoothAlwaysUsageDescription</key>
  <string>Undivoom 需要蓝牙权限通过 RFCOMM/SPP 控制 Divoom MiniToo 像素屏。</string>
</dict>
</plist>
PLIST

echo "Done: $APP_BUNDLE"
echo "Run with: open \"$APP_BUNDLE\""
