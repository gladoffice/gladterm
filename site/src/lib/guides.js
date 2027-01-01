import { createHash } from 'node:crypto';
import { posix } from 'node:path';
import { Marked, Renderer } from 'marked';
import GithubSlugger from 'github-slugger';
import revisions from '../../../docs/i18n/sources.json';
import { defaultLocale, homePath, languages } from './languages';
import { repo } from './links';
import { traditional, translator } from './locales';

const root = '../../../docs/';
const sources = import.meta.glob('../../../docs/**/*.md', {
  eager: true,
  query: '?raw',
  import: 'default',
});
const sections = [
  [
    'Start here',
    [
      [
        'guide/README',
        'User guide',
        'Install GladTerm, open your first shell, split panes and reconnect to running sessions after closing the desktop window.',
      ],
      [
        'linux-release',
        'GladTerm on Linux',
        'Choose a Linux x64 / ARM64 package, verify its build provenance, install GladTerm and switch or roll back versions without losing settings.',
      ],
      [
        'macos',
        'GladTerm on macOS',
        'Install the early, unsigned macOS preview, open it despite the Gatekeeper warning and check what has been tested and what is missing.',
      ],
      [
        'windows',
        'GladTerm on Windows',
        'Install the new, unsigned Windows preview despite the SmartScreen warning, update it with running sessions and check what is missing.',
      ],
    ],
  ],
  [
    'Using GladTerm',
    [
      [
        'guide/terminal',
        'Terminal and keyboard',
        'Use the command palette, copy and paste text, search terminal scrollback, enter text with an input method and switch to Chat.',
      ],
      [
        'guide/workspace',
        'Tabs, panes and workspaces',
        'Split and merge tabs, pin tool docks, edit local files and pictures, inspect Git changes and restore a GladTerm workspace with running shells.',
      ],
      [
        'guide/index',
        'File search indexes',
        'Build and delete local indexes for file names and contents. Learn how live searches check for changes.',
      ],
      [
        'guide/large-files',
        'Edit large files',
        'Navigate a large UTF-8 file in pages, edit one part at a time and save changes without loading the entire file.',
      ],
      [
        'guide/replace',
        'Replace across files',
        'Preview text replacements, save changes and undo a batch in project search.',
      ],
      [
        'guide/git',
        'Git source control',
        'Review local changes, stage or unstage individual files and commit the Git index.',
      ],
      [
        'guide/editing',
        'Editing a draft',
        'Undo a paste, redo an edit, save a Chat draft and recover earlier text without sending it to the program running in the terminal.',
      ],
      [
        'guide/configuration',
        'Preferences',
        'Find GladTerm settings, edit the settings.json file, change keyboard shortcuts and manage per-user configuration on Linux.',
      ],
      [
        'guide/remote',
        'Remote access',
        'Connect a Linux desktop to a remote GladTerm host over SSH, hand off a running shell or check a task from a phone.',
      ],
      [
        'guide/troubleshooting',
        'Troubleshooting',
        'Diagnose startup failures, missing sessions, Bash redraw issues after resizing, keyboard input and display problems in GladTerm.',
      ],
      [
        'alpha-notes',
        'Preview notes',
        'Check what is new in the current GladTerm release, try the main terminal and Chat workflows and review known limitations before upgrading.',
      ],
    ],
  ],
  [
    'Customization',
    [
      [
        'customize',
        'Customize GladTerm on Linux',
        'Try three hands-on examples in GladTerm. Script a three-pane layout, build a command panel and launch a Chat adapter.',
      ],
      [
        'theme',
        'Appearance and themes',
        'Combine window, terminal and editor colors, exchange themes with other apps, choose file icons and set up fonts, ligatures and regional CJK forms.',
      ],
      [
        'languages',
        'Interface languages',
        'Find an interface language by name or ISO code in GladTerm and see how system language detection and regional CJK settings work.',
      ],
      [
        'actions',
        'Desktop actions',
        'Look up GladTerm action IDs for key bindings and desktop automation, including panes, sessions, the editor and Chat.',
      ],
      [
        'startup',
        'Global PTY startup',
        'Customize how the host launches new terminal sessions with startup.lua or a compiled program. See examples and how to bypass a startup rule.',
      ],
      [
        'wezterm',
        'Moving from WezTerm to GladTerm',
        'Move a WezTerm workflow to GladTerm by porting Lua scripts, key bindings, window events and CLI commands. Check what works differently.',
      ],
    ],
  ],
  [
    'Chat and automation',
    [
      [
        'agents',
        'Chat and agents',
        'Run Claude Code or Codex in a terminal, switch to Chat, follow its tool calls and status, search conversations and continue them after a restart.',
      ],
      [
        'acp-agents',
        'Launching other ACP agents',
        'Start an Agent Client Protocol CLI in GladTerm, configure a custom ACP launcher and check which executable the host can find.',
      ],
      [
        'cli',
        'CLI and Lua',
        'Control windows, terminals, files and agents from a shell, a script or an AI agent. Set what agents may do and run trusted Lua scripts.',
      ],
      [
        'automation',
        'Automating GladTerm',
        'Choose between CLI commands, window actions, Lua events and Rust plugins to automate projects, layouts and detached terminal sessions.',
      ],
      [
        'remote',
        'Remote control',
        'Compare LAN pairing, a user-managed Cloudflare Tunnel and SSH. Forward a control socket, reconnect to a remote agent and hand off input.',
      ],
      [
        'compatibility',
        'Platforms and compatibility',
        'See which systems GladTerm supports, what an update changes and which commands, settings and files scripts can rely on.',
      ],
      [
        'mcp',
        'GladTerm MCP server',
        'Connect an MCP client to inspect local GladTerm windows and optionally allow it to focus and rearrange panes in a single window.',
      ],
    ],
  ],
  [
    'Extensions',
    [
      [
        'extensions/README',
        'Extension guide',
        'Choose an extension interface, install and recover plugins, build a dock view and understand which data a GladTerm extension can use.',
      ],
      [
        'extensions/startup',
        'PTY startup',
        'Trace how the host selects startup rules for a new PTY, changes launch parameters and handles errors before the program runs.',
      ],
      [
        'extensions/chat',
        'Chat adapters and hooks',
        'Build a first adapter without a model, handle Chat hooks and connect managed Claude Code, Codex or live ACP sessions.',
      ],
      [
        'worker',
        'Extend GladTerm',
        'Build a custom docked view, add a keyboard action or connect Lua hooks and Rust plugins to a GladTerm workspace.',
      ],
      [
        'chat-adapters',
        'Add GladTerm Chat to a program',
        'Write a Lua Chat adapter for a CLI with structured events and map its messages, tools and drafts into the conversation view.',
      ],
    ],
  ],
  [
    'Engineering notes',
    [
      [
        'architecture',
        'Architecture',
        'See how the background service, desktop and command line share terminal sessions, then find the source for the part you want to change.',
      ],
      [
        'ime',
        'Check Chinese input on Linux',
        'Test Chinese text composition and focus changes in a local GladTerm build with Fcitx on X11 and native Wayland.',
      ],
      [
        'client',
        'Client design',
        'Read the original desktop client comparison and measurements for rendering, input routing and terminal workloads in GladTerm.',
      ],
      [
        'vt',
        'Terminal engine',
        'Compare the two terminal engines, libghostty and Alacritty: how to choose one, what differs, and how much time and memory they need.',
      ],
      [
        'conclusions',
        'Early prototypes',
        'Follow the six phases of the original GladTerm prototype and the choices that shaped the Linux desktop and background service.',
      ],
      [
        'rust-dependencies',
        'Rust dependency licenses',
        'Find the Rust packages used by GladTerm, their versions, source links and licensing information for the application and desktop.',
      ],
    ],
  ],
];
const path = (id) => 'docs/' + (id === 'guide/README' ? '' : id.replace(/\/README$/, '') + '/');
export const guides = sections.flatMap(([group, entries]) =>
  entries.map(([id, title, description]) => {
    const guide = {
      id,
      group,
      title,
      description,
      href: homePath(defaultLocale) + path(id),
      canonical: homePath(defaultLocale) + path(id),
      locale: defaultLocale,
      // The language of the text, which is English in every edition without a translation.
      lang: defaultLocale,
      file: id + '.md',
      source: sources[root + id + '.md'],
    };
    guide.english = guide;
    return guide;
  }),
);

// The name that Git gives to the content of a file.
const blob = (text) =>
  createHash('sha1').update(`blob ${Buffer.byteLength(text)}\0${text}`).digest('hex');

// Code stays as it is. A split at code leaves prose, the code and its backticks in turn.
function traditionalMarkdown(texts) {
  const parts = texts.map((text = '') => text.split(/((?<!`)(`+)(?!`)[^]*?(?<!`)\2(?!`))/));
  const prose = traditional(parts.map((list) => list.filter((_, i) => i % 3 === 0)));
  return parts.map((list, n) =>
    list.map((part, i) => [prose[n][i / 3], part, ''][i % 3]).join(''),
  );
}

// Every language has all guides, in the same order.
export const editions = Object.fromEntries(
  Object.keys(languages).map((locale) => {
    if (locale === defaultLocale) return [locale, guides];
    const t = translator(locale);
    const folder = (locale === 'zh-Hant' ? 'zh' : locale) + '/';
    const files = guides.map((guide) => sources[root + 'i18n/' + folder + guide.file]);
    const texts = locale === 'zh-Hant' ? traditionalMarkdown(files) : files;
    return [
      locale,
      guides.map((english, i) => {
        const href = homePath(locale) + path(english.id);
        const guide = {
          ...english,
          group: t(english.group),
          title: t(english.title),
          description: t(english.description),
          href,
          locale,
        };
        if (!texts[i]) return guide;
        return {
          ...guide,
          canonical: href,
          lang: locale,
          file: 'i18n/' + folder + english.file,
          source: texts[i],
          outdated: revisions[folder + english.file] !== blob(english.source),
        };
      }),
    ];
  }),
);
export const translations = Object.values(editions)
  .flat()
  .filter((guide) => guide.locale !== defaultLocale && guide.lang === guide.locale);

function resolveLink(guide, href) {
  if (/^([a-z]+:|\/)/i.test(href)) return href;
  const [path, fragment] = href.split('#');
  const file = path
    ? posix.join('docs', posix.dirname(guide.id), path)
    : 'docs/' + guide.id + '.md';
  const target = editions[guide.locale].find((g) => file === 'docs/' + g.id + '.md');
  const pathUrl = target?.href || repo + '/blob/main/' + file;
  return pathUrl + (fragment ? '#' + fragment : '');
}

export function markdown(guide, site) {
  const links = new Map();
  const parser = new Marked();
  parser.walkTokens(parser.lexer(guide.source), (token) => {
    if (token.type !== 'link' && token.type !== 'image') return;
    if (!token.raw.includes('](') || /^https?:/.test(token.href)) return;
    const dest = new URL(resolveLink(guide, token.href), site).href;
    links.set(token.raw, token.raw.replace('](' + token.href, '](' + dest));
  });
  let text = guide.source;
  for (const [from, to] of links) text = text.replaceAll(from, to);
  return text;
}

// Markdown wants a space or punctuation outside of bold text that begins or ends
// with punctuation. Chinese, Japanese and Korean have neither in `**注意：**文字`.
// Asterisks in code and in addresses are not the end.
const bold = {
  name: 'strong',
  level: 'inline',
  tokenizer(source) {
    const match = source.match(/^\*\*(?![\s*])((?:`[^`]*`|\]\([^)]*\)|\](?!\()|[^*`\]])+)(?<!\s)\*\*(?!\*)/);
    if (!match) return;
    const [raw, text] = match;
    return { type: 'strong', raw, text, tokens: this.lexer.inlineTokens(text) };
  },
};

const entities = { amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" };

// These tags stand within a line. The gap goes only where another tag ends or begins one.
const inline = new Set(['a', 'code', 'del', 'em', 'img', 'kbd', 'span', 'strong']);

export function plain(html, gap = '') {
  return html
    .replace(/<\/?(\w+)[^>]*>/g, (_, tag) => (inline.has(tag) ? '' : gap))
    .replace(/&(amp|lt|gt|quot|#39);/g, (_, name) => entities[name]);
}

const rendered = new Map();
export function render(guide) {
  if (rendered.has(guide)) return rendered.get(guide);
  // A translation has the section IDs of the English headings, so links work in every language.
  const originals = guide.lang === defaultLocale ? null : render(guide.english).headings;
  const renderer = new Renderer();
  const slugger = new GithubSlugger();
  const headings = [];
  const anchor = renderer.link;
  renderer.link = function (token) {
    return anchor.call(this, { ...token, href: resolveLink(guide, token.href) });
  };
  renderer.heading = function ({ tokens, depth }) {
    const html = this.parser.parseInline(tokens);
    const text = plain(html);
    const id = originals ? originals[headings.length]?.id : slugger.slug(text);
    headings.push({ id, text, depth });
    return '<h' + depth + ' id="' + id + '">' + html + '</h' + depth + '>';
  };
  const html = new Marked({ renderer }, { extensions: [bold] }).parse(guide.source);
  rendered.set(guide, { html, headings });
  return rendered.get(guide);
}

const show = (heading) =>
  heading ? '“' + '#'.repeat(heading.depth) + ' ' + heading.text + '”' : 'missing';
const problems = Object.keys(sources)
  .filter((name) => name.startsWith(root + 'i18n/'))
  .filter((name) => !sources[root + name.match(/\/i18n\/(?:fr|es|zh|ja|ko)\/(.+)/)?.[1]])
  .map((name) => name.slice('../../../'.length) + ' has no English original');
for (const guide of translations) {
  if (guide.locale === 'zh-Hant') continue;
  const { headings } = render(guide);
  const expected = render(guide.english).headings;
  for (let i = 0; i < Math.max(headings.length, expected.length); i++) {
    if (headings[i]?.depth === expected[i]?.depth) continue;
    problems.push(
      `docs/${guide.file}: heading ${i + 1} is ${show(headings[i])}, in English it is ${show(expected[i])}`,
    );
    break;
  }
}
if (problems.length) throw new Error('Check the translated guides:\n' + problems.join('\n'));
const outdated = new Set(translations.filter((g) => g.outdated).map((g) => 'docs/' + g.file));
if (outdated.size) console.warn('Outdated translations:\n' + [...outdated].join('\n'));
