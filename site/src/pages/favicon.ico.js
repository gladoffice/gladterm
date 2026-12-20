import { png } from '../lib/icon';
import { ico } from '../lib/graphics.js';

export async function GET() {
  const images = await Promise.all([16, 32, 48].map(png));
  return new Response(ico(images), { headers: { 'Content-Type': 'image/x-icon' } });
}
