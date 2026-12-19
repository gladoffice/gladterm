import { png } from '../lib/icon';

export function getStaticPaths() {
  const sizes = { 'favicon-96': 96, 'apple-touch-icon': 180, 'icon-192': 192, 'icon-512': 512 };
  return Object.entries(sizes).map(([icon, size]) => ({ params: { icon }, props: { size } }));
}
export async function GET({ props }) {
  return new Response(await png(props.size), { headers: { 'Content-Type': 'image/png' } });
}
