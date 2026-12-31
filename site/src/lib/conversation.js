// The scripted conversation of the homepage demo. Nothing here runs an agent.
import { Marked } from 'marked';
import { Copy } from 'lucide';
import { tokenize } from './highlight.js';

export const added = '        City::new("Lima", -12.05, -77.04),';

export function conversation(t) {
  const file = 'src/main.rs';
  const tasks = (done) =>
    [t('Read the project'), t('Add Lima'), t('Run the tests')]
      .map((task, i) => `- [${i === 0 || done ? 'x' : ' '}] ${task}`)
      .join('\n');
  const cities = [
    ['Paris', '48.86', '2.35'],
    ['Tokyo', '35.68', '139.69'],
    ['Oslo', '59.91', '10.75'],
  ];
  const output = cities.map(([name, lat, lon]) => `${name}: ${lat}, ${lon}`);
  return {
    question: t('Which cities does {file} print? Please add Lima.').replace('{file}', '@' + file),
    // Chat folds a run of calls to one line. Terminal shows what they returned.
    looked: {
      title: t('Ran 1 command, read 2 files'),
      calls: [
        { name: 'Read', about: file },
        { name: 'Read', about: 'src/city.rs' },
        { name: 'Bash', about: t('Print the cities'), command: 'cargo run', output },
      ],
    },
    answer: [
      '## ' + t('Three cities so far'),
      t('{command} prints one line for each city in {file}.')
        .replace('{command}', '`cargo run`')
        .replace('{file}', file + ':6'),
      [
        '- ' + t('{file} stores the coordinates in degrees.').replace('{file}', 'src/city.rs:1'),
        '- ' +
          t('{format} rounds them to two decimals. See {link}')
            .replace('{format}', '`{:.2}`')
            .replace('{link}', 'https://doc.rust-lang.org/std/fmt/'),
      ].join('\n'),
      tasks(false),
      [
        `| ${t('City')} | ${t('Latitude')} | ${t('Longitude')} |`,
        '| --- | ---: | ---: |',
        ...cities.map((row) => `| ${row.join(' | ')} |`),
      ].join('\n'),
      t('Lima needs one more line:'),
      '```rust\n' + added.trim() + '\n```',
    ].join('\n\n'),
    edit: {
      file,
      lines: [
        [9, ' ', '        City::new("Oslo", 59.91, 10.75),'],
        [10, '+', added],
        [11, ' ', '    ];'],
      ],
    },
    accepted: {
      title: t('Ran 1 command, edited 1 file, {changes}').replace('{changes}', '+1 −0'),
      calls: [
        { name: 'Edit', about: file, changes: '+1 −0', edit: true },
        {
          name: 'Bash',
          about: t('Run the tests'),
          command: 'cargo test',
          output: ['test runs ... ok', 'test result: ok. 1 passed; 0 failed'],
        },
      ],
      answer: [
        t('{city} is in the list. The new line is {file}, and the tests pass.')
          .replace('{city}', '**Lima**')
          .replace('{file}', file + ':10'),
        tasks(true),
      ].join('\n\n'),
    },
    declined: {
      calls: [{ name: 'Edit', about: file, failed: t('Failed') }],
      answer: t('I left {file} unchanged. What should I do instead?').replace('{file}', file),
    },
  };
}

export const describe = ({ name, about, changes, failed }) =>
  [name, about, changes, failed].filter(Boolean).join(' · ');

const escape = (text) =>
  text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const code = (text) =>
  tokenize(text)
    .map(([part, kind]) => (kind ? `<span class="${kind}">${escape(part)}</span>` : escape(part)))
    .join('');
const copyIcon = `<svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${Copy.map(
  ([tag, attributes]) =>
    `<${tag} ${Object.entries(attributes)
      .map(([key, value]) => `${key}="${value}"`)
      .join(' ')}/>`,
).join('')}</svg>`;

// Like in the app, web addresses and paths in the text are links with a copy button.
// Japanese and Chinese text can follow an address without a space.
const links = /https?:\/\/[!-;=-~]+|@?(?:[\w-]+\/)+[\w-]+\.\w+(?::\d+)?/g;
export function markup(source, t) {
  const copy = (text, label) =>
    `<button class="copy" data-copy="${escape(text)}" title="${label}" aria-label="${label}">${copyIcon}</button>`;
  const link = (text) => {
    const [path, line = 1] = text.replace('@', '').split(':');
    const target = text.startsWith('http')
      ? `<a href="${text}" target="_blank" rel="noopener nofollow">${text}</a>`
      : `<button data-open="${path}" data-line="${line}">${text}</button>`;
    return `<span class="link">${target}${copy(text, t('Copy'))}</span>`;
  };
  const marked = new Marked({
    gfm: true,
    tokenizer: { url: () => undefined },
    renderer: {
      text({ text, tokens }) {
        return tokens ? this.parser.parseInline(tokens) : escape(text).replace(links, link);
      },
      code: ({ text, lang }) =>
        `<figure><figcaption>${lang}${copy(text, t('Copy code'))}</figcaption><pre tabindex="0">${code(text)}</pre></figure>`,
    },
  });
  // The text of a task names its check box.
  return marked
    .parse(source)
    .trim()
    .replace(/(<input [^>]*>.*?)(<\/(?:p|li)>)/g, '<label>$1</label>$2');
}
