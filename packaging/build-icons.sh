#!/usr/bin/env bash
# Export the launcher's original artwork to each installer format.
set -euo pipefail
cd "$(dirname "$0")/assets"
logo=../../src/launcher/frontend/assets/img/athilia.png
for size in 64 256 512; do
  magick "$logo" -resize "${size}x${size}" -strip "icon-$size.png"
done
magick "$logo" -define icon:auto-resize=256,128,64,48,32,16 icon.ico
magick "$logo" -resize 52x52 -gravity center -background white -extent 150x57 BMP3:header.bmp
magick "$logo" -resize 140x140 -gravity center -background '#091827' -extent 164x314 BMP3:wizard.bmp
