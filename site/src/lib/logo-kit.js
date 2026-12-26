import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { openSync } from 'fontkit';
import sharp from 'sharp';
import { zipSync } from 'three/addons/libs/fflate.module.js';
import { ico, line } from './graphics.js';

const svg = (width, height, art) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="GladTerm">
  <title>GladTerm</title>
  ${art}
</svg>\n`;
const inner = (source) => source.split('</title>')[1].split('</svg>')[0].trim();
const place = (x, y, scale, art) =>
  `<g transform="translate(${x} ${y}) scale(${scale})">${art}</g>`;
const rect = (x, y, width, height, radius, fill) =>
  `<rect x="${x}" y="${y}" width="${width}" height="${height}" rx="${radius}" fill="${fill}"/>`;
const monochrome = (art, color) => art.replaceAll(/#[\da-f]{6}/gi, color);
const json = (object) => JSON.stringify(object, null, 2) + '\n';

// Rasterize the vector at the requested size before resampling fractional dimensions.
async function png(source, width, opaque = false) {
  const base = parseFloat(source.match(/ width="([^"]+)"/)[1]);
  const density = Math.ceil(72 * Math.max(1, width / base));
  const image = sharp(Buffer.from(source), { density }).resize(width);
  if (opaque) image.removeAlpha();
  return image.png().toBuffer();
}

export async function logoKit(root) {
  const read = (file) => readFileSync(join(root, 'assets', file), 'utf8');
  const palette = JSON.parse(read('brand/palette.json'));
  const mark = read('gladterm.svg');
  const small = read('gladterm-16.svg');
  const art = inner(mark);
  const body = inner(read('gladterm-horizontal.svg'));
  const word = body.split('</g>')[1].trim();
  const horizontal = svg(148.46, 34, body);
  const stacked = svg(112, 86, place(30, 4, 3.25, art) + place(-37.73, 55.65, 1, word));
  const lettering = svg(109.46, 22, place(-39, -6, 1, word));
  const night = (source) => source.replace(palette.black, palette.white);
  const tile = (bg, radius, scale = 41) => {
    const inset = 512 - 8 * scale;
    return svg(1024, 1024, rect(0, 0, 1024, 1024, radius, bg) + place(inset, inset, scale, art));
  };

  // Package only the files produced here. Never pick up local files from the output directory.
  const files = {};
  const add = (path, data) => {
    files['GladTerm-logo-kit/' + path] = Buffer.from(data);
  };
  async function variants(name, vector, widths = []) {
    add('svg/' + name + '.svg', vector);
    for (const width of widths) add(`png/${name}-${width}.png`, await png(vector, width));
  }
  add('README.md', read('brand/README.md'));
  add('Geist-OFL.txt', read('fonts/Geist-OFL.txt'));

  await variants('mark/gladterm-color', mark, [128, 256, 512, 1024]);
  for (const [style, vector] of Object.entries({ horizontal, stacked })) {
    const name = 'lockup/gladterm-' + style;
    const sizes = style === 'horizontal' ? [590, 1180] : [448, 896];
    await variants(name + '-color', vector, sizes);
    await variants(name + '-color-on-dark', night(vector), sizes);
  }
  for (const [style, color] of [
    ['black', palette.black],
    ['white', palette.white],
    ['currentColor', 'currentColor'],
  ]) {
    for (const [name, vector, sizes] of [
      ['mark/gladterm', mark, [128, 256, 512, 1024]],
      ['lockup/gladterm-horizontal', horizontal, [590, 1180]],
      ['lockup/gladterm-stacked', stacked, [448, 896]],
      ['wordmark/gladterm', lettering, [438, 876]],
    ]) {
      await variants(
        name + '-' + style,
        monochrome(vector, color),
        style === 'currentColor' ? [] : sizes,
      );
    }
  }

  for (const [mode, bg] of [
    ['light', palette.white],
    ['dark', palette.midnight],
  ]) {
    const name = 'app-icon/gladterm-' + mode;
    await variants(name, tile(bg, 220), [512, 1024]);
    const square = tile(bg, 0);
    add(`svg/${name}-square.svg`, square);
    add(`png/${name}-square-1024.png`, await png(square, 1024, true));
    add(`mobile/android/background-${mode}.svg`, svg(108, 108, rect(0, 0, 108, 108, 0, bg)));
  }
  const foreground = svg(108, 108, place(30.8, 30.8, 2.9, art));
  add('mobile/android/foreground.svg', foreground);
  add('mobile/android/monochrome.svg', monochrome(foreground, palette.black));

  add('web/favicon.svg', mark);
  add('web/safari-pinned-tab.svg', monochrome(mark, palette.black));
  const favicons = [];
  for (const width of [16, 32, 48]) {
    const image = await png(width === 16 ? small : mark, width);
    add(`web/favicon-${width}.png`, image);
    favicons.push(image);
  }
  add('web/favicon.ico', ico(favicons));
  const icons = [];
  for (const [name, size, mask] of [
    ['icon-192', 192],
    ['icon-512', 512],
    ['icon-maskable-512', 512, true],
  ]) {
    const icon = { src: `/${name}.png`, sizes: `${size}x${size}`, type: 'image/png' };
    if (mask) icon.purpose = 'maskable';
    icons.push(icon);
    add('web' + icon.src, await png(tile(palette.midnight, 0, mask ? 35 : 41), size, true));
  }
  add('web/apple-touch-icon.png', await png(tile(palette.midnight, 0), 180, true));
  add(
    'web/manifest.webmanifest',
    json({
      name: 'GladTerm',
      short_name: 'GladTerm',
      start_url: '/',
      display: 'standalone',
      background_color: palette.midnight,
      theme_color: palette.midnight,
      icons,
    }),
  );
  const card = rect(0, 0, 1200, 630, 0, palette.midnight) + place(154.62, 213, 6, night(body));
  add('web/og-image.png', await png(svg(1200, 630, card), 1200, true));

  const entries = Object.entries(palette);
  add('palette/gladterm.json', json(palette));
  const values = (prefix) => entries.map(([k, v]) => `${prefix}gladterm-${k}: ${v};\n`).join('');
  add('palette/gladterm.css', ':root {\n' + values('  --') + '}\n');
  add('palette/gladterm.scss', values('$'));
  const colors = entries.map(([key, value]) => {
    const rgb = value
      .slice(1)
      .match(/../g)
      .map((hex) => parseInt(hex, 16));
    return rgb.join(' ') + ' ' + key;
  });
  add(
    'palette/gladterm.gpl',
    'GIMP Palette\nName: GladTerm\nColumns: 6\n#\n' + colors.join('\n') + '\n',
  );

  const face = openSync(join(root, 'assets/fonts/Geist-Regular.ttf'));
  const label = (x, y, text, size, color = '#53627b') => line(text, face, size, x, y, color);
  const swatches = entries
    .map(([name, value], i) => {
      const x = 48 + i * 186;
      return (
        rect(x, 0, 174, 64, 10, value) +
        label(x, 92, name.toUpperCase(), 14) +
        label(x, 118, value, 19, '#101d31')
      );
    })
    .join('');
  const sheet = [
    rect(0, 0, 1200, 864, 0, '#eef2f6'),
    label(48, 50, 'GLADTERM    /    VISUAL IDENTITY', 16, '#101d31'),
    label(1005, 50, 'GLADTERM.COM', 15),
    rect(48, 82, 540, 236, 18, 'white'),
    rect(600, 82, 552, 236, 18, palette.midnight),
    place(110.16, 152.4, 2.8, body),
    place(668.16, 152.4, 2.8, night(body)),
    label(72, 113, 'LIGHT', 13),
    label(624, 113, 'DARK', 13, '#b0c1db'),
    rect(48, 330, 300, 292, 18, 'white'),
    label(72, 365, 'STACKED', 13),
    place(97.2, 400, 1.8, inner(stacked)),
    rect(360, 330, 404, 292, 18, 'white'),
    label(384, 365, 'APP ICONS', 13),
    place(398, 413, 0.14, inner(tile(palette.midnight, 220))),
    place(583, 413, 0.14, inner(tile('#eef2f6', 220))),
    rect(776, 330, 376, 292, 18, palette.midnight),
    label(800, 365, 'MONOCHROME', 13, '#b0c1db'),
    place(815.54, 439, 2, monochrome(body, palette.white)),
    place(0, 675, 1, swatches),
  ].join('');
  add('preview-sheet.png', await png(svg(1200, 864, sheet), 1200, true));
  const strip = rect(0, 0, 1200, 192, 0, '#eef2f6') + place(0, 32, 1, swatches);
  add('palette/swatches.png', await png(svg(1200, 192, strip), 1200, true));

  // ZIP timestamps are local calendar values. Fix them to the earliest portable date.
  return { files, archive: zipSync(files, { mtime: new Date(1980, 0, 1) }) };
}
