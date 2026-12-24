#!/usr/bin/env bash
# Build using only tracked sources, without touching the developer's running app.
set -euo pipefail

cd "$(dirname "$0")/../.."
tmp="$(mktemp -d "${TMPDIR:-/tmp}/undivoom-build.XXXXXXXX")"
trap 'rm -rf "$tmp"' EXIT
src="$tmp/clean checkout"
mkdir "$src"
git ls-files -z | tar -cf - --null -T - | tar -xf - -C "$src"
cd "$src"
unset DIVOOM_BRIDGE MINITOO_BIN DIVOOM_ADDRESS
bridge=scripts/bin/spp_bridge
app=apps/macos/dist/Undivoom.app
bin="$app/Contents/Resources/bin"

[[ ! -e "$bridge" ]]
./apps/macos/build-app.sh
[[ -x "$app/Contents/MacOS/Undivoom" && -x "$bin/minitoo" && -x "$bin/spp_bridge" ]]
plutil -lint "$app/Contents/Info.plist"

# A previously built bridge must not mask a newer Swift source.
sleep 1
touch scripts/spp_bridge.swift
[[ scripts/spp_bridge.swift -nt "$bridge" ]]
./apps/macos/build-app.sh
[[ ! scripts/spp_bridge.swift -nt "$bridge" ]]
cmp "$bridge" "$bin/spp_bridge"

mv "$app" "$tmp/"
cd "$tmp"
OUT="$tmp/preview" ./Undivoom.app/Contents/Resources/bin/minitoo mascot-preview
[[ -n "$(find preview -name '*.bmp' -print -quit)" ]]
echo 'OK: clean build, bridge refresh and standalone CLI (no Bluetooth connection)'
