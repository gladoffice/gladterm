import { readFileSync } from 'node:fs';

export function GET() {
  const release = JSON.parse(readFileSync('../packaging/linux.json', 'utf8'));
  const script = readFileSync('../scripts/install-web.sh', 'utf8')
    .replace('@version@', release.version)
    .replace('@x86_64@', release.sha256.x86_64)
    .replace('@aarch64@', release.sha256.aarch64);
  return new Response(script, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
}
