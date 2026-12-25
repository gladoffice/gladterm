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
const tokens =
  /(\/\/.*|#.*)|("(?:\\.|[^"\\])*")|\b(fn|mod|impl|pub|struct|use|for|in|let|const|export|type|from|import|with|as|true|false)\b|(\b\d+(\.\d+)?\b)|(\b[A-Z]\w*|f64|str)|(\b\w+!?(?=\())|(\b\w+(?=:|\s*=))/g;
function highlight(line, text) {
  let offset = 0;
  for (const match of text.matchAll(tokens)) {
    line.append(text.slice(offset, match.index));
    const span = document.createElement('span');
    span.className = match[1]
      ? 'comment'
      : match[2]
        ? 'string'
        : match[3]
          ? 'keyword'
          : match[4]
            ? 'number'
            : match[6]
              ? 'type'
              : match[7]
                ? 'function'
                : 'property';
    span.textContent = match[0];
    line.append(span);
    offset = match.index + match[0].length;
  }
  line.append(text.slice(offset));
}
function hexDump(value) {
  const bytes = new TextEncoder().encode(value);
  const lines = [];
  for (let i = 0; i < bytes.length; i += 8) {
    const hex = [...bytes.slice(i, i + 8)].map((b) => b.toString(16).padStart(2, '0'));
    lines.push(i.toString(16).padStart(4, '0') + '  ' + hex.join(' '));
  }
  return lines.join('\n');
}

export function setupEditor({ $, all, click, choose, showPane, sidebar, toggle, focus, messages }) {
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
    selected = current,
    hex = false;
  let root = '',
    position = 0;
  const visited = [''];
  const parent = (key) => key.split('/').slice(0, -1).join('/');
  function info(row) {
    selected.removeAttribute('aria-current');
    selected = row;
    row.setAttribute('aria-current', 'true');
    const folder = isFolder(row);
    $('#permissions').textContent = folder
      ? 'drwxr-xr-x  0755'
      : path(row).endsWith('.sh')
        ? '-rwxr-xr-x  0755'
        : '-rw-r--r--  0644';
    const size = folder ? 0 : new TextEncoder().encode(text(row)).length;
    $('#file-size').textContent = folder
      ? ''
      : size >= 1024
        ? (size / 1024).toFixed(1) + ' KiB'
        : size + ' B';
  }
  function render() {
    const covered = [];
    for (const row of rows()) {
      const key = path(row);
      row.hidden =
        (root && !key.startsWith(root + '/')) || covered.some((p) => key.startsWith(p + '/'));
      if (row.hidden) continue;
      row.style.paddingLeft =
        5 + 14 * (key.split('/').length - (root ? root.split('/').length : 0) - 1) + 'px';
      if (row.getAttribute('aria-expanded') === 'false') covered.push(key);
    }
    for (const field of all('.address[data-folder]'))
      field.textContent = '~/atlas' + (root ? '/' + root : '');
    $('#collapse').disabled = !folders().some(
      (row) => !row.hidden && row.getAttribute('aria-expanded') === 'true',
    );
    $('#tree-back').disabled = position === 0;
    $('#tree-forward').disabled = position === visited.length - 1;
    $('#tree-up').disabled = !root;
    if (selected.hidden) info(rows().find((row) => !row.hidden));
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
  const createFile = () =>
    choose(messages.newFileName, [], (value) => {
      const key = (root ? root + '/' : '') + value;
      if (!value || value.includes('/') || ['.', '..'].includes(value))
        return [[messages.enterFileName]];
      if (node(key)) return [[messages.nameInUse]];
      return [
        [
          messages.createFile.replace('{path}', () => key),
          () => {
            const row = $('#new-file').content.firstElementChild.cloneNode(true);
            row.dataset.path = row.title = key;
            row.append(value);
            if (root) node(root).after(row);
            else tree.append(row);
            open(row);
            focus(area);
          },
        ],
      ];
    });
  click('folder-actions', () =>
    choose(messages.folderActions, [
      [messages.newFile, createFile],
      [messages.copyTree, copyTree],
    ]),
  );

  function caret() {
    const prefix = area.value.slice(0, area.selectionStart);
    const number = prefix.split('\n').length;
    $('#caret').textContent = messages.caret
      .replace('{line}', String(number))
      .replace('{column}', String(prefix.length - prefix.lastIndexOf('\n')));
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
    $('#language').textContent = hex
      ? messages.hex
      : (types[path(current).split('.').pop()] ?? messages.text);
    caret();
  }
  function display() {
    area.readOnly = hex;
    area.value = hex ? hexDump(text(current)) : text(current);
    $('#hex').textContent = hex ? messages.hex : messages.text;
    area.setSelectionRange(0, 0);
    paint();
    area.scrollTop = area.scrollLeft = 0;
    area.onscroll();
  }
  function open(row) {
    current = row;
    if (root && !path(row).startsWith(root + '/')) navigate('');
    for (const dir of folders())
      if (path(row).startsWith(path(dir) + '/')) dir.setAttribute('aria-expanded', 'true');
    info(row);
    render();
    sidebar('files');
    if (
      row.offsetTop < tree.scrollTop ||
      row.offsetTop + row.offsetHeight > tree.scrollTop + tree.clientHeight
    )
      tree.scrollTop = row.offsetTop - tree.clientHeight / 2;
    showPane('editor');
    hex = false;
    display();
  }
  tree.onclick = (e) => {
    const row = e.target.closest('button');
    if (!row) return;
    if (!isFolder(row)) return open(row);
    info(row);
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
  click('hex', () => {
    hex = !hex;
    display();
  });
  click('reload-file', () => {
    function reset() {
      delete current.dataset.draft;
      display();
      if (selected === current) info(current);
    }
    if (current.dataset.draft != null) {
      const discard = messages.discardEdits.replace('{path}', () => path(current));
      choose(messages.reloadFile, [[discard, reset]]);
    } else reset();
  });
  const results = () => files().map((row) => [path(row), () => open(row)]);
  click('edit-path', () => choose(messages.findProjectFile, results()));
  click('find-code', () => {
    let start = 0;
    choose(
      messages.findInFile.replace('{path}', () => path(current)),
      area.value.split('\n').map((line, i) => {
        const pos = start;
        start += line.length + 1;
        return [
          i + 1 + '  ' + line,
          () => {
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
  return {
    results,
    path: () => path(current),
    read: (key) => {
      const row = node(key);
      return row && !isFolder(row) ? text(row) : 'File not found. Try ls.';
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
      if (path(current) === 'src/main.rs')
        return messages.mainFileDescription;
      if (path(current) === 'src/city.rs')
        return messages.cityFileDescription;
      const fileLines = text(current).split('\n');
      const description = messages.filePreview.replace('{number}', String(fileLines.length));
      return description + '\n' + fileLines.slice(0, 4).join('\n');
    },
  };
}
