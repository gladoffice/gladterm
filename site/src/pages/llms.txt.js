import { guides, sections } from '../lib/guides';
import { overview } from '../lib/overview';

export function GET({ site }) {
  const groups = sections.map(([group]) => {
    const links = guides
      .filter((g) => g.group === group)
      .map(
        (g) => '- [' + g.title + '](' + new URL(g.href + 'index.md', site) + '): ' + g.description,
      );
    const note =
      group === 'Engineering notes'
        ? 'The architecture guide describes the current code. The client, engine and prototype reports describe earlier experiments. Use the user guide and preview notes for current behavior.\n\n'
        : '';
    return '## ' + group + '\n\n' + note + links.join('\n');
  });
  return new Response(
    overview(site) +
      '\n' +
      groups.join('\n\n') +
      '\n\n## Optional\n\n- [Combined documentation](' +
      new URL('/llms-full.txt', site) +
      ')\n',
  );
}
