import sharp from 'sharp';
import mark from '../../../assets/gladterm.svg?raw';
import small from '../../../assets/gladterm-16.svg?raw';

export async function png(size) {
  // Phones cut the corners of a home screen icon. Leave a margin for that.
  const touch = mark.replace('viewBox="0 0 16 16"', 'viewBox="-4.5 -4.5 25 25"');
  const svg = size >= 180 ? touch : size === 16 ? small : mark;
  const image = sharp(Buffer.from(svg), { density: 288 }).resize(size);
  if (size >= 180) image.flatten({ background: '#0c131e' });
  return image.png().toBuffer();
}
