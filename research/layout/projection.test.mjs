import test from 'node:test';
import assert from 'node:assert/strict';
import xterm from '@xterm/headless';
import unicode from '@xterm/addon-unicode11';

function terminal(t, cols, options) {
  const term = new xterm.Terminal({allowProposedApi: true, rows: 4, cols, ...options});
  t.after(() => term.dispose());
  return term;
}

const write = (term, data) => new Promise(resolve => term.write(data, resolve));
const row = (term, n = 0) => term.buffer.active.getLine(n);
const text = (term, n) => row(term, n).translateToString(true);

// Return half-open intervals in two domains. Rows include scrollback.
// Keep null (unwritten) cells distinct from explicit spaces until deciding how to join.
function spans(term, n) {
  const line = row(term, n);
  const runs = [];
  let i = 0;
  for (let x = 0; x < term.cols; x++) {
    const cell = line.getCell(x);
    if (!cell.getWidth()) continue;
    const value = cell.getChars();
    const end = i + (value || ' ').length;
    runs.push({text: value, utf16: [i, end], columns: [x, x + cell.getWidth()]});
    i = end;
  }
  return runs;
}

test('传入中文、组合符和 emoji 后，复制链接仍取到完整原文', async t => {
  const prefix = '中e\u0301👩‍💻 ';
  const link = 'https://test.example';
  assert.equal(Buffer.byteLength(prefix), 18);
  assert.equal(prefix.length, 9);
  for (const [version, column] of [['6', 6], ['11', 8]]) {
    const term = terminal(t, 40);
    if (version === '11') {
      term.loadAddon(new unicode.Unicode11Addon());
      term.unicode.activeVersion = version;
    }
    const bytes = Buffer.from(prefix + '\x1b[34m' + link + '\x1b[m');
    await write(term, bytes);
    const i = text(term).indexOf(link);
    const run = spans(term, 0).find(s => s.utf16[0] === i);
    assert.equal(run.columns[0], column);
    assert.equal(row(term).translateToString(true, column), link);
    assert.notEqual(row(term).translateToString(true, i), link);
  }
});

test('肉眼相同的 URL 可由自然折行或绝对寻址绘制，后者没有逻辑续行标记', async t => {
  const soft = terminal(t, 12);
  const explicit = terminal(t, 12);
  await write(soft, 'https://host/path');
  await write(explicit, 'https://host\x1b[2;1H/path');
  for (const n of [0, 1]) assert.equal(text(soft, n), text(explicit, n));
  assert.equal(row(soft, 1).isWrapped, true);
  assert.equal(row(explicit, 1).isWrapped, false);
});

test('宽字符提前换行与显式空格要分开处理，直接 trim 两者会丢失空格', async t => {
  const wrap = terminal(t, 6);
  const space = terminal(t, 6);
  await write(wrap, 'hello中');
  await write(space, 'hello 中');
  for (const term of [wrap, space]) {
    assert.equal(row(term, 1).isWrapped, true);
    assert.equal(text(term).trimEnd(), 'hello');
    assert.equal(row(term).translateToString(false), 'hello ');
    assert.equal(text(term, 1), '中');
  }
  assert.equal(text(wrap), 'hello');
  assert.equal(text(space), 'hello ');
  assert.equal(spans(wrap, 0).at(-1).text, '');
  assert.equal(spans(space, 0).at(-1).text, ' ');
});

test('行标记随滚动回收，但同一行的链接被进度刷新覆盖后标记仍存活', async t => {
  const term = terminal(t, 20, { scrollback: 1 });
  await write(term, 'https://one.example');
  const marker = term.registerMarker();
  await write(term, '\r\x1b[Khttps://two.example');
  assert.equal(marker.isDisposed, false);
  assert.equal(text(term, marker.line), 'https://two.example');
  await write(term, '\r\n1\r\n2\r\n3\r\n4\r\n5');
  assert.equal(marker.isDisposed, true);
});

test('隐藏目标变化或切到副屏，显示字符串和行号都可能保持不变', async t => {
  const term = terminal(t, 40);
  const link = url => '\x1b]8;;' + url + '\x07docs\x1b]8;;\x07';
  await write(term, link('https://one.example'));
  const label = text(term);
  await write(term, '\r' + link('https://two.example'));
  assert.equal(text(term), label);
  await write(term, '\x1b[?1049h\x1b[Hdocs');
  assert.equal(term.buffer.active.type, 'alternate');
  assert.equal(text(term), label);
  await write(term, '\x1b[?1049l');
  assert.equal(term.buffer.active.type, 'normal');
  assert.equal(text(term), label);
});

test('缩窄再恢复宽度后，是否保留光标所在行末尾取决于引擎选项', async t => {
  for (const reflowCursorLine of [false, true]) {
    const term = terminal(t, 16, { reflowCursorLine });
    await write(term, 'https://site.edu');
    term.resize(8, 4);
    term.resize(16, 4);
    assert.equal(text(term), reflowCursorLine ? 'https://site.edu' : 'https://');
  }
});

test('重放原始流会再次触发光标报告，读取屏幕投影不会', async t => {
  const term = terminal(t, 20);
  const replies = [];
  term.onData(data => replies.push(data));
  const history = '\r中!\x1b[6n';
  await write(term, history);
  assert.equal(text(term), '中!');
  assert.deepEqual(replies, ['\x1b[1;4R']);
  await write(term, history);
  assert.deepEqual(replies, ['\x1b[1;4R', '\x1b[1;4R']);
});

test('xterm 6.0.0 切分 UTF-8 的某些边界时，屏幕会丢失汉字或连接符', async t => {
  for (const [source, cut, observed] of [['A個B', 3, 'AB'], ['👩‍💻', 6, '👩💻']]) {
    const bytes = Buffer.from(source);
    for (let i = 0; i < bytes.length; i++) {
      const term = terminal(t, 16);
      await write(term, bytes.subarray(0, i));
      await write(term, bytes.subarray(i));
      assert.equal(text(term), i === cut ? observed : source, 'byte split at ' + i);
    }
  }
});
