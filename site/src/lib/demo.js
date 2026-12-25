import library from '../../../native-ui/src/theme/builtins.json';
import { setupEditor } from './demo-editor.js';
import { setSleeping } from './mascot.js';

const tour = document.querySelector('#tour');
const messages = JSON.parse(tour.dataset.messages);
const $ = (selector) => tour.querySelector(selector);
const all = (selector) => [...tour.querySelectorAll(selector)];
const click = (id, action) => {
  $('#' + id).onclick = action;
};
const screen = $('.screen');
const state = screen.dataset;
const narrow = matchMedia('(max-width: 760px)');
const focus = (el) => el.focus({ preventScroll: true });
function label(button, text) {
  button.title = text;
  button.setAttribute('aria-label', text);
}
function press(button, on) {
  button.setAttribute('aria-pressed', String(on));
}
function toggle(button) {
  const on = button.getAttribute('aria-pressed') !== 'true';
  press(button, on);
  return on;
}

const palette = library.find(([id]) => id === 'gladterm')[1];
for (const mode of ['dark', 'light']) {
  const { editor } = palette[mode];
  for (const [name, value] of Object.entries(editor.syntax))
    screen.style.setProperty('--' + name + '-' + mode, value);
}
function colors() {
  state.color = state.color === 'dark' ? 'light' : 'dark';
  label(
    $('#demo-colors'),
    state.color === 'dark' ? messages.useLightColors : messages.useDarkColors,
  );
}
click('demo-colors', colors);

// One keyboard-accessible picker for commands, paths and local searches.
const picker = $('.picker'),
  query = $('.picker input'),
  results = $('.matches');
let opener;
function dismiss() {
  picker.hidden = true;
  if (opener?.isConnected) focus(opener);
}
// A title makes it a small window with its own entries in place of a search.
function choose(prompt, options, submit, title) {
  if (picker.hidden) opener = document.activeElement;
  picker.hidden = false;
  const heading = $('.picker strong');
  heading.textContent = title ?? '';
  heading.hidden = $('#clear-notifications').hidden = !title;
  query.hidden = !!title;
  query.placeholder = prompt;
  query.value = '';
  label(query, prompt);
  function filter() {
    results.replaceChildren();
    const text = query.value.trim();
    const items = submit
      ? submit(text)
      : options.filter(([name]) => name.toLowerCase().includes(text.toLowerCase()));
    for (const [name, action, content] of items) {
      const row = document.createElement('button');
      if (content) {
        row.append(content.cloneNode(true));
        label(row, name);
        row.classList.toggle('unread', 'unread' in notifications.dataset);
      } else row.textContent = name;
      row.disabled = !action;
      row.onclick = () => {
        dismiss();
        action();
      };
      results.append(row);
    }
    if (!items.length && !title) results.textContent = messages.noMatches;
  }
  query.oninput = filter;
  picker.onkeydown = (e) => {
    if (e.isComposing) return;
    if (e.key === 'Enter' && e.target === query) {
      e.preventDefault();
      results.querySelector('button')?.click();
    }
    if (['ArrowDown', 'ArrowUp'].includes(e.key)) {
      e.preventDefault();
      const rows = [query, ...all('.matches button:enabled')].filter((row) => !row.hidden);
      rows[
        (rows.indexOf(e.target) + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length
      ]?.focus();
    }
  };
  filter();
  focus(title ? (results.firstElementChild ?? $('#dismiss')) : query);
}
click('dismiss', dismiss);
document.addEventListener('pointerdown', (e) => {
  if (!picker.hidden && !picker.contains(e.target)) picker.hidden = true;
});

function showPane(name) {
  if (name !== 'running') $('.' + name).hidden = false;
  state.pane = name;
  for (const button of all('button[data-pane]')) press(button, button.dataset.pane === name);
}
for (const button of all('button[data-pane]')) button.onclick = () => showPane(button.dataset.pane);
const notifications = $('#demo-notifications');
const sides = {
  files: $('.explorer'),
  sessions: $('.sessions'),
  git: $('.git'),
};
// The files with edits, as Git would list them.
function showChanges() {
  const rows = all('.tree [data-draft]').map((file) => {
    const row = document.createElement('button');
    row.textContent = 'M  ' + file.textContent.trim();
    row.onclick = () => file.click();
    return row;
  });
  $('.worktree').replaceChildren(...(rows.length ? rows : [messages.clean]));
}
click('refresh-git', () => {
  showChanges();
  $('.commits').scrollTop = $('.worktree').scrollTop = 0;
});
for (const b of all('[data-git]'))
  b.onclick = () => {
    const history = b.dataset.git === 'history';
    $('.commits').hidden = !history;
    $('.worktree').hidden = history;
    for (const other of all('[data-git]')) press(other, other === b);
    showChanges();
  };
function sidebar(side) {
  showPane('files');
  for (const [name, view] of Object.entries(sides)) view.hidden = name !== side;
  if (side === 'git') showChanges();
  for (const b of all('[data-side]')) press(b, b.dataset.side === side);
}
for (const b of all('[data-side]')) b.onclick = () => sidebar(b.dataset.side);
click('pty', () => sidebar('sessions'));
let entries = [
  [
    `Claude Code · ${messages.session} 1 · ${messages.completed} · ~/atlas`,
    () => session('agent'),
    $('#demo-notification').content,
  ],
];
// Opening Notifications marks nothing read. Showing the session of one does.
function markRead() {
  delete notifications.dataset.unread;
  label(notifications, messages.notifications);
}
click('demo-notifications', () => {
  choose(messages.notifications, entries, null, messages.notifications);
});
click('clear-notifications', () => {
  entries = [];
  markRead();
  results.replaceChildren();
  focus($('#dismiss'));
});
const tools = $('#demo-tools');
const openGuide = (part) => () => location.assign(tools.dataset.guide + part);
tools.onclick = () =>
  choose(messages.tools, [
    [messages.screenshot, openGuide('#save-a-screenshot')],
    [messages.pickColor, openGuide('#pick-a-color')],
  ]);
const initialLayouts = () => ({
  agent: { files: true, editor: true },
  bash: { files: false, editor: false },
});
let layouts = initialLayouts();
for (const b of all('[data-pin]'))
  b.onclick = () => {
    const pinned = toggle(b),
      pane = b.dataset.pin;
    if (pinned) layouts.agent[pane] = layouts.bash[pane] = true;
  };
for (const b of all('[data-hide]'))
  b.onclick = () => {
    $('.' + b.dataset.hide).hidden = true;
    showPane('running');
  };
function split() {
  sidebar('files');
  $('.editor').hidden = false;
}
click('demo-split', () => {
  if ($('.files').hidden || $('.editor').hidden) split();
  else {
    $('.files').hidden = $('.editor').hidden = true;
    showPane('running');
  }
});
const panes = $('.panes');
const handles = all('[data-resize]');
function announceSizes() {
  const style = getComputedStyle(screen);
  for (const handle of handles) {
    const size = parseFloat(style.getPropertyValue('--' + handle.dataset.resize));
    handle.setAttribute('aria-valuenow', Math.round(size));
  }
}
function resize(name, width) {
  const total = panes.clientWidth;
  const other = name === 'files' ? $('.editor') : $('.files');
  const limit = total - other.offsetWidth - 300;
  screen.style.setProperty(
    '--' + name,
    (Math.max(145, Math.min(width, limit)) / total) * 100 + '%',
  );
  announceSizes();
}
// With the session on the left, a divider sits before the pane it sizes.
const direction = () => (panes.classList.contains('reverse') ? -1 : 1);
for (const handle of handles) {
  const name = handle.dataset.resize,
    pane = $('.' + name);
  handle.onpointerdown = (e) => {
    handle.setPointerCapture(e.pointerId);
    const x = e.clientX,
      width = pane.offsetWidth;
    handle.onpointermove = (event) => resize(name, width + (event.clientX - x) * direction());
  };
  handle.onlostpointercapture = () => {
    handle.onpointermove = null;
  };
  handle.onkeydown = (e) => {
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      resize(name, pane.offsetWidth + (e.key === 'ArrowLeft' ? -16 : 16) * direction());
    }
  };
}
announceSizes();
const grip = $('#move-pane');
let dragged = false;
grip.onpointerdown = (event) => {
  if (event.button !== 0) return;
  dragged = false;
  grip.setPointerCapture(event.pointerId);
  grip.onpointermove = (move) => {
    if (Math.abs(move.clientX - event.clientX) < 5 && !dragged) return;
    dragged = true;
    const box = panes.getBoundingClientRect();
    panes.dataset.side = move.clientX < box.left + box.width / 2 ? 'left' : 'right';
  };
};
grip.onpointerup = () => {
  if (panes.dataset.side) panes.classList.toggle('reverse', panes.dataset.side === 'left');
};
grip.onlostpointercapture = () => {
  grip.onpointermove = null;
  delete panes.dataset.side;
};
grip.onclick = (event) => {
  if (!dragged || !event.detail) panes.classList.toggle('reverse');
};

const editor = setupEditor({ $, all, click, choose, showPane, sidebar, toggle, focus, messages });
const input = $('.command input'),
  draft = $('.composer textarea');
const log = $('.history'),
  bash = $('.bash-log'),
  history = [];
const suggestions = [messages.explainFile, messages.projectStart, messages.listFiles];
function mode(view) {
  state.view = view;
  $('.terminal').hidden = view === 'chat';
  $('.chat').hidden = view !== 'chat';
  for (const b of all('button[data-mode]')) press(b, b.dataset.mode === view);
  showPane('running');
  $('.scrollback').scrollTop = $('.scrollback').scrollHeight;
  $('.messages').scrollTop = $('.messages').scrollHeight;
  const choice = view === 'chat' ? 'chat' : state.session === 'bash' ? 'session' : 'split';
  for (const b of all('[data-show]')) press(b, b.dataset.show === choice);
  for (const d of all('[data-details]')) d.hidden = d.dataset.details !== choice;
}
const drafts = { agent: '', bash: '' };
let agentView = 'terminal';
function session(next) {
  if (state.session === 'agent') agentView = state.view;
  drafts[state.session] = input.value;
  input.value = drafts[next];
  for (const b of all('[data-pin]')) {
    const pane = b.dataset.pin;
    const panel = $('.' + pane);
    layouts[state.session][pane] = !panel.hidden;
    if (b.getAttribute('aria-pressed') !== 'true') panel.hidden = !layouts[next][pane];
  }
  state.session = next;
  const agent = next === 'agent';
  if (agent) markRead();
  $('.' + next + '-tab').hidden = false;
  $('.modes').hidden = log.hidden = $('.agent-status').hidden = !agent;
  bash.hidden = agent;
  $('#pty').textContent = agent ? 'PTY 1' : 'PTY 2';
  input.placeholder = agent ? messages.agentPrompt : '';
  const container = agent ? $('.terminal') : $('.scrollback');
  container.append(input.form);
  mode(agent ? agentView : 'terminal');
  if (!agent) focus(input);
}
for (const b of all('button[data-session]')) b.onclick = () => session(b.dataset.session);
for (const b of all('button[data-mode]')) b.onclick = () => mode(b.dataset.mode);
click('demo-new', () => session('bash'));
$('.terminal').addEventListener('click', () => {
  if (state.session === 'bash' && window.getSelection().isCollapsed) focus(input);
});
for (const b of all('[data-detach]'))
  b.onclick = () => {
    const other = b.dataset.detach === 'agent' ? 'bash' : 'agent';
    if ($('.' + other + '-tab').hidden) closeWindow();
    else {
      b.parentElement.hidden = true;
      session(other);
    }
  };
function showDemo(key) {
  if ($('.window').hidden) $('.restore button').click();
  if (screen.classList.contains('minimized')) $('#demo-min').click();
  session(key === 'session' ? 'bash' : 'agent');
  if (key === 'split') split();
  mode(key === 'chat' ? 'chat' : 'terminal');
  if (narrow.matches && key === 'split') showPane('files');
  screen.scrollIntoView({ block: 'nearest' });
}
for (const b of all('[data-show]')) b.onclick = () => showDemo(b.dataset.show);

function restoreLayout() {
  picker.hidden = true;
  if (screen.classList.contains('maximized')) maximize();
  for (const prop of ['--files', '--editor', '--zoom']) screen.style.removeProperty(prop);
  panes.classList.remove('reverse');
  announceSizes();
  press($('[data-pin="files"]'), true);
  press($('[data-pin="editor"]'), true);
  showDemo('split');
  layouts = initialLayouts();
  $('.bash-tab').hidden = true;
  showPane('running');
}
click('restore-layout', restoreLayout);
click('explore-files', () => {
  restoreLayout();
  if (narrow.matches) showPane('files');
  screen.scrollIntoView({ block: 'nearest' });
});
function append(parent, text, className = '') {
  const block = document.createElement('div');
  block.className = className;
  block.textContent = text;
  parent.append(block);
}
function ask(question) {
  if (!question) return;
  history.push(question);
  const normalized = question.toLowerCase();
  const sample = suggestions.find((text) => text.toLowerCase() === normalized);
  let answer = messages.fallbackReply;
  if (sample === messages.projectStart || (!sample && /start|entry|cargo/i.test(question))) {
    answer = messages.projectStartReply;
  } else if (sample === messages.listFiles || (!sample && /list|project files/i.test(question))) {
    answer = editor.list('');
  } else if (sample === messages.explainFile || (!sample && /explain|file|quote/i.test(question))) {
    answer = editor.path() + ' · ' + editor.describe();
  }
  $('.welcome').hidden = true;
  append($('.messages'), question, 'question');
  append($('.messages'), answer, 'reply');
  append(log, question, 'question');
  append(log, answer, 'reply');
  $('.messages').scrollTop = $('.messages').scrollHeight;
  $('.scrollback').scrollTop = $('.scrollback').scrollHeight;
}
$('.command').onsubmit = (e) => {
  e.preventDefault();
  const command = input.value.trim();
  const output = state.session === 'agent' ? log : bash;
  if (!command && output === log) return;
  input.value = '';
  if (output === bash) {
    const line = document.createElement('div');
    line.append($('.command .bash-prompt').cloneNode(true), command);
    bash.append(line);
  }
  const [action, ...args] = command.split(/\s+/);
  const path = args.join(' ').replace(/^\.\//, '').replace(/\/$/, '');
  const answers = {
    pwd: output === bash ? '/home/tom' : '/home/demo/atlas',
    'git status': 'On branch main\nWorking tree clean',
    'cargo run': 'Paris: 48.86, 2.35\nTokyo: 35.68, 139.69\nOslo: 59.91, 10.75',
    help: 'Demo commands\npwd    ls    ls src    cat src/main.rs\ncargo run    git status    clear    claude',
  };
  if (command === 'claude') {
    session('agent');
    return;
  }
  if (command === 'clear') {
    output.replaceChildren();
    return;
  }
  if (action === 'ls' || action === 'cat' || Object.hasOwn(answers, command)) {
    if (output === log) append(log, command, 'question');
    append(
      output,
      action === 'ls' ? editor.list(path) : action === 'cat' ? editor.read(path) : answers[command],
    );
  } else if (output === log) ask(command);
  else if (command) append(output, 'bash: ' + action + ': command not found');
  $('.scrollback').scrollTop = $('.scrollback').scrollHeight;
};
function compose(text) {
  draft.value = text;
  focus(draft);
}
function send() {
  ask(draft.value.trim() || suggestions[0]);
  compose('');
}
click('send', send);
click('suggest', () =>
  choose(
    messages.sampleQuestion,
    suggestions.map((q) => [q, () => compose(q)]),
  ),
);
click('history', () =>
  choose(
    messages.messageHistory,
    [...history].reverse().map((q) => [q, () => compose(q)]),
  ),
);
click('quote', () =>
  compose(
    draft.value +
      (draft.value ? '\n' : '') +
      '> ' +
      editor.path() +
      '\n> ' +
      editor.excerpt().replaceAll('\n', '\n> ') +
      '\n',
  ),
);
click('copy', async () => {
  const text = draft.value || $('.reply:last-child')?.textContent || suggestions[0];
  try {
    await navigator.clipboard.writeText(text);
    $('#copy').textContent = messages.copied;
    setTimeout(() => ($('#copy').textContent = messages.copy), 1400);
  } catch {
    compose(text);
    draft.select();
  }
});
click('find-in-conversation', () =>
  choose(
    messages.findInConversation,
    // The newest message comes first, like in the search window.
    all('.messages :is(.question, .reply)')
      .reverse()
      .map((message) => [
        message.textContent,
        () => message.scrollIntoView({ block: 'nearest' }),
      ]),
  ),
);
$('.ready').onclick = () =>
  choose(messages.agentInfo, [
    [messages.showTerminal, () => mode('terminal')],
    [messages.tryQuestion, () => $('#suggest').click()],
  ]);
draft.onkeydown = (e) => {
  if (e.isComposing) return;
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    send();
  }
  if (e.key === 'Tab' && !draft.value && !e.shiftKey) {
    e.preventDefault();
    compose(suggestions[0]);
  }
};

function maximize() {
  if (screen.classList.contains('minimized')) $('#demo-min').click();
  const full = screen.classList.toggle('maximized');
  label($('#demo-max'), full ? messages.restoreDown : messages.maximizeWindow);
  document.documentElement.classList.toggle('demo-full', full);
}
function closeWindow() {
  if (screen.classList.contains('minimized')) $('#demo-min').click();
  if (screen.classList.contains('maximized')) maximize();
  $('.window').hidden = true;
  setSleeping(true);
  $('.restore').hidden = false;
  $('.restore span').textContent = messages.sessionRunning.replace(
    '{number}',
    state.session === 'agent' ? '1' : '2',
  );
  focus($('.restore button'));
}
$('.restore button').onclick = () => {
  $('.window').hidden = false;
  setSleeping(false);
  $('.restore').hidden = true;
  focus($('#demo-close'));
};
click('demo-close', closeWindow);
click('demo-min', () => {
  screen.classList.toggle('minimized');
  label(
    $('#demo-min'),
    screen.classList.contains('minimized') ? messages.restoreWindow : messages.minimizeWindow,
  );
});
click('demo-max', maximize);
const zoom = () =>
  choose(
    messages.zoom,
    [90, 100, 110, 125].map((value) => [
      value + '%',
      () => screen.style.setProperty('--zoom', value / 100),
    ]),
  );
click('demo-zoom', zoom);
click('demo-settings', () =>
  choose(messages.settings, [
    [messages.switchColors, colors],
    [messages.zoom, zoom],
    [messages.wordWrap, () => $('#wrap').click()],
    [messages.restoreLayout, restoreLayout],
  ]),
);
click('demo-search', () =>
  choose(messages.search, [
    ...editor.results(),
    [messages.showSplitPanes, split],
    [messages.restoreLayout, restoreLayout],
    [messages.showSessions, () => sidebar('sessions')],
    [messages.openBash, () => session('bash')],
    [
      messages.chatWithClaude,
      () => {
        session('agent');
        mode('chat');
      },
    ],
    [messages.zoom, zoom],
    [messages.switchColors, colors],
  ]),
);
document.addEventListener('keydown', (e) => {
  if (e.isComposing) return;
  if (e.key === 'Escape') {
    if (!picker.hidden) dismiss();
    else if (screen.classList.contains('maximized')) maximize();
  }
  if (screen.contains(e.target) && state.session === 'agent' && e.key === 'F6') {
    e.preventDefault();
    mode(state.view === 'chat' ? 'terminal' : 'chat');
    focus(state.view === 'chat' ? draft : input);
  }
});
mode('terminal');
