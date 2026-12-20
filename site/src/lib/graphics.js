// Draw the bundled glyphs directly so local and CI builds use the same type.
export function line(text, face, size, x, y, color, limit = 670) {
  const run = face.layout(text);
  const scale = Math.min(size / face.unitsPerEm, limit / run.advanceWidth);
  let pen = 0;
  const paths = run.glyphs.map((g, i) => {
    const { xOffset, yOffset, xAdvance } = run.positions[i];
    const path =
      '<path transform="translate(' +
      (pen + xOffset) +
      ' ' +
      yOffset +
      ')" d="' +
      g.path.toSVG() +
      '"/>';
    pen += xAdvance;
    return path;
  });
  return (
    '<g transform="translate(' +
    x +
    ' ' +
    y +
    ') scale(' +
    scale +
    ' ' +
    -scale +
    ')" fill="' +
    color +
    '">' +
    paths.join('') +
    '</g>'
  );
}

// Each ICO directory entry points to one complete PNG.
export function ico(images) {
  const header = Buffer.alloc(6 + 16 * images.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  let offset = header.length;
  images.forEach((image, i) => {
    const entry = 6 + i * 16;
    // The width of each square icon is the first field of its PNG IHDR chunk.
    header[entry] = header[entry + 1] = image.readUInt32BE(16);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(image.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += image.length;
  });
  return Buffer.concat([header, ...images]);
}
