import { guides, markdown } from '../lib/guides';
import { overview } from '../lib/overview';
export function GET({ site }) {
  return new Response(
    [
      overview(site),
      ...guides.map((g) => '<' + new URL(g.href, site) + '>\n\n' + markdown(g, site)),
    ].join('\n---\n\n'),
  );
}
