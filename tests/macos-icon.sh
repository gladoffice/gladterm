#!/bin/bash
# Check the middle of the largest picture in the icon of GladTerm.app. It is
# open around the red mark, as in the logo. Save that picture as a PNG.
set -euo pipefail
usage='Usage: tests/macos-icon.sh GladTerm.app PICTURE.png'
app=${1:?$usage}
picture=${2:?$usage}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
iconutil -c iconset -o "$work/icon.iconset" "$app/Contents/Resources/GladTerm.icns"
mkdir -p "$(dirname "$picture")"
cp "$work/icon.iconset/icon_512x512@2x.png" "$picture"
osascript -l JavaScript - "$picture" <<'JS'
ObjC.import("AppKit");
function run([file]) {
    const image = $.NSBitmapImageRep.imageRepWithData($.NSData.dataWithContentsOfFile(file));
    // JavaScript gets these integers as text.
    const [width, height] = [Number(image.pixelsWide), Number(image.pixelsHigh)];
    const alpha = (x, y) => image.colorAtXY(Math.round(width * x), Math.round(height * y)).alphaComponent;
    const open = alpha(0.5, 0.35), frame = alpha(0.5, 0.13);
    if (width !== 1024 || open !== 0 || frame < 0.9)
        throw new Error(`${width} px, alpha ${open} in the middle and ${frame} on the frame`);
    return `${width} px, alpha ${open} in the middle and ${frame} on the frame`;
}
JS
