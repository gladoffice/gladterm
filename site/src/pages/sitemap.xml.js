import { pages } from '../lib/pages';
export function GET({ site }) {
  const urls = pages.map((p) => '<url><loc>' + new URL(p.href, site).href + '</loc></url>');
  return new Response(
    '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' +
      urls.join('\n') +
      '\n</urlset>\n',
    { headers: { 'Content-Type': 'application/xml; charset=utf-8' } },
  );
}
