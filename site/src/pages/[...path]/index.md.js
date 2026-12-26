import { translator } from '../../lib/locales';
import { pages } from '../../lib/pages';
import { editions, markdown } from '../../lib/guides';
import { overview } from '../../lib/overview';
export function getStaticPaths() {
  return pages.map((page) => ({
    params: { path: page.href.slice(1, -1) || undefined },
    props: { page },
  }));
}
export function GET({ site, props: { page } }) {
  const t = translator(page.locale);
  const text = page.source
    ? markdown(page, site)
    : overview(site, page) +
      '\n## ' +
      t('Documentation') +
      '\n\n- [' +
      t('User guide') +
      '](' +
      new URL(editions[page.locale][0].canonical + 'index.md', site) +
      ')\n- [' +
      t('All guides') +
      '](' +
      new URL('/llms.txt', site) +
      ')\n';
  return new Response(text, { headers: { 'Content-Type': 'text/markdown; charset=utf-8' } });
}
