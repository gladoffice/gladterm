// Make the Linux and Windows icons from the logo. Run after changing it:
// node scripts/app-icons.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { ico } from '../site/src/lib/graphics.js';

const root = dirname(import.meta.dirname);
const sharp = createRequire(join(root, 'site/package.json'))('sharp');
const read = (name) => readFileSync(join(root, 'assets', name), 'utf8');
const mark = read('gladterm.svg');

// Linux desktops draw icons side by side, and most keep a margin.
writeFileSync(
  join(root, 'packaging/linux/gladterm.svg'),
  mark.replace('viewBox="0 0 16 16"', 'viewBox="-1.875 -1.875 19.75 19.75"'),
);

// Windows icons have a dark center.
const dark = (svg) =>
  svg.replace('</title>', '</title><rect x="1" y="1" width="14" height="14" fill="#0C1320"/>');
const png = (size) =>
  sharp(Buffer.from(dark(size === 16 ? read('gladterm-16.svg') : mark)), { density: 288 })
    .resize(size)
    .png({ compressionLevel: 9 })
    .toBuffer();
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const windows = join(root, 'packaging/windows');
writeFileSync(join(windows, 'gladterm.ico'), ico(await Promise.all(sizes.map(png))));
const background = { r: 0, g: 0, b: 0, alpha: 0 };
await sharp(await png(128))
  .extend({ top: 16, bottom: 16, left: 16, right: 16, background })
  .png({ compressionLevel: 9 })
  .toFile(join(windows, 'wizard.png'));
