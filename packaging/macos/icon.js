// Draw assets/gladterm.svg at every icon size with AppKit. Run with
// osascript -l JavaScript packaging/macos/icon.js SVG ICONSET
ObjC.import("AppKit");

function run([svg, folder]) {
    const logo = $.NSImage.alloc.initWithContentsOfFile(svg);
    if (logo.isNil()) throw new Error(`Cannot read ${svg}`);
    for (const size of [16, 32, 128, 256, 512]) {
        for (const scale of [1, 2]) {
            const px = size * scale;
            const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
                null, px, px, 8, 4, true, false, $.NSCalibratedRGBColorSpace, 0, 0);
            $.NSGraphicsContext.saveGraphicsState;
            $.NSGraphicsContext.setCurrentContext(
                $.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep));
            // macOS keeps a margin around icons.
            const margin = Math.round(px * 3 / 32);
            const inner = px - 2 * margin;
            logo.drawInRect($.NSMakeRect(margin, margin, inner, inner));
            $.NSGraphicsContext.restoreGraphicsState;
            const png = rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $());
            const name = `icon_${size}x${size}${scale === 2 ? "@2x" : ""}.png`;
            if (!png.writeToFileAtomically(`${folder}/${name}`, true)) {
                throw new Error(`Cannot write ${name}`);
            }
        }
    }
}
