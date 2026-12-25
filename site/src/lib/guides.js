import { posix } from 'node:path';
import { Marked, Renderer } from 'marked';
import GithubSlugger from 'github-slugger';
import { repo, url } from './links';

const sources = import.meta.glob('../../../docs/**/*.md', {
  eager: true,
  query: '?raw',
  import: 'default',
});
export const sections = [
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
        'Install and update',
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
      [
        'alpha-notes',
        'Preview notes',
        'Check what is new in the current GladTerm release, try the main terminal and Chat workflows and review known limitations before upgrading.',
      ],
      [
        'daily',
        'GladTerm Daily',
        'Install a separate GladTerm Daily profile for everyday Linux sessions and keep its workspaces and settings separate from development builds.',
      ],
      [
        'wezterm',
        'Moving from WezTerm to GladTerm',
        'Move a WezTerm workflow to GladTerm by porting Lua scripts, key bindings, window events and CLI commands. Check what works differently.',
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
function link(id) {
  return url('docs/' + (id === 'guide/README' ? '' : id.replace(/\/README$/, '') + '/'));
}
export const guides = sections.flatMap(([group, entries]) =>
  entries.map(([id, title, description]) => ({
    id,
    group,
    title,
    description,
    href: link(id),
    source: sources['../../../docs/' + id + '.md'],
  })),
);

function resolveLink(guide, href) {
  if (/^([a-z]+:|\/)/i.test(href)) return href;
  const [path, fragment] = href.split('#');
  const file = path
    ? posix.join('docs', posix.dirname(guide.id), path)
    : 'docs/' + guide.id + '.md';
  const target = guides.find((g) => file === 'docs/' + g.id + '.md');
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

const entities = { amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" };

export function plain(html, gap = '') {
  return html
    .replace(/<[^>]+>/g, gap)
    .replace(/&(amp|lt|gt|quot|#39);/g, (_, name) => entities[name]);
}

export function render(guide) {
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
    const id = slugger.slug(text);
    if (depth === 2) headings.push({ id, text });
    return '<h' + depth + ' id="' + id + '">' + html + '</h' + depth + '>';
  };
  const html = new Marked({ renderer }).parse(guide.source);
  return { html, headings };
}
