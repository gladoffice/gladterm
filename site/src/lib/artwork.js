import { translator } from './locales';
import { openSync } from 'fontkit';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import sharp from 'sharp';
import mark from '../../../assets/gladterm.svg?raw';

const font = (name) => openSync(resolve('../assets/fonts/' + name + '.ttf'));
const title = font('Geist-SemiBold');
const mono = font('GeistMono-Regular');
const robot = readFileSync(resolve('src/assets/robot.webp'));

// Draw the bundled glyphs directly so local and CI builds use the same type.
function line(text, face, size, x, y, color, limit = 670) {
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

function wrap(text) {
  const lines = [''];
  for (const word of text.split(' ')) {
    const n = lines.length - 1;
    const candidate = (lines[n] + ' ' + word).trim();
    if ((title.layout(candidate).advanceWidth * 74) / title.unitsPerEm > 646 && lines[n])
      lines.push(word);
    else lines[n] = candidate;
  }
  return lines;
}
const portrait = sharp(robot).resize(580).png().toBuffer();

export async function card(page) {
  const docs = Boolean(page.group);
  const t = translator(page.locale);
  const region = { 'zh-CN': 'SC', 'zh-TW': 'TC', ja: '', ko: 'K' }[page.locale];
  const cjk =
    region === undefined
      ? null
      : openSync(resolve('../assets/fonts/SourceHanSans-Regular.ttc')).fonts.find(
          (face) => face.postscriptName === 'SourceHanSans' + region + '-Regular',
        );
  const headingFace = cjk ?? title;
  const lines = docs ? wrap(page.title) : page.headline;
  const size = docs ? 74 : 60;
  const heading = lines
    .map((text, i) =>
      line(
        text,
        headingFace,
        size,
        76,
        332 - (lines.length - 1) * 43 + i * 86,
        i ? '#80c1ff' : '#f6f9ff',
        650,
      ),
    )
    .join('');
  const cursorX =
    76 +
    Math.min(650, (headingFace.layout(lines.at(-1)).advanceWidth * size) / headingFace.unitsPerEm) +
    8;
  const logo = mark.replace('width="128" height="128"', 'x="76" y="60" width="56" height="56"');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630">
    <defs>
      <radialGradient id="glow" cx="80%" cy="49%" r="46%">
        <stop stop-color="#19447a"/><stop offset="1" stop-color="#0c131e"/>
      </radialGradient>
      <pattern id="grid" width="21" height="21" patternUnits="userSpaceOnUse">
        <circle cx="10" cy="10" r="1.25" fill="#61adff" opacity=".34"/>
      </pattern>
      <linearGradient id="fade"><stop stop-color="white" stop-opacity="0"/><stop offset="1" stop-color="white"/></linearGradient>
      <mask id="dots"><rect x="600" width="600" height="630" fill="url(#fade)"/></mask>
    </defs>
    <rect width="1200" height="630" fill="url(#glow)"/>
    <rect width="1200" height="630" mask="url(#dots)" fill="url(#grid)"/>
    ${logo}
    ${line('GladTerm', title, 43, 150, 103, '#f6f9ff')}
    ${docs ? line('Docs', title, 38, 372, 102, '#86bfff') : ''}
    ${heading}
    ${docs ? '' : `<rect x="${cursorX}" y="330" width="22" height="48" fill="#ff5a5f"/>`}
    ${line(docs ? page.group : t('An open-source Linux terminal'), cjk ?? mono, 26, 79, 493, '#b3c9e6')}
    <path d="M80 560l10 10-10 10" fill="none" stroke="#ff6065" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
    ${line('gladterm.com', mono, 23, 105, 578, '#83c6ff')}
  </svg>`;
  return sharp(Buffer.from(svg))
    .composite([{ input: await portrait, left: 660, top: 116 }])
    .png()
    .toBuffer();
}
