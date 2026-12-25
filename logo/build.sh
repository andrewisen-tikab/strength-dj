#!/bin/bash
# Makes the icons of both apps from logo.png, the picture, and mark.svg, the same logo without its
# glow for small sizes. Needs rsvg-convert (brew install librsvg).
set -euo pipefail
cd "$(dirname "$0")"
web=../player/src/logo mac=../prep/assets
mkdir -p $web
cp mark.svg $web/mark.svg
rsvg-convert -w 180 home.svg -o $web/icon-180.png
rsvg-convert -w 192 home.svg -o $web/icon-192.png
rsvg-convert -w 512 home.svg -o $web/icon-512.png
rsvg-convert -h 72 mark.svg -o $mac/mark.png

set=$(mktemp -d)/icon.iconset
mkdir "$set"
for size in 16 32 128 256 512; do
  rsvg-convert -w $size mac.svg -o "$set/icon_${size}x$size.png"
  rsvg-convert -w $((size * 2)) mac.svg -o "$set/icon_${size}x$size@2x.png"
done
iconutil -c icns "$set" -o $mac/icon.icns
