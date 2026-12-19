import sharp from 'sharp';
import mark from '../../../assets/gladterm.svg?raw';

export async function png(size) {
  const svg = size >= 180 ? mark.replace('viewBox="0 0 16 16"', 'viewBox="-2 -2 20 20"') : mark;
  const image = sharp(Buffer.from(svg), { density: 288 }).resize(size);
  if (size >= 180) image.flatten({ background: '#0c131e' });
  return image.png().toBuffer();
}
