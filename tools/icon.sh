#!/bin/sh
# assets/icon.svg -> assets/icon.icns. Needs rsvg-convert (brew install librsvg).
set -e
cd "$(dirname "$0")/.."
t=$(mktemp -d); mkdir "$t/i.iconset"
for s in 16 32 128 256 512; do
  rsvg-convert -w $s -h $s assets/icon.svg -o "$t/i.iconset/icon_${s}x$s.png"
  rsvg-convert -w $((2 * s)) -h $((2 * s)) assets/icon.svg -o "$t/i.iconset/icon_${s}x$s@2x.png"
done
iconutil -c icns "$t/i.iconset" -o assets/icon.icns
rm -r "$t"
