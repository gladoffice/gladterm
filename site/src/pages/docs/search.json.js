import { guides, render } from '../../lib/guides';

export function GET() {
  const index = guides.flatMap((guide) => {
    const { html } = render(guide);
    return html.split(/(?=<h[12] id=)/).map((chunk, i) => {
      const [, id, name] = chunk.match(/^<h[12] id="([^"]*)">(.+?)<\/h[12]>/) || [];
      return {
        label: guide.title,
        title: i ? name?.replace(/<[^>]+>/g, '') : guide.title,
        href: guide.href + (i ? '#' + id : ''),
        text: chunk
          .replace(/<[^>]+>/g, ' ')
          .replace(/\s+/g, ' ')
          .trim()
          .toLowerCase(),
      };
    });
  });
  return Response.json(index);
}
