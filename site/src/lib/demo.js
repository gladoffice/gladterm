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
// Pickers and questions open inside the window.
function unminimize() {
  if (screen.classList.contains('minimized')) $('#demo-min').click();
}
// A title makes it a small window with its own entries in place of a search.
function choose(prompt, options, submit, title) {
  unminimize();
  closing.hidden = true;
  if (picker.hidden) opener = document.activeElement;
  picker.hidden = false;
  const heading = $('.picker strong');
  heading.textContent = title ?? '';
  heading.hidden = !title;
  $('#clear-notifications').hidden = options !== entries;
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
        row.title = name;
      } else row.textContent = name;
      // Messages can run from right to left, paths and code do not.
      if (prompt === messages.findInConversation) row.dir = 'auto';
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
// Like a click outside, the keyboard leaving a picker or a question closes it.
for (const overlay of [picker, $('.closing')])
  overlay.addEventListener('focusout', (e) => {
    if (e.relatedTarget && !overlay.contains(e.relatedTarget)) overlay.hidden = true;
  });
document.addEventListener('pointerdown', (e) => {
  if (!picker.hidden && !picker.contains(e.target)) picker.hidden = true;
  if (!closing.contains(e.target)) closing.hidden = true;
});

// A menu below a button, or where the pointer is. An entry has a label, a
// shortcut or a check mark, and an action. Nothing between entries is a line.
const menu = $('.popup');
let menuOwner;
function popup(owner, pointer, items) {
  menuOwner = owner;
  closing.hidden = true;
  menu.replaceChildren(
    ...items.map((item) => {
      if (!item) return document.createElement('hr');
      const [name, hint, action] = item;
      const row = document.createElement('button');
      row.append(name);
      if (typeof hint === 'boolean') {
        row.setAttribute('role', 'menuitemcheckbox');
        row.setAttribute('aria-checked', String(hint));
        if (hint) row.append($('#menu-check').content.cloneNode(true));
      } else {
        row.setAttribute('role', 'menuitem');
        const key = document.createElement('kbd');
        key.textContent = hint;
        if (hint) row.append(key);
      }
      row.onclick = () => {
        closeMenu();
        action();
      };
      return row;
    }),
  );
  menu.hidden = false;
  const area = $('.window').getBoundingClientRect();
  const from = owner.getBoundingClientRect();
  const x = pointer?.clientX || from.left;
  const y = pointer?.clientY || from.bottom + 4;
  menu.style.left = Math.max(4, Math.min(x - area.left, area.width - menu.offsetWidth - 4)) + 'px';
  menu.style.top = Math.max(4, Math.min(y - area.top, area.height - menu.offsetHeight - 4)) + 'px';
  focus(menu.firstElementChild);
}
function closeMenu() {
  menu.hidden = true;
  if (menuOwner.isConnected) focus(menuOwner);
}
menu.onkeydown = (e) => {
  if (e.key === 'Escape' || e.key === 'Tab') {
    e.preventDefault();
    e.stopPropagation();
    closeMenu();
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    const rows = [...menu.querySelectorAll('button')];
    const step = e.key === 'ArrowDown' ? 1 : -1;
    focus(rows[(rows.indexOf(document.activeElement) + step + rows.length) % rows.length]);
  }
};
document.addEventListener('pointerdown', (e) => {
  if (!menu.contains(e.target)) menu.hidden = true;
});

function showPane(name) {
  if (name === 'running') filesOnly(false);
  else {
    if (name === 'editor') zoom(false);
    $('.' + name).hidden = false;
  }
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
// Like in the app, Worktree lists the tracked files that differ on disk. The text of an
// editor is not saved, and new files are untracked.
function showChanges() {
  const rows = all('.tree [data-changed]').map((file) => {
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
    `Claude Code · ${messages.session} 1 · ${messages.needsApproval} · ~/atlas`,
    () => session('agent'),
    $('#demo-notification').content,
  ],
];
// Opening Notifications marks nothing read. Showing the session of one does, and
// what is read leaves the list.
function markRead() {
  entries = [];
  delete notifications.dataset.unread;
  label(notifications, messages.notifications);
}
click('demo-notifications', () => {
  choose(messages.notifications, entries, null, messages.notifications);
});
click('clear-notifications', () => {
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
  zoom(false);
  $('.editor').hidden = false;
}
// Like in the app, New pane adds the sidebar and changes nothing when it is there.
click('demo-split', () => {
  if ($('.files').hidden) sidebar('files');
});
const panes = $('.panes');
// Zoom gives the session the room of Editor above it. A dock like Files stays. It ends
// with Restore, another tab or layout, or when Editor opens.
function zoom(on) {
  panes.classList.toggle('zoomed', on);
  $('#demo-zoom').textContent = on ? messages.restore : messages.zoom;
}
click('demo-zoom', () => zoom(!panes.classList.contains('zoomed')));
const handles = all('[data-resize]');
// The layout of the demo about panes has Editor above the session.
const above = (name) => name === 'editor' && panes.classList.contains('stacked');
const property = (name) =>
  above(name) ? '--above' : panes.classList.contains('files-only') ? '--wide' : '--' + name;
let usual;
// The demo about files leaves out the session until something asks for it.
function filesOnly(on) {
  if (panes.classList.contains('files-only') === on) return;
  if (on) usual = editor.look();
  panes.classList.toggle('files-only', on);
  editor.show(on ? { view: 'detail' } : usual);
  announceSizes();
}
// The size of a pane and how small and large it may become, in pixels. A pane that starts
// outside these limits keeps its size, so no key moves a divider the wrong way.
function limits(name) {
  const pane = $('.' + name);
  if (above(name)) {
    const total = panes.clientHeight;
    return { total, now: pane.offsetHeight, extra: 0, min: total * 0.2, max: total * 0.7 };
  }
  const total = panes.clientWidth,
    now = pane.offsetWidth;
  // The other pane keeps its room when it is hidden or above the session.
  const other = name === 'files' ? '--editor' : '--files';
  const taken = panes.classList.contains('files-only')
    ? 0
    : (parseFloat(getComputedStyle(screen).getPropertyValue(other)) / 100) * total;
  // Without Files, the style sheet gives half of its width to Editor.
  const extra = name === 'editor' && $('.files').hidden ? taken / 2 : 0;
  return {
    total,
    now,
    extra,
    min: Math.min(145 + extra, now),
    max: Math.max(total - taken - 300 + extra, now),
  };
}
function announceSizes() {
  for (const handle of handles) {
    const name = handle.dataset.resize;
    const { total, now, min, max } = limits(name);
    for (const [key, size] of Object.entries({ now, min, max }))
      handle.setAttribute('aria-value' + key, Math.round((size / total) * 100) || 0);
    handle.setAttribute('aria-orientation', above(name) ? 'horizontal' : 'vertical');
  }
}
function resize(name, size) {
  const { total, extra, min, max } = limits(name);
  const share = (Math.max(min, Math.min(size, max)) - extra) / total;
  screen.style.setProperty(property(name), share * 100 + '%');
  announceSizes();
}
// With the session on the left, a divider sits before the pane it sizes.
const direction = () => (panes.matches('.reverse:not(.files-only)') ? -1 : 1);
for (const handle of handles) {
  const name = handle.dataset.resize,
    pane = $('.' + name);
  handle.onpointerdown = (e) => {
    handle.setPointerCapture(e.pointerId);
    const { clientX: x, clientY: y } = e,
      { offsetWidth: width, offsetHeight: height } = pane;
    handle.onpointermove = (event) =>
      resize(
        name,
        above(name) ? height + event.clientY - y : width + (event.clientX - x) * direction(),
      );
  };
  handle.onlostpointercapture = () => {
    handle.onpointermove = null;
  };
  handle.onkeydown = (e) => {
    const [less, more] = above(name) ? ['ArrowUp', 'ArrowDown'] : ['ArrowLeft', 'ArrowRight'];
    if (e.key !== less && e.key !== more) return;
    e.preventDefault();
    const step = e.key === less ? -16 : 16;
    if (above(name)) resize(name, pane.offsetHeight + step);
    else resize(name, pane.offsetWidth + step * direction());
  };
}
// Closing one pane also changes the width of the other.
const sizes = new ResizeObserver(announceSizes);
for (const handle of handles) sizes.observe($('.' + handle.dataset.resize));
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

const editor = setupEditor({
  $,
  all,
  click,
  choose,
  showPane,
  sidebar,
  toggle,
  focus,
  messages,
  popup,
});
const input = $('.command input'),
  draft = $('.composer textarea');
const log = $('.history'),
  bash = $('.bash-log'),
  thread = $('.messages > div');
const suggestions = [messages.explainFile, messages.projectStart, messages.listFiles];
function showLatest() {
  $('.scrollback').scrollTop = $('.scrollback').scrollHeight;
  $('.messages').scrollTop = $('.messages').scrollHeight;
}
function mode(view) {
  state.view = view;
  $('.terminal').hidden = view === 'chat';
  $('.chat').hidden = view !== 'chat';
  for (const b of all('button[data-mode]')) press(b, b.dataset.mode === view);
  showPane('running');
  showLatest();
  highlight(view === 'chat' ? 'chat' : state.session === 'bash' ? 'session' : 'split');
}
function highlight(choice) {
  state.demo = choice;
  for (const b of all('[data-show]')) press(b, b.dataset.show === choice);
  for (const d of all('[data-details]')) d.hidden = d.dataset.details !== choice;
}
const drafts = { agent: '', bash: '' };
let agentView = 'chat';
function session(next) {
  closing.hidden = true;
  $('.sessions [data-session=' + next + ']').hidden = false;
  if (next !== state.session) zoom(false);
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
  $('.dialog').hidden = !agent || !waiting();
  input.placeholder = agent ? messages.agentPrompt : '';
  const container = agent ? $('.terminal') : $('.scrollback');
  container.append(input.form);
  mode(agent ? agentView : 'terminal');
  if (!agent) focus(input);
}
for (const b of all('button[data-session]'))
  b.onclick = () => {
    session(b.dataset.session);
    if (b.matches('.launcher button')) b.blur();
  };
for (const b of all('button[data-mode]')) b.onclick = () => mode(b.dataset.mode);
click('demo-new', () => session('bash'));
$('.terminal').addEventListener('click', () => {
  if (state.session === 'bash' && window.getSelection().isCollapsed) focus(input);
});
for (const b of all('[data-detach]'))
  b.onclick = () => {
    if (remembered) closeTab(b.dataset.detach, remembered);
    else askToClose(b.dataset.detach);
  };
// The question of the app before it closes the tab of a running session.
const closing = $('.closing');
let remembered;
function askToClose(name) {
  unminimize();
  session(name);
  picker.hidden = true;
  const number = '(PTY) ' + (name === 'agent' ? 1 : 2);
  closing.dataset.closes = name;
  closing.querySelector('b').textContent =
    messages.session + ' ' + number + ' · ' + (name === 'agent' ? 'Claude Code' : 'bash');
  $('#closing-text').textContent = messages.staysRunning.replace('{number}', number);
  closing.querySelector('input').checked = false;
  closing.hidden = false;
  focus($('[data-close=keep]'));
}
function showSession(name) {
  sidebar('sessions');
  focus($('.sessions [data-session=' + name + ']'));
}
function closeTab(name, choice) {
  const chosen = state.demo;
  const other = name === 'agent' ? 'bash' : 'agent';
  const last = $('.' + other + '-tab').hidden;
  if (choice === 'end') $('.sessions [data-session=' + name + ']').hidden = true;
  else if (last) return closeWindow();
  $('.' + name + '-tab').hidden = true;
  session(other);
  // Claude Code resumes its conversation. A new shell starts empty.
  if (choice === 'end' && name === 'bash') {
    bash.replaceChildren();
    drafts.bash = '';
  }
  // The list shows whether the session is still there.
  showSession(other);
  if (chosen === 'session') highlight(chosen);
}
for (const b of all('[data-close]'))
  b.onclick = () => {
    closing.hidden = true;
    const choice = b.dataset.close;
    if (choice === 'cancel') return focus(state.session === 'bash' ? input : $('#demo-new'));
    if (closing.querySelector('input').checked) remembered = choice;
    closeTab(closing.dataset.closes, choice);
  };
click('closing-sessions', () => {
  closing.hidden = true;
  showSession(closing.dataset.closes);
});
// The card about sessions changes the tabs and the list. Another card undoes that.
let before;
const pinned = (pane) => $('[data-pin=' + pane + ']').getAttribute('aria-pressed') === 'true';
function rememberTabs() {
  layouts[state.session] = { files: !$('.files').hidden, editor: !$('.editor').hidden };
  before = {
    hidden: $('.bash-tab').hidden,
    side: Object.keys(sides).find((name) => !sides[name].hidden),
    layouts: structuredClone(layouts),
    shown: layouts[state.session],
  };
}
function restoreSessions() {
  closing.hidden = true;
  remembered = before = undefined;
  for (const row of all('.sessions [data-session]')) row.hidden = false;
}
function restoreTabs() {
  if (!before) return;
  const { hidden, side, shown } = before;
  layouts = before.layouts;
  $('.bash-tab').hidden = hidden;
  $('.agent-tab').hidden = false;
  sidebar(side);
  for (const pane of ['files', 'editor'])
    $('.' + pane).hidden = !(pinned(pane) ? shown : layouts[state.session])[pane];
  restoreSessions();
}
function showDemo(key) {
  if ($('.window').hidden) $('.restore button').click();
  unminimize();
  if (key === 'session') {
    if (!before) rememberTabs();
  } else restoreTabs();
  session(key === 'session' ? 'bash' : 'agent');
  const tools = key === 'split' || key === 'files';
  if (tools) split();
  zoom(false);
  panes.classList.toggle('stacked', key === 'split');
  announceSizes();
  mode(key === 'chat' || key === 'files' ? 'chat' : 'terminal');
  if (key === 'files') editor.openAt('src/city.rs', 1);
  filesOnly(key === 'files');
  if (narrow.matches && tools) showPane('files');
  highlight(key);
  if (key === 'session') askToClose('bash');
  screen.scrollIntoView({ block: 'nearest' });
}
for (const b of all('[data-show]')) b.onclick = () => showDemo(b.dataset.show);

function restoreLayout() {
  picker.hidden = true;
  if (screen.classList.contains('maximized')) maximize();
  for (const prop of ['--files', '--editor', '--above', '--wide', '--zoom']) screen.style.removeProperty(prop);
  panes.classList.remove('reverse');
  press($('[data-pin="files"]'), true);
  press($('[data-pin="editor"]'), true);
  showDemo('chat');
  restoreSessions();
  editor.show({ view: 'list', folder: '' });
  split();
  layouts = initialLayouts();
  $('.bash-tab').hidden = true;
  showPane('running');
}
click('restore-layout', restoreLayout);
function append(parent, text, className = '') {
  const block = document.createElement('div');
  block.className = className;
  block.textContent = text;
  parent.append(block);
}
function say(template, text) {
  const message = $(template).content.firstElementChild.cloneNode(true);
  message.querySelector('.question, .reply').textContent = text;
  message.querySelector('.source').textContent = text;
  thread.append(message);
}
// Whether the agent has added Lima to src/main.rs.
const edited = () => !!$('.tree [data-changed]');
function ask(question) {
  if (!question) return;
  const normalized = question.toLowerCase();
  const sample = suggestions.find((text) => text.toLowerCase() === normalized);
  let answer = messages.fallbackReply;
  if (sample === messages.projectStart || (!sample && /start|entry|cargo/i.test(question))) {
    answer = edited() ? messages.projectStartReplyWithLima : messages.projectStartReply;
  } else if (sample === messages.listFiles || (!sample && /list|project files/i.test(question))) {
    answer = editor.list('');
  } else if (sample === messages.explainFile || (!sample && /explain|file|quote/i.test(question))) {
    answer = editor.path() + ' · ' + editor.describe();
  }
  say('#demo-you', question);
  say('#demo-claude', answer);
  append(log, question, 'question');
  append(log, answer, 'entry reply');
  showLatest();
}

// The permission request at the end of the conversation. Nothing is chosen in
// advance, and Chat sends no message before it is answered.
const request = $('.ask');
const waiting = () => 'pending' in state;
function answerRequest(choice) {
  delete state.pending;
  markRead();
  request.remove();
  $('.dialog').hidden = true;
  thread.lastElementChild.remove();
  thread.append($('#chat-' + choice).content.cloneNode(true));
  log.append($('#terminal-' + choice).content.cloneNode(true));
  if (choice === 'yes')
    editor.write('src/main.rs', (text) =>
      text.replace(/^.*"Oslo".*$/m, (line) => line + '\n' + tour.dataset.added),
    );
  $('.ready').textContent = $('.sessions [data-session=agent] em').textContent = messages.ready;
  $('.compose-tools small').textContent = messages.enterToSend;
  showLatest();
  focus(state.view === 'chat' ? draft : input);
}
request.onsubmit = (e) => {
  e.preventDefault();
  const choice = new FormData(request).get('permission');
  if (choice) answerRequest(choice);
  else focus(request.querySelector('input'));
};
for (const b of all('button[data-answer]')) b.onclick = () => answerRequest(b.dataset.answer);
for (const area of [request, $('.dialog')])
  area.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && picker.hidden) {
      e.stopPropagation();
      answerRequest('no');
    } else if (['1', '2'].includes(e.key)) {
      if (area === request) request.permission[e.key - 1].click();
      else answerRequest(e.key === '1' ? 'yes' : 'no');
    } else if (area !== request && ['ArrowDown', 'ArrowUp'].includes(e.key)) {
      e.preventDefault();
      focus(area.querySelector('button:not(.current)'));
    }
  });

// The arrow points at the answer that Enter gives.
$('.dialog').addEventListener('focusin', (e) => {
  for (const b of $('.dialog').querySelectorAll('button')) b.classList.toggle('current', b === e.target);
});

async function copyText(button, text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    return; // The browser can refuse access to the clipboard.
  }
  if (button.classList.contains('copied')) return;
  const name = button.getAttribute('aria-label');
  label(button, messages.copied);
  button.classList.add('copied');
  setTimeout(() => {
    label(button, name);
    button.classList.remove('copied');
  }, 1400);
}
function openPath(e) {
  const button = e.target.closest('[data-open]');
  if (button) editor.openAt(button.dataset.open, Number(button.dataset.line));
}
log.addEventListener('click', openPath);
thread.addEventListener('click', (e) => {
  openPath(e);
  const button = e.target.closest('button');
  if (!button) return;
  const message = button.closest('.message');
  const source = message.querySelector('.source');
  const { fold, copy, copyMessage, quote, source: raw } = button.dataset;
  if (fold != null) {
    const open = button.getAttribute('aria-expanded') !== 'true';
    button.setAttribute('aria-expanded', String(open));
    message.lastElementChild.hidden = !open;
  } else if (raw != null) {
    const folded = message.querySelector('[data-fold][aria-expanded=false]');
    if (folded) folded.click();
    source.hidden = !toggle(button);
    label(button, source.hidden ? messages.source : messages.preview);
    source.previousElementSibling.hidden = !source.hidden;
  } else if (copy != null) copyText(button, copy);
  else if (copyMessage != null) copyText(button, source.textContent);
  else if (quote != null) insertQuote(e, source.textContent);
});

// Every coding agent opens the one that the demo has.
const agents = new Set(
  `agy aider amp antigravity auggie autohand bob claude cline codebuddy codex copilot cortex
  crow-cli cursor cursor-agent devin dimcode dirac droid dsh fast-agent freehand gemini goose
  grok harn hermes junie kilo kimchi kimi kiro kiro-cli letta maki minion-code muse nova
  opencode pi qoder qodercli qwen stakpak vibe vtcode`.split(/\s+/),
);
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
    get 'git status'() {
      const files = all('.tree :is([data-changed], [data-created])').map(
        (file) => ('changed' in file.dataset ? 'Changed: ' : 'Untracked: ') + file.dataset.path,
      );
      return 'On branch main\n' + (files.join('\n') || 'Working tree clean');
    },
    'cargo run':
      'Paris: 48.86, 2.35\nTokyo: 35.68, 139.69\nOslo: 59.91, 10.75' +
      (edited() ? '\nLima: -12.05, -77.04' : ''),
    help: 'Demo commands\npwd    ls    ls src    cat src/main.rs\ncargo run    git status    clear    claude',
  };
  if (output === bash && agents.has(action)) {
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
// Like in the app, a quote goes where the caret is and keeps the draft, and the
// Enter that chose Quote does not also send it.
let quoted = -Infinity;
function insertQuote(event, text) {
  const { selectionStart, selectionEnd, selectionDirection } = draft;
  const caret = selectionDirection === 'backward' ? selectionStart : selectionEnd;
  draft.setRangeText('> ' + text.replaceAll('\n', '\n> ') + '\n', caret, caret, 'end');
  focus(draft);
  if (!event.detail) quoted = event.timeStamp;
}
function send() {
  if (waiting()) return focus(request.querySelector('input'));
  if (!draft.value.trim()) return focus(draft);
  ask(draft.value.trim());
  compose('');
}
click('send', send);
click('suggest', () =>
  choose(
    messages.sampleQuestion,
    suggestions.map((q) => [q, () => compose(q)]),
  ),
);
// Quote is there while text of the conversation is selected.
function selected() {
  const selection = getSelection();
  return thread.contains(selection.anchorNode) ? selection.toString().trim() : '';
}
document.addEventListener('selectionchange', () => {
  $('#quote').hidden = !selected();
});
// A press on the button would clear the selection.
$('#quote').onmousedown = (e) => e.preventDefault();
click('quote', (e) => {
  const text = selected();
  if (text) insertQuote(e, text);
});
click('copy', () => copyText($('#copy'), draft.value || all('.messages .source').at(-1).textContent));
click('find-in-conversation', () =>
  choose(
    messages.findInConversation,
    // The newest message comes first, like in the search window.
    all('.messages :is(.question, .reply)')
      .reverse()
      .map((message) => [
        message.nextElementSibling.textContent,
        () => {
          const fold = message.closest('.message').querySelector('[data-fold]');
          if (fold.getAttribute('aria-expanded') === 'false') fold.click();
          focus(fold);
          // Source takes the place of the message.
          (message.hidden ? message.nextElementSibling : message).scrollIntoView({
            block: 'nearest',
          });
          // The start of a long message can still be out of view.
          fold.scrollIntoView({ block: 'nearest' });
        },
      ]),
  ),
);
$('.ready').onclick = () =>
  choose(messages.agentInfo, [
    [messages.showTerminal, () => mode('terminal')],
    [messages.tryQuestion, () => $('#suggest').click()],
  ]);
// Tab takes the suggestion like in the app, but not when Tab brought the focus here.
let tabbed = false,
  passing = false;
document.addEventListener('keydown', (e) => (tabbed = e.key === 'Tab'), true);
document.addEventListener('pointerdown', () => (tabbed = passing = false), true);
draft.onfocus = () => (passing = tabbed);
draft.oninput = () => (passing = false);
draft.onkeydown = (e) => {
  if (e.isComposing) return;
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    if (!e.repeat && e.timeStamp - quoted > 400) send();
  }
  if (e.key === 'Tab' && !draft.value && !e.shiftKey && !waiting() && !passing) {
    e.preventDefault();
    compose(suggestions[0]);
  }
};

function maximize() {
  unminimize();
  const full = screen.classList.toggle('maximized');
  label($('#demo-max'), full ? messages.restoreDown : messages.maximizeWindow);
  document.documentElement.classList.toggle('demo-full', full);
  // The window covers the page. Keep Tab from reaching what is behind it.
  for (const covered of document.querySelectorAll('.skip, .mast, main > :not(#tour), .explore, footer'))
    covered.inert = full;
}
function closeWindow() {
  unminimize();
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
  closing.hidden = true;
  screen.classList.toggle('minimized');
  label(
    $('#demo-min'),
    screen.classList.contains('minimized') ? messages.restoreWindow : messages.minimizeWindow,
  );
});
click('demo-max', maximize);
const fontSize = () =>
  choose(
    messages.fontSize,
    [90, 100, 110, 125].map((value) => [
      value + '%',
      () => screen.style.setProperty('--zoom', value / 100),
    ]),
  );
click('demo-settings', () =>
  choose(messages.settings, [
    [messages.switchColors, colors],
    [messages.fontSize, fontSize],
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
    [messages.fontSize, fontSize],
    [messages.switchColors, colors],
  ]),
);
document.addEventListener('keydown', (e) => {
  if (e.isComposing) return;
  if (e.key === 'Escape') {
    if (!picker.hidden) dismiss();
    else if (!closing.hidden) $('[data-close=cancel]').click();
    else if (screen.classList.contains('maximized')) maximize();
  }
  if (screen.contains(e.target) && state.session === 'agent' && e.key === 'F6') {
    e.preventDefault();
    if (!picker.hidden || !closing.hidden || !menu.hidden) return;
    mode(state.view === 'chat' ? 'terminal' : 'chat');
    focus(state.view === 'chat' ? draft : waiting() ? $('.dialog .current') : input);
  }
});
