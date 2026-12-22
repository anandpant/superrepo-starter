#!/usr/bin/env bash
# Draws the icon SVGs, then renders the Linux PNG and, on macOS, the .icns from them.
# Needs python3 and resvg (`nix shell nixpkgs#resvg`); the .icns needs macOS's iconutil.
set -euo pipefail
cd "$(dirname "$0")"

# 16, 32 and 64 px: the tile fills more of the canvas so the duck keeps its shape.
python3 build.py icon.svg
python3 build.py small/icon-16.svg margin=32
python3 build.py small/icon-32.svg margin=48
python3 build.py small/icon-64.svg margin=64
python3 build.py small/waddle-left.svg margin=64 kick=left
python3 build.py small/waddle-right.svg margin=64 kick=right

resvg -w 512 icon.svg icon-512.png
if command -v iconutil >/dev/null; then
  set="$(mktemp -d)/AppIcon.iconset"
  mkdir -p "$set"
  while read -r svg px name; do
    resvg -w "$px" "$svg" "$set/$name.png"
  done <<'SIZES'
small/icon-16.svg 16 icon_16x16
small/icon-32.svg 32 icon_16x16@2x
small/icon-32.svg 32 icon_32x32
small/icon-64.svg 64 icon_32x32@2x
icon.svg 128 icon_128x128
icon.svg 256 icon_128x128@2x
icon.svg 256 icon_256x256
icon.svg 512 icon_256x256@2x
icon.svg 512 icon_512x512
icon.svg 1024 icon_512x512@2x
SIZES
  iconutil -c icns "$set" -o AppIcon.icns
  rm -rf "$(dirname "$set")"
fi
