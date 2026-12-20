import { resolve } from 'node:path';
import { logoKit } from '../lib/logo-kit.js';

export async function GET() {
  const { archive } = await logoKit(resolve('..'));
  return new Response(archive, { headers: { 'Content-Type': 'application/zip' } });
}
