import octicons from '../assets/Octicons-LICENSE?raw';
import material from '../../../assets/files/MATERIAL-LICENSE?raw';
import apache from '../../../LICENSE?raw';
import sourceHan from '../../../assets/fonts/SourceHanSans-OFL.txt?raw';
import jetBrains from '../../../assets/fonts/JetBrainsMono-OFL.txt?raw';
import cascadia from '../../../assets/fonts/CascadiaCode-OFL.txt?raw';
import themes from '../../../licenses/theme-licenses.txt?raw';
import three from '../../node_modules/three/LICENSE?raw';
import geist from '../../../assets/fonts/Geist-OFL.txt?raw';
import lucide from '../../node_modules/lucide/LICENSE?raw';

const sections = [
  [
    'Fonts',
    [
      ['Geist and Geist Mono', geist],
      ['Source Han Sans', sourceHan],
      ['JetBrains Mono', jetBrains],
      ['Cascadia Code', cascadia],
    ],
  ],
  [
    'Icons',
    [
      ['Lucide', lucide],
      [
        'Monochrome Linux icon · https://github.com/simple-icons/simple-icons/blob/develop/icons/linux.svg',
        'Simple Icons dedicates its collection to the public domain under CC0 1.0. Linux is a registered trademark of Linus Torvalds.',
      ],
      [
        'Tux · https://commons.wikimedia.org/wiki/File:Tux.png',
        'The Linux mascot was created by Larry Ewing (lewing@isc.tamu.edu) using The GIMP. Used with attribution.',
      ],
      [
        'GitHub mark · https://github.com/primer/octicons/blob/main/icons/mark-github-16.svg',
        'The GitHub mark links to the GladTerm repository. GitHub is a trademark of GitHub, Inc.\n\n' +
          octicons,
      ],
      [
        'Clawd · https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code',
        'Clawd © Anthropic, PBC. The demo uses it to identify Claude Code. No endorsement is implied.',
      ],
      ['Material Icon Theme 5.41.0', material],
      [
        'Material Icon Theme file associations',
        [
          'The Git and HTML5 file icons adapt these works under CC BY 3.0 (https://creativecommons.org/licenses/by/3.0/).',
          'Git Logo by Jason Long — https://git-scm.com/community/logos',
          'HTML5 Logo by W3C — https://www.w3.org/html/logo/',
          'Lua logo © 1998 Lua.org. Graphic design by Alexandre Nakonechnyj — https://www.lua.org/images/',
          'Product marks identify file types and belong to their respective owners. No endorsement is implied.',
        ].join('\n'),
      ],
      ['Material Design Icons and Google Material Symbols', apache],
    ],
  ],
  ['3D rendering', [['Three.js', three]]],
  ['Color themes', [['Terminal and editor palettes', themes]]],
];

export function GET() {
  const index = sections.map(
    ([title, entries], i) =>
      i + 1 + '. ' + title + ' — ' + entries.map(([name]) => name).join(', '),
  );
  const notices = sections.map(([title, entries], i) =>
    [i + 1 + '. ' + title, ...entries.map(([name, text]) => name + '\n\n' + text.trim())].join(
      '\n\n',
    ),
  );
  return new Response(
    ['GladTerm website licenses and credits', index.join('\n'), ...notices].join('\n\n') + '\n',
    { headers: { 'Content-Type': 'text/plain; charset=utf-8' } },
  );
}
