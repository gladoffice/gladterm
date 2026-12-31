import { editions, plain, render } from '../../../lib/guides';
import { searchable } from '../../../lib/search';
import { homePath } from '../../../lib/languages';

export function getStaticPaths() {
  return Object.entries(editions).map(([locale, guides]) => ({
    params: { lang: homePath(locale).slice(1, -1) || undefined },
    props: { guides },
  }));
}
export function GET({ props }) {
  const index = props.guides.flatMap((guide) => {
    const html = render(guide).html;
    return html.split(/(?=<h[1-6] id=)/).map((chunk, i) => {
      const [, id, name] = chunk.match(/^<h[1-6] id="([^"]*)">(.+?)<\/h[1-6]>/) || [];
      return {
        label: guide.title,
        lang: guide.lang,
        title: i ? plain(name) : guide.title,
        href: guide.href + (i ? '#' + id : ''),
        text: searchable(plain(chunk, ' ')),
      };
    });
  });
  return Response.json(index);
}
