#!/bin/sh
# Makes docs/demo.gif from demo.html and assets/Undertone.icns from icon.svg.
set -eu
cd "$(dirname "$0")"
fps=20
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

node render.mjs "$work" "$fps"

mkdir -p ../docs
ffmpeg -loglevel error -y -framerate "$fps" -i "$work/frame-%04d.png" \
  -filter_complex "split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
  -loop 0 ../docs/demo.gif

mkdir "$work/Undertone.iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size "$work/icon.png" --out "$work/Undertone.iconset/icon_${size}x$size.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double "$work/icon.png" --out "$work/Undertone.iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns -o ../assets/Undertone.icns "$work/Undertone.iconset"
ls -lh ../docs/demo.gif ../assets/Undertone.icns
