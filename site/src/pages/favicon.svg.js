import mark from '../../../assets/gladterm.svg?raw';

export function GET() {
  return new Response(mark, { headers: { 'Content-Type': 'image/svg+xml' } });
}
