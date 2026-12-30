#!/bin/sh
# assets/icon.svg -> assets/icon.icns. Needs rsvg-convert (brew install librsvg).
set -e
cd "$(dirname "$0")/.."
t=$(mktemp -d); mkdir "$t/i.iconset"
# Small ones: no digits, full nodes, stronger lines.
sed -e '/class="digit"/d' -e '/<circle cx="[0-9]*" cy="[0-9]*" r="44"/s/fill="#0b1018" stroke="\([^"]*\)"/fill="\1" stroke="\1"/' -e 's/stroke-width="26"/stroke-width="34"/' assets/icon.svg > "$t/small.svg"
picture() { [ "$1" -lt 128 ] && f="$t/small.svg" || f=assets/icon.svg; rsvg-convert -w "$1" -h "$1" "$f" -o "$2"; }
for s in 16 32 128 256 512; do
  picture $s "$t/i.iconset/icon_${s}x$s.png"
  picture $((2 * s)) "$t/i.iconset/icon_${s}x$s@2x.png"
done
iconutil -c icns "$t/i.iconset" -o assets/icon.icns
rm -r "$t"
