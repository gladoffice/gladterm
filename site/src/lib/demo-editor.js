import { tokenize } from './highlight.js';

const types = {
  rs: 'Rust',
  toml: 'TOML',
  json: 'JSON',
  ts: 'TypeScript',
  lua: 'Lua',
  py: 'Python',
  sh: 'Shell',
  yml: 'YAML',
  svg: 'SVG',
  html: 'HTML',
  css: 'CSS',
  csv: 'CSV',
  md: 'Markdown',
  lock: 'TOML',
};
function highlight(line, text) {
  for (const [part, kind] of tokenize(text)) {
    const span = kind ? document.createElement('span') : document.createTextNode(part);
    if (kind) {
      span.className = kind;
      span.textContent = part;
    }
    line.append(span);
  }
}
export function setupEditor({ $, all, click, choose, showPane, sidebar, toggle, focus, messages, popup }) {
  const tree = $('.tree'),
    area = $('.code textarea'),
    lines = $('.lines');
  const rows = () => all('.tree button');
  const folders = () => all('.tree [aria-expanded]');
  const files = () => all('.tree [data-source]');
  const isFolder = (row) => row.hasAttribute('aria-expanded');
  const path = (row) => row.dataset.path;
  const node = (key) => rows().find((row) => path(row) === key);
  const text = (row) => row.dataset.draft ?? row.dataset.source;
  let current = $('.tree [aria-current]'),
    selected = current;
  let hiddenFiles = true;
  // One of icon, list and detail, as in the app.
  let view = 'list';
  let root = '',
    position = 0;
  const visited = [''];
  const parent = (key) => key.split('/').slice(0, -1).join('/');
  function info(row) {
    selected.removeAttribute('aria-current');
    selected = row;
    row.setAttribute('aria-current', 'true');
    const folder = isFolder(row);
    measure(row);
    $('#permissions').textContent = folder
      ? 'drwxr-xr-x  0755'
      : path(row).endsWith('.sh')
        ? '-rwxr-xr-x  0755'
        : '-rw-r--r--  0644';
    $('#file-size').textContent = folder ? '' : row.dataset.size;
  }
  // The size of a folder is the number of its entries.
  function measure(row) {
    const size = isFolder(row)
      ? rows().filter((other) => parent(path(other)) === path(row)).length
      : new TextEncoder().encode(text(row)).length;
    row.dataset.size = isFolder(row)
      ? size === 1
        ? messages.item
        : messages.items.replace('{number}', String(size))
      : size >= 1024
        ? (size / 1024).toFixed(1) + ' KiB'
        : size + ' B';
  }
  function render() {
    const covered = [];
    for (const row of rows()) {
      const key = path(row);
      row.hidden =
        (root && !key.startsWith(root + '/')) ||
        (!hiddenFiles && /(^|\/)\./.test(key)) ||
        (view === 'icon' ? parent(key) !== root : covered.some((p) => key.startsWith(p + '/')));
      if (row.hidden) continue;
      measure(row);
      row.style.paddingLeft =
        5 + 14 * (key.split('/').length - (root ? root.split('/').length : 0) - 1) + 'px';
      if (row.getAttribute('aria-expanded') === 'false') covered.push(key);
    }
    for (const field of all('.address[data-folder]'))
      field.textContent = '~/atlas' + (root ? '/' + root : '');
    $('#collapse').disabled = view === 'icon' || !folders().some(
      (row) => !row.hidden && row.getAttribute('aria-expanded') === 'true',
    );
    $('#tree-back').disabled = position === 0;
    $('#tree-forward').disabled = position === visited.length - 1;
    $('#tree-up').disabled = !root;
    const first = rows().find((row) => !row.hidden);
    if (selected.hidden && first) info(first);
  }
  function show({ view: next, folder = root }) {
    let row = selected;
    view = $('.explorer').dataset.view = next;
    tree.scrollLeft = 0;
    navigate(folder);
    // Icons show one folder, so the folder there that holds the file is selected.
    if (view === 'icon')
      row = rows().find((other) => !other.hidden && (path(row) + '/').startsWith(path(other) + '/'));
    if (row) reveal(row);
  }
  function navigate(folder, record = true) {
    if (record && root !== folder) visited.splice(++position, Infinity, folder);
    root = folder;
    tree.scrollTop = 0;
    render();
  }
  click('tree-back', () => navigate(visited[--position], false));
  click('tree-forward', () => navigate(visited[++position], false));
  click('tree-up', () => navigate(parent(root)));
  for (const control of all('[data-folder]'))
    control.onclick = () =>
      choose(
        messages.chooseFolder,
        ['', ...folders().map(path)].map((key) => ['~/atlas/' + key, () => navigate(key)]),
      );
  const copyTree = async () => {
    const names = rows()
      .filter((row) => !root || path(row).startsWith(root + '/'))
      .map((row) => {
        const parts = path(row).slice(root ? root.length + 1 : 0).split('/');
        return '    '.repeat(parts.length - 1) + parts.at(-1);
      });
    try {
      await navigator.clipboard.writeText(names.join('\n'));
      $('#permissions').textContent = messages.copied;
    } catch {
      // The browser can refuse access to the clipboard.
    }
  };
  click('collapse', () => {
    for (const row of folders()) row.setAttribute('aria-expanded', 'false');
    render();
  });
  click('refresh-tree', () => {
    render();
    tree.scrollTop = 0;
  });
  const createFile = (folder) =>
    choose(messages.newFileName, [], (value) => {
      const key = (folder ? folder + '/' : '') + value;
      if (!value || value.includes('/') || ['.', '..'].includes(value))
        return [[messages.enterFileName]];
      if (node(key)) return [[messages.nameInUse]];
      return [
        [
          messages.createFile.replace('{path}', () => key),
          () => {
            const row = $('#new-file').content.firstElementChild.cloneNode(true);
            row.dataset.path = row.title = key;
            row.dataset.created = '';
            row.dataset.modified = new Date().toLocaleString('sv').slice(0, 16);
            row.append(value);
            if (folder) node(folder).after(row);
            else tree.append(row);
            open(row);
            focus(area);
          },
        ],
      ];
    });
  const write = (text) => navigator.clipboard.writeText(text).catch(() => {});
  async function properties(row) {
    const key = path(row);
    const values = ['~/atlas/' + key];
    if (isFolder(row)) values.unshift(messages.folder);
    else {
      const bytes = new TextEncoder().encode(text(row));
      values.unshift(types[key.split('.').pop()] ?? messages.text);
      values.push(messages.size + ': ' + bytes.length + ' B');
      values.push(messages.lines + ': ' + text(row).split('\n').length);
      // Browsers offer checksums only on secure pages.
      const hash = await crypto.subtle?.digest('SHA-256', bytes);
      if (hash)
        values.push(
          'SHA-256: ' + Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, '0')).join(''),
        );
    }
    choose(
      messages.properties,
      values.map((value) => [value, () => write(value)]),
      null,
      messages.properties + ' · ' + key.split('/').pop(),
    );
  }
  tree.oncontextmenu = (e) => {
    const row = e.target.closest('button');
    if (!row) return;
    e.preventDefault();
    info(row);
    const key = path(row);
    popup(row, e, [
      ...(isFolder(row) ? [] : [[messages.openInEditor, 'Enter', () => open(row)], null]),
      [messages.copyPath, 'Ctrl+Shift+C', () => write('/home/demo/atlas/' + key)],
      [messages.copyRelativePath, 'Ctrl+Alt+C', () => write(key)],
      [messages.copyName, 'Alt+C', () => write(key.split('/').pop())],
      null,
      // A folder creates the file inside it, a file beside it.
      [messages.newFile, 'Ctrl+N', () => createFile(isFolder(row) ? key : parent(key))],
      null,
      [messages.properties, 'Alt+Enter', () => properties(row)],
    ]);
  };
  click('folder-actions', (e) =>
    popup(e.currentTarget, null, [
      [messages.newFile, 'Ctrl+N', () => createFile(root)],
      [messages.copyTree, '', copyTree],
    ]),
  );
  click('files-view', (e) =>
    popup(e.currentTarget, null, [
      ...['icon', 'list', 'detail'].map((name) => [
        messages[name + 'View'],
        view === name,
        () => show({ view: name }),
      ]),
      null,
      [messages.filterNames, 'Ctrl+F', () => choose(messages.findProjectFile, results())],
      [
        messages.showHidden,
        hiddenFiles,
        () => {
          hiddenFiles = !hiddenFiles;
          render();
        },
      ],
    ]),
  );
  click('files-editor', (e) =>
    popup(e.currentTarget, null, [[messages.recentEditor, true, () => showPane('editor')]]),
  );
  click('editor-menu', (e) =>
    popup(e.currentTarget, null, [
      [messages.showInFiles, '', () => (reveal(current), sidebar('files'))],
      null,
      [messages.properties, '', () => properties(current)],
    ]),
  );

  // An emoji is one column, as in the app.
  const characters = new Intl.Segmenter();
  function caret() {
    const prefix = area.value.slice(0, area.selectionStart);
    const before = prefix.split('\n');
    const number = before.length;
    $('#caret').textContent = messages.caret
      .replace('{line}', String(number))
      .replace('{column}', String([...characters.segment(before.at(-1))].length + 1));
    lines.querySelector('.active')?.classList.remove('active');
    lines.children[number - 1]?.classList.add('active');
  }
  let rendered = [];
  function paint() {
    const values = area.value.split('\n');
    while (lines.childElementCount > values.length) lines.lastElementChild.remove();
    values.forEach((value, i) => {
      if (rendered[i] === value) return;
      const line = lines.children[i] ?? document.createElement('div');
      if (!line.parentNode) {
        line.dataset.number = i + 1;
        lines.append(line);
      }
      line.replaceChildren();
      highlight(line, value);
    });
    rendered = values;
    $('#edit-path').textContent =
      '~/atlas/' + path(current) + (current.dataset.draft != null ? ' *' : '');
    $('#language').textContent = types[path(current).split('.').pop()] ?? messages.text;
    caret();
  }
  function display() {
    area.value = text(current);
    area.setSelectionRange(0, 0);
    paint();
    area.scrollTop = area.scrollLeft = 0;
    area.onscroll();
  }
  // Show a row in the tree with the folders around it open.
  function reveal(row) {
    const folder = parent(path(row));
    if (view === 'icon' && root !== folder) navigate(folder);
    else if (root && !path(row).startsWith(root + '/')) navigate('');
    for (const dir of folders())
      if (path(row).startsWith(path(dir) + '/')) dir.setAttribute('aria-expanded', 'true');
    info(row);
    render();
    if (
      row.offsetTop < tree.scrollTop ||
      row.offsetTop + row.offsetHeight > tree.scrollTop + tree.clientHeight
    )
      tree.scrollTop = row.offsetTop - tree.clientHeight / 2;
  }
  function open(row) {
    current = row;
    reveal(row);
    sidebar('files');
    showPane('editor');
    display();
  }
  tree.onclick = (e) => {
    const row = e.target.closest('button');
    if (!row) return;
    if (!isFolder(row)) return open(row);
    info(row);
    if (view === 'icon') return navigate(path(row));
    row.setAttribute('aria-expanded', String(row.getAttribute('aria-expanded') !== 'true'));
    render();
  };
  // The gutter follows wrapped lines, so its hit boxes come from the laid-out rows.
  area.onpointerdown = (e) => {
    if (e.offsetX >= parseFloat(getComputedStyle(area).paddingLeft)) return;
    const line = [...lines.children].find((row) => row.getBoundingClientRect().bottom > e.clientY);
    if (!line) return;
    e.preventDefault();
    const values = area.value.split('\n');
    const index = Number(line.dataset.number) - 1;
    const start = values.slice(0, index).reduce((count, value) => count + value.length + 1, 0);
    focus(area);
    area.setSelectionRange(start, start + values[index].length + 1);
    caret();
  };
  area.oninput = () => {
    if (area.value === current.dataset.source) delete current.dataset.draft;
    else current.dataset.draft = area.value;
    measure(current);
    if (selected === current) info(current);
    paint();
  };
  area.onscroll = () => {
    lines.style.transform = 'translate(' + -area.scrollLeft + 'px,' + -area.scrollTop + 'px)';
    lines.style.width = area.clientWidth + 'px';
  };
  new ResizeObserver(area.onscroll).observe(area);
  area.onkeyup = area.onclick = area.onselect = caret;
  click('wrap', () => {
    area.wrap = toggle($('#wrap')) ? 'soft' : 'off';
    area.onscroll();
  });
  click('reload-file', () => {
    // Another file can be open by the time of the answer.
    const row = current;
    function reset() {
      delete row.dataset.draft;
      measure(row);
      if (row === current) display();
      if (row === selected) info(row);
    }
    if (row.dataset.draft != null) {
      const discard = messages.discardEdits.replace('{path}', () => path(row));
      choose(messages.reloadFile, [[discard, reset]]);
    } else reset();
  });
  // Put the caret at the start of a line, counted from 1.
  function goTo(number) {
    const values = area.value.split('\n');
    const start = values.slice(0, number - 1).reduce((count, line) => count + line.length + 1, 0);
    area.setSelectionRange(start, start);
    area.scrollTop = Math.max(0, lines.children[number - 1].offsetTop - area.clientHeight / 3);
    caret();
  }
  const results = () => files().map((row) => [path(row), () => open(row)]);
  click('edit-path', () => choose(messages.findProjectFile, results()));
  click('find-code', () => {
    const row = current;
    let start = 0;
    choose(
      messages.findInFile.replace('{path}', () => path(current)),
      area.value.split('\n').map((line, i) => {
        const pos = start;
        start += line.length + 1;
        return [
          i + 1 + '  ' + line,
          () => {
            if (current !== row) open(row);
            focus(area);
            area.setSelectionRange(pos, pos + line.length);
            area.scrollTop = lines.children[i].offsetTop;
            caret();
          },
        ];
      }),
    );
  });
  info(current);
  render();
  display();
  area.readOnly = false;
  return {
    results,
    show,
    look: () => ({ view, folder: root }),
    openAt: (key, number) => {
      open(node(key));
      goTo(Math.min(number, lines.childElementCount));
    },
    // An agent edits the file on disk. A draft in the Editor stays.
    write: (key, change) => {
      const row = node(key);
      row.dataset.source = change(row.dataset.source);
      row.dataset.changed = '';
      measure(row);
      if (row === current && row.dataset.draft == null) display();
      if (row === selected) info(row);
    },
    path: () => path(current),
    read: (key) => {
      const row = node(key);
      return row && !isFolder(row) ? row.dataset.source : 'File not found. Try ls.';
    },
    list: (key) =>
      rows()
        .filter((row) => parent(path(row)) === key)
        .map((row) => path(row).split('/').pop())
        .join('  ') || 'Folder not found. Try ls.',
    excerpt: () =>
      area.value.slice(area.selectionStart, area.selectionEnd) ||
      area.value.split('\n').slice(0, 3).join('\n'),
    describe: () => {
      // These two describe the files of the example, not what someone typed.
      const { path: key, draft, changed } = current.dataset;
      if (draft == null && key === 'src/main.rs')
        return changed == null ? messages.mainFileDescription : messages.mainFileDescriptionWithLima;
      if (draft == null && key === 'src/city.rs') return messages.cityFileDescription;
      const fileLines = text(current).split('\n');
      const description = messages.filePreview.replace('{number}', String(fileLines.length));
      return description + '\n' + fileLines.slice(0, 4).join('\n');
    },
  };
}
