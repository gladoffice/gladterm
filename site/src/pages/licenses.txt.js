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
        'Simple Icons, CC0 1.0. Linux is a registered trademark of Linus Torvalds.',
      ],
      [
        'Tux · https://commons.wikimedia.org/wiki/File:Tux.png',
        'The Linux mascot was created by Larry Ewing (lewing@isc.tamu.edu) using The GIMP. Used with attribution.',
      ],
      [
        'GitHub mark · https://github.com/primer/octicons/blob/main/icons/mark-github-16.svg',
        octicons,
      ],
      ['Material Icon Theme 5.41.0', material],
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
