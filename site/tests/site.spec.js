import { test, expect } from '@playwright/test';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import sharp from 'sharp';

let problems, allowed;

// Tests that open their own page call this for its context too.
function watch(context) {
  context.on('request', (request) => {
    const { origin, protocol } = new URL(request.url());
    if (protocol.startsWith('http') && origin !== allowed) problems.push(request.url());
  });
  context.on('response', (response) => {
    if (response.status() >= 400) problems.push(response.status() + ' ' + response.url());
  });
  context.on('requestfailed', (request) => {
    // Leaving a page cancels what it still loads.
    const { errorText } = request.failure();
    if (errorText !== 'net::ERR_ABORTED') problems.push(errorText + ' ' + request.url());
  });
  context.on('weberror', (event) => problems.push(event.error().stack));
  context.on('console', (message) => {
    if (message.type() === 'error' && /Content Security Policy/i.test(message.text()))
      problems.push(message.text());
  });
}

test.beforeEach(({ context, baseURL }) => {
  problems = [];
  allowed = new URL(baseURL).origin;
  watch(context);
});

test.afterEach(() => {
  expect(problems).toEqual([]);
});

// Measure the red smile in the rendered image, excluding the antenna above it.
async function smilePosition(page) {
  const { data, info } = await sharp(await page.locator('.mascot').screenshot())
    .removeAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  let x = 0,
    y = 0,
    count = 0;
  for (let row = Math.ceil(info.height * 0.25); row < info.height; row++) {
    for (let col = 0; col < info.width; col++) {
      const i = (row * info.width + col) * 3;
      if (data[i] > 180 && data[i + 1] < 130 && data[i + 2] < 150) {
        x += col;
        y += row;
        count++;
      }
    }
  }
  return { x: x / count, y: y / count };
}

test('the robot follows the pointer across the intro and demo and returns at both edges', async ({
  page,
}) => {
  test.setTimeout(60000);
  await page.setViewportSize({ width: 1360, height: 1460 });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const poster = page.getByRole('img', { name: 'GladTerm’s square-faced robot with a red smile' });
  await expect(poster).toBeVisible();
  await page.mouse.move(600, 30);
  expect(
    await page.evaluate(() =>
      performance.getEntriesByType('resource').some(({ name }) => /\/robot\.[^/]+\.js$/.test(name)),
    ),
  ).toBe(false);
  const face = page.locator('.mascot canvas.ready');
  const box = await page.locator('#tour .screen').boundingBox();
  const smile = () => smilePosition(page);
  const start = await smile();
  await page.mouse.move(25, 145);
  await expect(face).toBeVisible({ timeout: 15000 });
  await expect(poster).toBeHidden();
  await expect.poll(async () => (await smile()).x, { timeout: 10000 }).toBeLessThan(start.x - 10);
  await page.mouse.move(box.x + box.width - 45, box.y + box.height - 80);
  await expect
    .poll(
      async () => {
        const pos = await smile();
        return pos.x > start.x + 40 && pos.y > start.y + 10;
      },
      { timeout: 10000 },
    )
    .toBe(true);
  await page.mouse.move(600, box.y + box.height + 12);
  async function distanceFromRest() {
    const pos = await smile();
    return Math.hypot(pos.x - start.x, pos.y - start.y);
  }
  await expect.poll(distanceFromRest, { timeout: 10000 }).toBeLessThan(2);
  await page.mouse.move(1320, 260);
  await expect
    .poll(async () => (await smile()).x, { timeout: 10000 })
    .toBeGreaterThan(start.x + 40);
  await page.mouse.move(600, 30);
  await expect.poll(distanceFromRest, { timeout: 10000 }).toBeLessThan(2);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.mouse.move(1320, 260);
  await expect(poster).toBeVisible();
});

test('tap the antenna to see a terminal face and the returning red smile', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const start = new Date('2026-01-01T00:00:00Z');
  await page.clock.install({ time: start });
  await page.goto('/');
  await page.mouse.move(100, 230);
  await expect(page.locator('.mascot canvas.ready')).toBeVisible({ timeout: 15000 });
  await page.clock.pauseAt(new Date(start.getTime() + 60000));
  const tip = page.getByRole('button', { name: 'Tap the robot’s antenna' });
  await tip.click();
  await page.clock.fastForward(250);
  const center = async () => {
    const { width, height, x, y } = await page.locator('.mascot').boundingBox();
    const clip = { x: x + width * 0.41, y: y + height * 0.35, width: 50, height: 55 };
    const { channels } = await sharp(await page.screenshot({ clip })).stats();
    return channels[0].mean;
  };
  expect(await center()).toBeLessThan(110);
  await page.clock.fastForward(1600);
  await page.clock.fastForward(600);
  expect(await center()).toBeGreaterThan(170);
  expect((await smilePosition(page)).y).toBeGreaterThan(0);
});

test('closing the demo puts the robot to sleep until the window reopens', async ({ page }) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const start = new Date('2026-01-01T00:00:00Z');
  await page.clock.install({ time: start });
  await page.goto('/');
  const mascot = page.locator('.mascot');
  const antenna = mascot.getByRole('button');
  await page.mouse.move(110, 190);
  await expect(mascot.locator('canvas.ready')).toBeVisible({ timeout: 15000 });
  await page.clock.pauseAt(new Date(start.getTime() + 60000));
  // Closing during the antenna animation must also stop the blinking cursor.
  await antenna.click();
  await page.clock.fastForward(250);
  await page.getByLabel('Close demo window').click();
  const reopen = page.getByRole('button', { name: 'Reopen window' });
  await expect(reopen).toBeInViewport();
  await expect(antenna).toBeHidden();
  await page.clock.fastForward(900);
  const asleep = await mascot.screenshot();
  const { width, height } = await sharp(asleep).metadata();
  const size = Math.floor(width / 4);
  const center = await sharp(asleep)
    .extract({
      left: Math.floor((width - size) / 2),
      top: Math.floor(height * 0.26),
      width: size,
      height: size,
    })
    .png()
    .toBuffer();
  const face = await sharp(center).stats();
  expect(face.channels[2].mean).toBeGreaterThan(face.channels[0].mean + 50);
  await page.mouse.move(80, 450);
  await page.clock.fastForward(1800);
  expect((await mascot.screenshot()).equals(asleep)).toBe(true);
  await reopen.click();
  await page.clock.fastForward(650);
  await expect(antenna).toBeVisible();
  const awake = await smilePosition(page);
  expect(awake.y).toBeGreaterThan(0);
  await page.mouse.move(1320, 245);
  await page.clock.runFor(240);
  expect((await smilePosition(page)).x).toBeGreaterThan(awake.x + 30);
});

test('scroll past the robot without loading 3D, then tap to look and return on a phone', async ({
  browser,
}) => {
  const page = await browser.newPage({
    hasTouch: true,
    viewport: { width: 390, height: 844 },
    reducedMotion: 'no-preference',
  });
  watch(page.context());
  const requests = [];
  page.on('request', (req) => requests.push(new URL(req.url()).pathname));
  await page.goto('/');
  await page.locator('.mascot img').evaluate((img) => img.decode());
  const touch = await page.context().newCDPSession(page);
  for (const y of [540, 510, 480, 450, 420, 390]) {
    await touch.send('Input.dispatchTouchEvent', {
      type: y === 540 ? 'touchStart' : 'touchMove',
      touchPoints: [{ x: 200, y }],
    });
  }
  await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(50);
  await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
  const start = await smilePosition(page);
  const renderer = () => requests.filter((path) => /\/robot\.[^/]+\.js$/.test(path));
  expect(renderer()).toEqual([]);
  const box = await page.locator('.mascot').boundingBox();
  const tap = (fraction) =>
    page.touchscreen.tap(box.x + box.width * fraction, box.y + box.height * 0.4);
  await tap(0.95);
  await expect
    .poll(async () => (await smilePosition(page)).x, { timeout: 15000 })
    .toBeGreaterThan(start.x + 25);
  await tap(0.05);
  await expect.poll(async () => (await smilePosition(page)).x).toBeLessThan(start.x - 6);
  await expect.poll(async () => Math.abs((await smilePosition(page)).x - start.x)).toBeLessThan(2);
  expect(renderer()).toHaveLength(1);
  await page.close();
});

test('tap through the demo with reduced motion without loading 3D or unused fonts', async ({
  browser,
}) => {
  const page = await browser.newPage({
    hasTouch: true,
    viewport: { width: 390, height: 844 },
    reducedMotion: 'reduce',
  });
  watch(page.context());
  const requests = [];
  page.on('request', (req) => requests.push(new URL(req.url()).pathname));
  await page.goto('/');
  const face = await page.locator('.mascot canvas').boundingBox();
  await page.touchscreen.tap(face.x + face.width / 2, face.y + face.height / 2);
  const antenna = page.getByRole('button', { name: 'Tap the robot’s antenna' });
  await antenna.tap();
  await expect(antenna.locator('svg')).toBeVisible();
  await page.getByLabel('Close demo window').tap();
  const sleep = page.getByRole('img', { name: 'Zzz' });
  await expect(sleep).toBeVisible();
  await expect(sleep).toHaveCSS('background-image', /robot-sleep/);
  await sleep.evaluate((el) => {
    const poster = new Image();
    poster.src = getComputedStyle(el).backgroundImage.slice(5, -2);
    return poster.decode();
  });
  await page.getByText('Reopen window').tap();
  await expect(sleep).toBeHidden();
  await expect(antenna).toBeVisible();
  await page.locator('.switch-pane [data-pane=files]').tap();
  await page.locator('.tree [data-path="src/city.rs"]').tap();
  await expect(page.getByLabel('Demo editor')).toHaveValue(/struct City/);
  await page.evaluate(() => document.fonts.ready);
  expect(requests.some((path) => path.endsWith('.woff2'))).toBe(true);
  expect(
    requests.filter((path) => path.endsWith('.ttf') || /\/robot\.[^/]+\.js$/.test(path)),
  ).toEqual([]);
  await page.close();
});

test('try all eight features from the homepage and return to the Lua source', async ({ page }) => {
  await page.goto('/');
  const headline = 'Customizable terminal for the AI era';
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(headline);
  await expect(page.locator('meta[property="og:title"]')).toHaveAttribute(
    'content',
    'GladTerm · ' + headline,
  );
  await expect(page.locator('meta[property="og:image:alt"]')).toHaveAttribute(
    'content',
    'GladTerm’s blue robot beside the words “' + headline + '”',
  );
  const features = page.locator('.choices');
  await features.locator('[data-show=chat]').click();
  await expect(page.getByLabel('Chat message')).toBeInViewport();
  await features.getByText('Persistent sessions').click();
  await expect(page.locator('.command .bash-prompt')).toBeInViewport();
  await features.getByText('Flexible layout').click();
  await expect(page.getByLabel('Demo editor')).toBeInViewport();
  await page.getByLabel('Close left pane').click();
  await page.getByLabel('Close Editor').click();
  await features.getByText('Files and Editor').click();
  await expect(page.getByLabel('Demo editor')).toBeInViewport();
  await expect(page.locator('.files .explorer')).toBeInViewport();
  await expect(features.locator('[aria-pressed=true]')).toContainText('Files and Editor');
  await features.getByText('GPU acceleration').click();
  await expect(page.locator('#performance')).toBeInViewport();
  await features.getByText('Typography').click();
  await expect(page.getByLabel('Sample font')).toBeInViewport();
  await features.getByText('Themes', { exact: true }).click();
  await expect(page.getByLabel('UI scheme')).toBeInViewport();
  await page.locator('.samplebar').getByText('Layout').click();
  await expect(page.locator('.studio .layout')).toBeVisible();
  await features.getByText('Lua scripting').click();
  await expect(page.getByLabel('Lua source')).toBeInViewport();
});

test('put Editor above the session for the card about layouts only', async ({ page }) => {
  await page.goto('/');
  const demo = page.locator('#tour');
  const box = (name) => demo.locator(name).boundingBox();
  const card = (name) => demo.getByRole('button', { name });
  await card(/Flexible layout/).click();
  let [editor, session, files] = await Promise.all(['.editor', '.running', '.files'].map(box));
  expect(session.y).toBeGreaterThanOrEqual(editor.y + editor.height);
  expect(session.x).toBeCloseTo(editor.x, 0);
  expect(files.height).toBeGreaterThan(editor.height + session.height);
  const divider = demo.getByLabel('Resize Editor');
  await expect(divider).toHaveAttribute('aria-orientation', 'horizontal');
  await divider.press('ArrowDown');
  expect((await box('.editor')).height).toBeCloseTo(editor.height + 16, 0);
  await demo.getByLabel('Move session pane').press('Enter');
  expect((await box('.files')).x).toBeGreaterThan((await box('.running')).x);
  await demo.getByLabel('Move session pane').press('Enter');
  await demo.locator('.files [data-hide]').click();
  expect((await box('.editor')).width).toBeGreaterThan(editor.width);
  await card(/Flexible layout/).click();
  await card(/TUI/).click();
  [editor, session] = await Promise.all(['.editor', '.running'].map(box));
  expect(session.x).toBeGreaterThan(editor.x);
  expect(session.y).toBeCloseTo(editor.y, 0);
});

test('show only Files and Editor with every view of the files', async ({ page }) => {
  await page.goto('/');
  const demo = page.locator('#tour');
  const card = (name) => demo.getByRole('button', { name });
  const session = demo.locator('.running');
  const view = async (name) => {
    await demo.locator('#files-view').click();
    await demo.locator('.popup').getByText(name).click();
  };
  await card(/Files and Editor/).click();
  await expect(session).toBeHidden();
  await expect(demo.getByLabel('Demo editor')).toHaveValue(/pub struct City/);
  const file = demo.locator('.tree [data-path="src/city.rs"]');
  await expect(demo.locator('.columns')).toHaveText(/Name\s*Size\s*Modified/);
  await expect(file).toHaveAttribute('data-size', '232 B');
  await expect(demo.locator('.tree [data-path=".github"]')).toHaveAttribute('data-size', '1 item');

  await view('Icon view');
  await expect(file).toBeHidden();
  await demo.locator('.tree [data-path="src"]').click();
  await expect(file).toBeVisible();
  await demo.getByLabel('Parent folder').click();
  await expect(file).toBeHidden();
  await view('Detail view');
  await expect(demo.locator('.columns')).toBeVisible();

  // Anything about the session brings it back, with the usual view.
  await demo.getByLabel('Terminal mode').click();
  await expect(session).toBeVisible();
  await expect(demo.locator('.columns')).toBeHidden();
  await card(/Files and Editor/).click();
  await expect(session).toBeHidden();
  await card(/Flexible layout/).click();
  await expect(session).toBeVisible();
  await expect(demo.locator('.columns')).toBeHidden();
  await card(/Files and Editor/).click();
  await demo.locator('.files [data-hide]').click();
  await expect(session).toBeVisible();
});

test('close the tab of a session that keeps running or ends', async ({ page }) => {
  await page.goto('/');
  const demo = page.locator('#tour');
  const card = (name) => demo.getByRole('button', { name });
  const question = demo.getByRole('dialog', { name: 'Close tab?' });
  const tab = demo.locator('.bash-tab');
  const row = demo.locator('.sessions [data-session=bash]');
  await card(/Persistent sessions/).click();
  await expect(tab).toBeVisible();
  await expect(question).toContainText('Session (PTY) 2 will continue running');
  await question.getByRole('button', { name: 'Cancel' }).click();
  await expect(question).toBeHidden();
  await demo.getByLabel('Demo command').fill('pwd');
  await demo.getByLabel('Demo command').press('Enter');
  await expect(demo.locator('.bash-log')).toContainText('/home/tom');

  // The session outlives its tab, with its output.
  await demo.getByLabel('Detach Bash').click();
  await question.getByRole('button', { name: 'Keep running' }).click();
  await expect(tab).toBeHidden();
  await expect(demo.locator('[data-show=session]')).toHaveAttribute('aria-pressed', 'true');
  await row.click();
  await expect(tab).toBeVisible();
  await expect(demo.locator('.bash-log')).toContainText('/home/tom');

  // An ended session leaves the list. A new shell starts empty.
  await demo.getByLabel('Detach Bash').click();
  await question.getByRole('button', { name: 'End session' }).click();
  await expect(tab).toBeHidden();
  await expect(row).toBeHidden();
  await demo.locator('#demo-new').click();
  await expect(demo.locator('.bash-log')).toBeEmpty();

  // Another card takes back what this one changed.
  await card(/Persistent sessions/).click();
  await page.keyboard.press('Escape');
  await expect(question).toBeHidden();
  await card(/Persistent sessions/).click();
  await question.getByRole('button', { name: 'End session' }).click();
  await card(/TUI/).click();
  await expect(tab).toBeHidden();
  await expect(demo.locator('.tree')).toBeVisible();
  await demo.locator('[data-side=sessions]').click();
  await expect(row).toBeVisible();
});

test('switch between the cards of the demo without leaving traces', async ({ page }) => {
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto('/');
  const demo = page.locator('#tour');
  const card = (name) => demo.locator('[data-show=' + name + ']');
  const files = demo.locator('.files');
  const question = demo.getByRole('dialog', { name: 'Close tab?' });

  // A pane that was closed stays closed.
  await files.locator('[data-hide]').click();
  await card('session').click();
  await demo.locator('#demo-search').click();
  await expect(question).toBeHidden();
  await page.keyboard.press('Escape');
  await card('chat').click();
  await expect(files).toBeHidden();

  // Files cannot push out the session, whatever the layout.
  await card('split').click();
  await demo.locator('[data-resize=files]').focus();
  for (let i = 0; i < 60; i++) await page.keyboard.press('ArrowRight');
  await card('chat').click();
  expect((await demo.locator('.running').boundingBox()).width).toBeGreaterThan(250);

  await files.locator('[data-hide]').click();
  await demo.locator('[data-resize=editor]').focus();
  for (let i = 0; i < 60; i++) await page.keyboard.press('ArrowRight');
  await card('split').click();
  await card('chat').click();
  expect((await demo.locator('.running').boundingBox()).width).toBeGreaterThan(250);

  // An empty folder in icon view does not break the list.
  await card('files').click();
  const view = async (name) => {
    await demo.locator('#files-view').click();
    await demo.locator('.popup').getByText(name).click();
  };
  await view('Icon view');
  await expect(demo.locator('.tree [aria-current]')).toHaveAttribute('data-path', 'src');
  await demo.locator('.tree [data-path=".github"]').click();
  await view('Show hidden files');
  await card('chat').click();
  await expect(demo.locator('.tree [data-path="src"]')).toBeVisible();

  // The draft of an ended shell is gone, and the layout can be restored.
  await demo.locator('#demo-new').click();
  await demo.getByLabel('Demo command').fill('half a command');
  await demo.getByLabel('Detach Bash').click();
  await question.getByLabel('Remember my choice').check();
  await question.getByRole('button', { name: 'End session' }).click();
  await expect(demo.locator('.sessions [data-session=agent]')).toBeFocused();
  await demo.locator('#demo-new').click();
  await expect(demo.getByLabel('Demo command')).toHaveValue('');
  await demo.locator('#restore-layout').click();
  await demo.locator('#demo-new').click();
  await demo.getByLabel('Detach Bash').click();
  await expect(question).toBeVisible();
  expect(errors).toEqual([]);
});

test('restore the original demo layout without losing edits or session drafts', async ({
  page,
}) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const restore = page.locator('#restore-layout');
  const files = demo.locator('.files');
  const editor = demo.getByLabel('Demo editor');
  const initial = await files.boundingBox();
  await editor.fill('fn main() {}');
  await demo.getByLabel('Resize Files').press('ArrowRight');
  const grip = demo.getByLabel('Move session pane');
  await grip.dragTo(files);
  expect((await demo.locator('.running').boundingBox()).x).toBeLessThan(
    (await files.boundingBox()).x,
  );
  await grip.click();
  expect((await demo.locator('.running').boundingBox()).x).toBeGreaterThan(
    (await files.boundingBox()).x,
  );
  await grip.click();
  await expect(demo.getByLabel('Pin Editor across sessions')).toHaveAttribute('aria-pressed', 'true');
  await demo.getByLabel('Chat message').fill('Explain my edits');
  await demo.getByLabel('Open Bash session').click();
  await demo.getByLabel('Demo command').fill('ls src');
  await demo.getByLabel('Pin Editor across sessions').click();
  await demo.getByLabel('Close Editor').click();
  await demo.getByLabel('Close left pane').click();
  await demo.getByLabel('Close demo window').click();
  await restore.click();
  await expect(editor).toBeVisible();
  await expect(editor).toHaveValue('fn main() {}');
  const restored = await files.boundingBox();
  expect(restored.x).toBe(initial.x);
  expect(restored.width).toBe(initial.width);
  await expect(demo.getByLabel('Pin Editor across sessions')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(demo.getByLabel('Chat mode')).toHaveAttribute('aria-pressed', 'true');
  await expect(demo.getByLabel('Chat message')).toHaveValue('Explain my edits');
  await demo.getByLabel('Open Bash session').click();
  await expect(demo.getByLabel('Demo command')).toHaveValue('ls src');
  await demo.getByLabel('Minimize demo window').click();
  await restore.click();
  await expect(editor).toBeInViewport();
});

test('edit files from the split view and keep their drafts when the window reopens', async ({
  page,
}) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const edit = demo.getByLabel('Demo editor');
  await expect(edit).toHaveValue(/fn main/);
  await edit.click({ position: { x: 12, y: 13 } });
  expect(await edit.evaluate((el) => el.value.slice(el.selectionStart, el.selectionEnd))).toBe(
    'mod city;\n',
  );
  const file = (name) => demo.getByRole('button', { name, exact: true });
  await file('config').click();
  await expect(file('atlas.json')).toBeHidden();
  await expect(demo.locator('#permissions')).toHaveText(/0755/);
  await file('config').click();
  await file('atlas.json').click();
  await expect(edit).toHaveValue(/"projection": "mercator"/);
  await expect(demo.locator('#edit-path')).toHaveText('~/atlas/config/atlas.json');
  await expect(demo.locator('#language')).toHaveText('JSON');
  await expect(demo.locator('#permissions')).toContainText('0644');
  await edit.fill('{"city":"東京"}');
  await expect(demo.locator('#file-size')).toHaveText('17 B');
  await file('build.sh').click();
  await expect(edit).toHaveValue(/cargo test/);
  await expect(demo.locator('#permissions')).toContainText('0755');
  await file('README.md').click();
  await expect(edit).toHaveValue(/^# Atlas/);
  expect(await demo.locator('.tree').evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await file('atlas.json').click();
  await demo.getByLabel('Close demo window').click();
  await expect(demo.getByText('Session 1 is still running.')).toBeVisible();
  await demo.getByText('Reopen window').click();
  await expect(edit).toHaveValue('{"city":"東京"}');
  await demo.getByLabel('Reload original file').click();
  await demo.getByText('Discard edits to config/atlas.json').click();
  await expect(edit).toHaveValue(/"projection": "mercator"/);
});

test('share a conversation between Terminal and Chat while keeping Bash separate', async ({
  page,
}) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  await demo.getByRole('button', { name: 'Cancel' }).click();
  await expect(demo.getByRole('log')).toContainText('I left src/main.rs unchanged.');
  await demo.getByText('Terminal suggestions').click();
  await demo.getByText('How does this project start?', { exact: true }).click();
  await demo.getByLabel('Chat message').press('Enter');
  await expect(demo.locator('.messages')).toContainText('Cargo runs main()');
  await demo.getByLabel('Terminal mode').click();
  await expect(demo.getByRole('log')).toContainText('Cargo runs main()');
  await demo.getByLabel('Open Bash session').click();
  const input = demo.getByLabel('Demo command');
  await expect(demo.locator('.terminal')).toHaveText('tom@my-computer:~$', { useInnerText: true });
  await expect(demo.locator('.agent-status')).toBeHidden();
  await expect(input).toBeFocused();
  const prompt = await demo.locator('.command .bash-prompt').boundingBox();
  const field = await input.boundingBox();
  expect(Math.abs(prompt.y - field.y)).toBeLessThan(3);
  expect(field.y - (await demo.locator('.terminal').boundingBox()).y).toBeLessThan(24);
  await input.fill('pwd');
  await input.press('Enter');
  await expect(demo.locator('.bash-log')).toContainText('tom@my-computer:~$ pwd /home/tom', {
    useInnerText: true,
  });
  await input.fill('cat src/main.rs');
  await input.press('Enter');
  await expect(demo.locator('.bash-log')).toContainText('fn main');
  await demo.getByRole('button', { name: 'Sessions', exact: true }).click();
  await demo.locator('.sessions [data-session=agent]').click();
  await demo.getByLabel('Chat mode').click();
  await expect(demo.locator('.messages')).toContainText('Cargo runs main()');
  await expect(demo.locator('.messages')).not.toContainText('cat src/main.rs');
  await demo.getByRole('button', { name: 'Find in conversation' }).click();
  const messages = demo.locator('.matches button');
  await expect(messages.first()).toContainText('Cargo runs main()');
  const question = 'How does this project start?';
  await expect(messages.nth(1)).toHaveText(question);
  await demo.getByRole('textbox', { name: 'Find in conversation' }).fill(question);
  await expect(messages).toHaveCount(1);
});

test('answer the permission request in Chat and see the same session in Terminal', async ({
  page,
}) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const chat = demo.getByRole('log', { name: 'Chat' });
  const message = demo.getByLabel('Chat message');
  await expect(demo.getByLabel('Chat mode')).toHaveAttribute('aria-pressed', 'true');
  await expect(chat.getByRole('table')).toContainText('Tokyo');
  await expect(chat.getByRole('link')).toHaveAttribute('href', /^https:\/\/doc\.rust-lang\.org/);
  const calls = chat.getByRole('button', { name: 'Ran 1 command, read 2 files' });
  await expect(chat.getByText('Read · src/city.rs')).toBeHidden();
  await calls.click();
  await expect(chat.getByText('Read · src/city.rs')).toBeVisible();
  await chat.locator('.message.claude').getByRole('button', { name: 'Source' }).click();
  await expect(chat).toContainText('| Paris | 48.86 | 2.35 |');
  await chat.getByRole('button', { name: 'Preview' }).click();

  // Claude Code hides its status line here. The demo keeps it in view.
  await expect(demo.locator('.agent-status')).toBeVisible();

  // Nothing is chosen in advance, and a draft waits for the answer.
  const request = demo.getByRole('form', { name: 'Tool permission requested' });
  await expect(request.getByRole('radio', { checked: true })).toHaveCount(0);
  await message.fill('Explain this file');
  await message.press('Enter');
  await expect(message).toHaveValue('Explain this file');
  await expect(request.getByLabel('Yes')).toBeFocused();
  await page.keyboard.press('F6');
  await expect(demo.locator('.dialog')).toContainText('Do you want to edit main.rs?');
  await expect(demo.getByRole('log')).toContainText('Oslo: 59.91, 10.75');
  await page.keyboard.press('F6');
  await request.getByText('Yes', { exact: true }).click();
  await request.getByRole('button', { name: 'Confirm' }).click();
  await expect(request).toBeHidden();
  await expect(message).toBeFocused();
  await expect(message).toHaveValue('Explain this file');
  await chat.getByRole('button', { name: 'src/main.rs:10' }).click();
  await expect(demo.getByLabel('Demo editor')).toHaveValue(/"Oslo".*\n.*"Lima", -12\.05/);
  await expect(demo.locator('#caret')).toHaveText('Ln 10, Col 1');
  await demo.getByLabel('Terminal mode').click();
  await expect(demo.getByRole('log')).toContainText('Lima is in the list.');
  await demo.getByLabel('Demo command').fill('cargo run');
  await page.keyboard.press('Enter');
  await expect(demo.getByRole('log')).toContainText('Lima: -12.05, -77.04');

  // Any coding agent typed in the shell leads back to the one in the demo.
  await demo.getByRole('button', { name: 'Open Bash session' }).click();
  for (const command of ['claude', 'codex --yolo', 'agy', 'opencode', 'dsh']) {
    await demo.locator('.bash-tab [data-session]').click();
    await expect(demo.getByLabel('Demo command')).toBeVisible();
    await demo.getByLabel('Demo command').fill(command);
    await page.keyboard.press('Enter');
    await expect(demo.getByRole('log')).toContainText('Lima is in the list.');
  }
});

test('use the menus of the demo as in the app', async ({ page }) => {
  await page.goto('/');
  const demo = page.locator('#tour');
  const file = demo.locator('.tree [data-path="src/city.rs"]');
  await file.click({ button: 'right' });
  await expect(demo.getByRole('menuitem').first()).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(demo.getByRole('menuitem', { name: 'Properties' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(demo.locator('.picker')).toContainText('Lines: ');
  await expect(demo.locator('.picker')).toContainText('SHA-256: ');
  await expect(demo.getByRole('button', { name: 'Clear all' })).toBeHidden();
  await page.keyboard.press('Escape');
  await file.click({ button: 'right' });
  await demo.getByRole('menuitem', { name: 'Open in Editor' }).click();
  await expect(demo.getByLabel('Demo editor')).toHaveValue(/pub struct City/);

  const hidden = demo.locator('.tree [data-path=".gitignore"]');
  await expect(hidden).toBeVisible();
  await demo.getByRole('button', { name: 'View', exact: true }).click();
  await demo.getByRole('menuitemcheckbox', { name: 'Show hidden files' }).click();
  await expect(hidden).toBeHidden();

  await demo.getByLabel('Open Bash session').hover();
  await demo.locator('.launcher').getByRole('button', { name: 'Terminal' }).click();
  await expect(demo.getByLabel('Demo command')).toBeVisible();
});

test('ask for permission in the language of the page', async ({ page }) => {
  await page.goto('/ja/#tour');
  await expect(page.locator('.ask legend')).toHaveText('main.rsを編集しますか？');
  await page.getByRole('button', { name: '端末モード' }).click();
  await expect(page.locator('.dialog')).toContainText('main.rsを編集しますか？');
});

test('read Chat on a narrow phone without scrolling sideways', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto('/#tour');
  const overflow = (selector) =>
    page.locator(selector).evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(await overflow('html')).toBe(0);
  expect(await overflow('.messages')).toBe(0);
  await page.getByLabel('Terminal mode').click();
  await page.locator('.dialog button', { hasText: 'Yes' }).click();
  await page.getByLabel('Chat mode').click();
  await expect(page.locator('.messages')).toContainText('Lima is in the list.');
  expect(await overflow('.messages')).toBe(0);
});

test('the demo has the sidebar and title bar buttons of the app', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  for (const [i, name] of ['Files', 'Git', 'Sessions'].entries()) {
    await expect(demo.locator('[data-side]').nth(i)).toHaveAccessibleName(name);
    await expect(demo.locator('[data-side]').nth(i)).toHaveAttribute('title', name);
  }
  await expect(demo.locator('[data-side]')).toHaveCount(3);
  await demo.locator('[data-side=git]').click();
  await expect(demo.locator('.commits li').first()).toContainText('HEAD · main');
  await demo.locator('[data-side=sessions]').click();
  const rows = demo.locator('.sessions .two-lines > span');
  await expect(rows).toHaveText([/^1\s*~\/atlas$/, /Needs approval\s*PID 4127/, /^2\s*~/, /Running\s*PID/]);
  await demo.locator('[data-side=git]').click();
  await demo.getByRole('button', { name: 'Worktree' }).click();
  await expect(demo.locator('.worktree')).toHaveText('Working tree clean');
  await demo.getByLabel('Demo editor').fill('fn main() {}');
  await demo.getByRole('button', { name: 'Worktree' }).click();
  await expect(demo.locator('.worktree')).toHaveText('Working tree clean');
  await demo.getByRole('button', { name: 'Refresh', exact: true }).click();
  await expect(demo.locator('.worktree')).toHaveText('Working tree clean');
  await demo.getByRole('button', { name: 'Unread notifications' }).click();
  await expect(demo.locator('#demo-notifications')).toHaveAttribute('data-unread', '1');
  await expect(demo.locator('.matches button')).toHaveText(/1\s*09:41\s*Needs approval\s*~\/atlas/);
  await demo.locator('.matches button').click();
  await expect(demo.locator('#demo-notifications')).not.toHaveAttribute('data-unread');
  await demo.getByRole('button', { name: 'Notifications', exact: true }).click();
  await expect(demo.locator('.picker')).not.toContainText('Needs approval');
  await page.reload();
  await demo.getByRole('button', { name: 'Unread notifications' }).click();
  await expect(demo.locator('.picker')).toContainText('Needs approval');
  await demo.getByRole('button', { name: 'Clear' }).click();
  await expect(demo.locator('.picker')).not.toContainText('Needs approval');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Escape');
  await expect(demo.locator('.picker')).toBeHidden();
  await demo.getByRole('button', { name: 'Tools' }).click();
  await expect(demo.locator('.matches button')).toHaveText(['Screenshot', 'Pick a color']);
  await demo.locator('.matches button').last().click();
  await expect(page).toHaveURL(/docs\/guide\/terminal\/#pick-a-color$/);
});

test('show the space before the options of a command', async ({ page }) => {
  // The ligature for two dashes in Geist Mono covers a space before them.
  await page.goto('/docs/cli/');
  for (const code of ['article p code', 'article pre code'])
    await expect(page.locator(code).first()).toHaveCSS('font-variant-ligatures', 'none');
});

test('find a file and resize panes in a maximized demo', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  await demo.getByLabel('Maximize demo window').click();
  const files = demo.locator('.files');
  const width = (await files.boundingBox()).width;
  await demo.getByLabel('Resize Files').press('ArrowRight');
  expect((await files.boundingBox()).width).toBeGreaterThan(width);
  const search = demo.getByRole('textbox', { name: 'Search files and commands' });
  await demo.locator('#demo-search').click();
  await search.fill('open bash');
  await page.keyboard.press('Enter');
  await expect(demo.locator('.bash-tab')).toBeVisible();
  await demo.locator('#demo-search').click();
  await search.fill('cities');
  await page.keyboard.press('Enter');
  await expect(demo.getByLabel('Demo editor')).toHaveValue(/^name,latitude/);
  await page.keyboard.press('Escape');
  await expect(demo).not.toHaveClass(/maximized/);
});

test('drag dividers with the pointer on either side of the session', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const center = async (handle) => {
    const box = await handle.boundingBox();
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  };
  for (const side of ['right', 'left']) {
    if (side === 'left') await demo.getByLabel('Move session pane').click();
    for (const name of ['Resize Files', 'Resize Editor']) {
      const handle = demo.getByLabel(name);
      const start = await center(handle);
      await page.mouse.move(start.x, start.y);
      await page.mouse.down();
      await page.mouse.move(start.x - 40, start.y);
      await page.mouse.up();
      expect(Math.abs((await center(handle)).x - start.x + 40)).toBeLessThan(3);
      const size = Number(await handle.getAttribute('aria-valuenow'));
      expect(size).toBeGreaterThan(0);
      const before = (await center(handle)).x;
      await handle.press('ArrowRight');
      expect((await center(handle)).x).toBeGreaterThan(before + 10);
      const change = Number(await handle.getAttribute('aria-valuenow')) - size;
      expect(Math.sign(change)).toBe(side === 'right' ? 1 : -1);
    }
  }
});

test('keep search open while an input method uses Enter and Escape', async ({ page }) => {
  const compose = (field, key) =>
    field.evaluate((node, key) => {
      const options = { key, isComposing: true, bubbles: true, cancelable: true };
      node.dispatchEvent(new KeyboardEvent('keydown', options));
    }, key);
  await page.goto('/#tour');
  await page.locator('#demo-search').click();
  const picker = page.getByRole('textbox', { name: 'Search files and commands' });
  await picker.fill('cities');
  for (const key of ['Enter', 'Escape']) {
    await compose(picker, key);
    await expect(picker).toHaveValue('cities');
    await expect(picker).toBeVisible();
  }
  await page.goto('/docs/');
  const search = page.getByRole('searchbox');
  await search.fill('reattach and restore');
  await expect(page.locator('#results a').first()).toBeVisible();
  for (const key of ['Enter', 'Escape']) await compose(search, key);
  // Leave time for a mistaken navigation to start.
  await page.waitForTimeout(300);
  await expect(page).toHaveURL(/\/docs\/$/);
  await expect(search).toHaveValue('reattach and restore');
});

test('show the antenna signal when the 3D robot cannot download', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.route(/\/robot\.[^/]+\.js$/, (route) => route.abort('aborted'));
  await page.goto('/');
  const antenna = page.locator('.mascot .antenna');
  for (let i = 0; i < 2; i++) {
    await antenna.getByRole('button').click();
    await expect(antenna).toHaveClass(/signal/);
    await expect(antenna).not.toHaveClass(/signal/);
  }
});

test('open a file from a phone, then return to the same session', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 780 });
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  await demo.locator('[data-pane=files]').click();
  await demo.getByText('city.rs', { exact: true }).click();
  await expect(demo.getByLabel('Demo editor')).toBeVisible();
  await expect(demo.getByLabel('Demo editor')).toHaveValue(/struct City/);
  await demo.getByLabel('Chat mode').click();
  await expect(demo.getByLabel('Chat message')).toBeVisible();
});

test('show the two specific performance measurements and respect reduced motion', async ({
  page,
}) => {
  await page.goto('/#performance');
  const section = page.locator('#performance');
  await expect(section).toContainText('0.329 ms');
  await expect(section).toContainText('18.7 MiB');
  await expect(section.getByRole('link', { name: /Chat layout/ })).toHaveAttribute(
    'href',
    /markdown-layout-during-streaming-replies/,
  );
  const bolt = section.locator('.flash');
  await expect(bolt).toHaveCSS('animation-name', 'none');
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await expect(bolt).not.toHaveCSS('animation-name', 'none');
  await page.locator('#tour').scrollIntoViewIfNeeded();
  await expect(bolt).toHaveCSS('animation-name', 'none');
});

test('choose the current Linux packages and open their verification guide', async ({ page }) => {
  await page.goto('/');
  const release = await page.locator('.pitch .version').getAttribute('href');
  const tag = release.split('/').pop();
  await page.getByRole('link', { name: 'All platforms' }).click();
  await expect(page.locator('#download table')).toHaveCount(3);
  const phase = readFileSync('../Cargo.toml', 'utf8').match(/^release-phase = "([^"]+)"/m)[1];
  await expect(page.locator('.pitch .version')).toHaveText(tag + ' (' + phase + ')');
  await expect(page.locator('#download .version')).toHaveText(tag + ' (' + phase + ')');
  await expect(page.locator('#download .version')).toHaveAttribute('href', release);
  const prefix = release.replace('/tag/', '/download/') + '/gladterm-';
  const version = tag.slice(1);
  for (const [name, arch, deb] of [['x64', 'x86_64', 'amd64'], ['ARM64', 'aarch64', 'arm64']]) {
    const links = page.locator('[data-system="Linux"] .package [data-arch="' + name + '"] a');
    const files = [
      version + '-linux-' + arch + '.AppImage',
      version + '-linux-' + deb + '.deb',
      version + '-linux-' + arch + '.rpm',
      version.replace('-', '') + '-1-' + arch + '.pkg.tar.zst',
      version + '-linux-' + arch + '.tar.gz',
    ];
    await expect(links).toHaveCount(files.length);
    for (const [i, file] of files.entries()) {
      await expect(links.nth(i)).toHaveAttribute('href', prefix + file);
      await expect(links.nth(i)).toHaveAccessibleName(new RegExp('Linux .* ' + name));
    }
  }
  for (const [name, arch] of [['Apple Silicon', 'aarch64'], ['Intel', 'x86_64']]) {
    const image = page.getByRole('link', { name: 'Download (macOS .dmg ' + name + ')' });
    await expect(image).toHaveAttribute('href', prefix + version + '-macos-' + arch + '.dmg');
  }
  for (const type of ['-setup.exe', '.zip']) {
    for (const [name, arch] of [['x64', 'x86_64'], ['ARM64', 'aarch64']]) {
      const file = page.getByRole('link', { name: 'Download (Windows ' + type + ' ' + name + ')' });
      await expect(file).toHaveAttribute('href', prefix + version + '-windows-' + arch + type);
    }
  }
  await page.setViewportSize({ width: 320, height: 640 });
  for (const row of await page.locator('.package').all()) {
    const boxes = await Promise.all((await row.getByRole('link').all()).map((link) => link.boundingBox()));
    const last = boxes.at(-1);
    expect(boxes[0].x + boxes[0].width).toBeLessThan(last.x);
    expect(last.x + last.width).toBeLessThanOrEqual(320);
    expect(last.height).toBeGreaterThanOrEqual(44);
  }
  await page.getByText('Verify and install').click();
  await expect(page.locator('article')).toContainText('refs/tags/' + tag);
});

test('copy installation commands and verify the script at the URL in the command', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/#download');
  for (const [label, command] of [
    ['Copy install.sh', 'curl -fsSL https://gladterm.com/install.sh | sh'],
    ['Copy Nix', 'nix profile add github:gladoffice/gladterm'],
    ['Copy Homebrew', 'brew install --cask gladoffice/tap/gladterm'],
  ]) {
    await page.getByRole('button', { name: label }).click();
    await expect(page.locator('.install-commands [role=status]')).toHaveText('Copied');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(command);
  }
  const response = await page.request.get('/install.sh');
  expect(response.ok()).toBe(true);
  const pins = JSON.parse(readFileSync('../packaging/linux.json', 'utf8'));
  const source = await response.text();
  expect(source).toMatch(/^#!\/bin\/sh\n/);
  expect(source).toContain(`version='${pins.version}'`);
  const { x86_64, aarch64 } = pins.sha256;
  expect(source.match(/\b[0-9a-f]{64}\b/g)).toEqual([x86_64, aarch64]);
  expect(source).toContain(`Linux/x86_64) digest='${x86_64}'`);
  expect(source).toContain(`Linux/aarch64) digest='${aarch64}'`);
});

test('recommend a published Linux build only for a recognized 64-bit platform', async ({ page }) => {
  await page.addInitScript(() => {
    const [platform, architecture, bitness] = location.search.slice(1).split(',');
    Object.defineProperty(navigator, 'userAgentData', { value: {
      platform,
      getHighEntropyValues: async () => ({ architecture, bitness }),
    } });
  });
  const primary = page.locator('#direct-download');
  const all = page.locator('#all-downloads');
  for (const [platform, arch] of [['Linux,x86,64', 'x64'], ['Linux,arm,64', 'ARM64']]) {
    await page.goto('/?' + platform);
    await expect(primary).toHaveAccessibleName('Download (Linux .AppImage ' + arch + ')');
    const column = page.locator('td.matched');
    await expect(column).toHaveCount(5);
    await expect(column.first()).toHaveAttribute('data-arch', arch);
    for (const [colorScheme, tint, ink] of [
      ['light', 'rgb(211, 248, 223)', 'rgb(16, 104, 60)'],
      ['dark', 'rgb(20, 59, 46)', 'rgb(133, 236, 173)'],
    ]) {
      await page.emulateMedia({ colorScheme });
      await expect(column.first()).toHaveCSS('background-color', tint);
      await expect(column.first().locator('svg')).toHaveCSS('color', ink);
      await expect(page.locator('.package td:not(.matched)').first()).not.toHaveCSS('background-color', tint);
    }
    await expect(primary).toHaveAttribute('href', await column.first().locator('a').getAttribute('href'));
    await expect(page.locator('.actions').getByRole('link')).toHaveCount(2);
    expect((await primary.boundingBox()).y).toBe((await all.boundingBox()).y);
  }
  for (const platform of ['Linux,,', 'Linux,arm,32', 'macOS,arm,64', 'Windows,x86,64', 'Android,arm,64']) {
    await page.goto('/?' + platform);
    await expect(primary).toBeHidden();
    await expect(page.locator('.actions').getByRole('link')).toHaveCount(1);
    await expect(all).toHaveAttribute('href', '#download');
    await expect(page.locator('td.matched')).toHaveCount(0);
  }
});

test('search the guides from a phone and jump to a specific heading', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/');
  await page.locator('#primary').getByRole('link', { name: 'Documentation' }).click();
  await page.waitForURL('**/docs/', { waitUntil: 'load' });
  await page.keyboard.press('/');
  const search = page.getByRole('searchbox');
  await expect(search).toBeFocused();
  await search.fill('reattach and restore');
  await search.press('Enter');
  await expect(page).toHaveURL(/workspace\/#reattach-and-restore$/);
  await expect(page.locator('#reattach-and-restore')).toBeInViewport();
  await expect(page.getByText('Attach available sessions', { exact: true }).first()).toBeVisible();
});

test('guide search takes readers directly to nested instructions', async ({ page }) => {
  for (const [heading, anchor] of [
    ['Move work to another window', 'move-work-to-another-window'],
    ['Files shortcuts', 'files-shortcuts'],
    ['Fonts & layout', 'fonts--layout'],
  ]) {
    await page.goto('/docs/');
    const search = page.getByRole('searchbox');
    await search.fill(heading);
    await expect(page.locator('#results a').first()).toContainText(heading);
    await search.press('Enter');
    await expect(page).toHaveURL(new RegExp('#' + anchor + '$'));
    await expect(page.getByRole('heading', { name: heading, exact: true })).toBeInViewport();
  }
});

test('return to the top of a guide from its outline', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/docs/cli/');
  const button = page.getByRole('button', { name: 'Go to top' });
  const first = page.locator('.outline > a').first();
  await expect(first).toBeVisible();
  await expect(button).toBeHidden();
  const { y } = await first.boundingBox();
  await page.mouse.move(700, 500);
  await page.mouse.wheel(0, 900);
  await expect(button).toBeVisible();
  expect((await first.boundingBox()).y).toBeLessThanOrEqual(y);
  await button.click();
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  await expect(button).toBeHidden();
});
test('guide search matches quotes, apostrophes and angle brackets', async ({ page }) => {
  await page.goto('/docs/');
  const entries = await (await page.request.get('/docs/search.json')).json();
  for (const { text, title } of entries) expect(text + title).not.toMatch(/&(quot|#39);/);
  const search = page.getByRole('searchbox');
  for (const mark of ['"', "'", '<']) {
    const { text } = entries.find((entry) => entry.text.includes(mark));
    const at = text.indexOf(mark);
    await search.fill(text.slice(Math.max(0, at - 12), at + 12));
    await expect(page.locator('#results a').first()).toBeVisible();
  }
});

test('all generated pages and section links resolve on narrow screens', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 740 });
  const pages = readdirSync('dist', { recursive: true })
    .filter((s) => s.endsWith('index.html'))
    .map((s) => '/' + s.slice(0, -10));
  test.setTimeout(pages.length * 1000);
  const targets = new Set(),
    links = new Set();
  targets.add('/licenses.txt');
  for (const url of pages) {
    const res = await page.goto(url);
    expect(res.status()).toBe(200);
    const found = await page.evaluate(() => ({
      width: document.body.scrollWidth,
      ids: Array.from(document.querySelectorAll('[id]'), (el) => el.id),
      links: Array.from(document.links)
        .filter((a) => a.origin === location.origin)
        .map((a) => a.pathname + a.hash),
      installers: document.querySelectorAll('a[href$="/install.sh"]').length,
    }));
    expect(found.width, url).toBeLessThanOrEqual(320);
    expect(found.installers, url).toBe(0);
    targets.add(url);
    for (const id of found.ids) targets.add(url + '#' + id);
    for (const path of found.links) links.add(decodeURI(path));
  }
  expect([...links].filter((path) => !targets.has(path))).toEqual([]);
});

test('keep command output across closing the demo and allow clearing it', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Terminal mode').click();
  await page.getByRole('button', { name: '2. No' }).click();
  const input = page.getByLabel('Demo command');
  await input.fill('ls');
  await input.press('Enter');
  await page.getByLabel('Close demo window').click();
  await page.getByText('Reopen window').click();
  const log = page.getByRole('log');
  await expect(log).toContainText('Cargo.toml');
  await input.fill('clear');
  await input.press('Enter');
  await expect(log).toBeEmpty();
});

test('redraw the smile on hover while keeping the blue outline still', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const brand = page.locator('header .brand');
  const mouth = brand.locator('.smile');
  await brand.hover();
  const frames = await mouth.evaluate((node) => {
    const a = node.getAnimations()[0];
    a.pause();
    const frame = (ms) => {
      a.currentTime = ms;
      const style = getComputedStyle(node);
      return [Number(style.opacity), parseFloat(style.strokeDashoffset)];
    };
    return [frame(0), frame(180), frame(550)];
  });
  expect(frames[0][0]).toBe(0);
  expect(frames[1][1]).toBeGreaterThan(0);
  expect(frames[1][1]).toBeLessThan(1);
  expect(frames[2]).toEqual([1, 0]);
  expect(
    await brand
      .locator('path')
      .first()
      .evaluate((path) => path.getAnimations().length),
  ).toBe(0);
});

test('preview the real editor and terminal palettes, then copy the three-pane Lua example', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.goto('/#customize');
  const studio = page.locator('.studio');
  const scheme = studio.getByLabel('UI scheme');
  const term = studio.getByLabel('Terminal theme');
  const edit = studio.getByLabel('Editor theme');
  const shared = studio.getByLabel('Always use scheme background');
  const sample = studio.locator('.sample');
  await expect(scheme.locator('option')).toHaveCount(10);
  await expect(term.locator('option')).toHaveCount(17);
  await expect(edit.locator('option')).toHaveCount(18);
  await expect(term).toHaveValue('GladTerm');
  await expect(term.locator('option').first()).toHaveText('GladTerm');
  await expect(edit).toHaveValue('');
  await expect(edit.locator('option').nth(1)).toHaveText('GladTerm');
  await expect(sample.locator('.keyword').first()).toHaveCSS('color', 'rgb(250, 132, 144)');
  await studio.getByLabel('Light theme').click();
  await expect(scheme.locator('option:checked')).toHaveText('Graphite Gray');
  await expect(scheme.locator('option').nth(1)).toHaveText('Sky');
  await expect(scheme.locator('option').nth(2)).toHaveText('Classic White');
  await expect(sample).toHaveCSS('background-color', 'rgb(245, 246, 247)');
  await shared.uncheck();
  await expect(sample).toHaveCSS('background-color', 'rgb(248, 251, 255)');
  await expect(sample.locator('.keyword').first()).toHaveCSS('color', 'rgb(188, 39, 64)');
  await term.selectOption({ label: 'GitHub' });
  await expect(sample).toHaveCSS('background-color', 'rgb(247, 247, 247)');
  await term.selectOption({ label: 'Catppuccin' });
  await studio.getByLabel('Dark theme').click();
  await expect(sample).toHaveCSS('background-color', 'rgb(30, 30, 46)');
  await edit.selectOption({ label: 'GitHub' });
  await scheme.selectOption({ label: 'Sky' });
  await expect(sample).toHaveCSS('background-color', 'rgb(13, 17, 23)');
  await expect(sample.locator('.command-line')).toHaveCSS('background-color', 'rgb(30, 30, 46)');
  await expect(sample.locator('.samplebar')).toHaveCSS('background-color', 'rgb(27, 40, 57)');
  await shared.check();
  await expect(sample).toHaveCSS('background-color', 'rgb(16, 21, 30)');
  await expect(sample.locator('.command-line')).toHaveCSS('background-color', 'rgb(16, 21, 30)');
  await studio.getByRole('button', { name: 'Chat' }).click();
  await expect(sample.locator('.question')).toBeVisible();
  await expect(sample.locator('.question')).toHaveCSS('background-color', 'rgb(33, 49, 73)');
  await shared.uncheck();
  await studio.getByText('Layout', { exact: true }).click();
  await expect(sample.getByText('PTY 3')).toBeVisible();
  await expect(sample.locator('.layout>div').first()).toHaveCSS(
    'background-color',
    'rgb(30, 30, 46)',
  );
  await studio.getByLabel('Copy Lua script').click();
  const example = readFileSync('../examples/window.lua', 'utf8')
    .trim()
    .split('\n')
    .filter((line) => !line.startsWith('--'))
    .join('\n');
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(example + '\n');
});

test('compare regional glyphs and toggle programming ligatures on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/#fonts');
  const specimen = page.locator('#fonts');
  const first = specimen.locator('g.active path').first();
  const cn = await first.getAttribute('d');
  await specimen.getByRole('button', { name: 'JP', exact: true }).click();
  await expect(specimen.locator('.caption')).toContainText('Japan');
  await expect(first).not.toHaveAttribute('d', cn);
  await specimen.getByLabel('Sample font').selectOption({ label: 'Geist Mono' });
  const operators = specimen.locator('.operators');
  await expect(operators).toHaveCSS('font-family', 'GeistMono');
  await expect(operators).toHaveCSS('font-feature-settings', /ss11/);
  await specimen.getByLabel('Ligatures').uncheck();
  await expect(operators).toHaveCSS('font-feature-settings', /calt.*0/);
  await expect(specimen).toContainText('eight parts of GladTerm');
  await specimen.getByRole('link', { name: 'Explore typography settings' }).click();
  await expect(page.locator('article #fonts--layout')).toBeInViewport();
  const roles = page.getByRole('table').filter({ hasText: 'Font role' }).locator('tbody tr');
  await expect(roles).toHaveCount(8);
  await expect(roles.filter({ hasText: 'Tool panes' })).toHaveCount(1);
});

test('follow the system until a visitor chooses a site theme, independently of the palette demo', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/');
  const root = page.locator('html');
  await expect(root).toHaveCSS('color-scheme', 'dark');
  await expect(page.locator('.screen')).toHaveCSS('background-color', 'rgb(27, 27, 27)');
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(root).toHaveCSS('color-scheme', 'light');
  await expect(page.locator('.screen')).toHaveCSS('background-color', 'rgb(27, 27, 27)');
  await page.getByLabel('Use light demo colors').click();
  await expect(page.locator('.screen')).toHaveCSS('background-color', 'rgb(245, 246, 247)');
  await expect(page.locator('#fonts .cjk')).toHaveCSS(
    'font-size',
    await page
      .locator('#fonts p')
      .first()
      .evaluate((p) => getComputedStyle(p).fontSize),
  );
  const studio = page.locator('.studio');
  await studio.getByLabel('Light theme').click();
  await page.getByRole('button', { name: 'Switch to dark mode' }).click();
  await expect(root).toHaveCSS('background-color', 'rgb(12, 19, 30)');
  await expect(studio.locator('.sample')).toHaveCSS('background-color', 'rgb(245, 246, 247)');
  await page.locator('#primary a[href="/docs/"]').click();
  await page.locator('#chapters').getByText('Appearance and themes', { exact: true }).click();
  await expect(page.locator('article')).toHaveCSS('color', 'rgb(201, 214, 232)');
  await page.reload();
  await expect(root).toHaveCSS('color-scheme', 'dark');
  await page.getByRole('button', { name: 'Switch to light mode' }).click();
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.locator('header .brand').click();
  await expect(root).toHaveCSS('color-scheme', 'light');
});

test('open the English menu from mobile docs and keep the current section and theme', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 740 });
  await page.goto('/docs/theme/#language');
  const language = page.locator('header summary');
  await language.click();
  const english = page.getByRole('link', { name: 'English', exact: true });
  await expect(english).toBeInViewport();
  await expect(english).toHaveAttribute('href', '/docs/theme/');
  await english.click();
  await expect(page).toHaveURL(/theme\/#language$/);
  await expect(language).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(english).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(english).toBeHidden();
  await page.getByRole('button', { name: 'Switch to dark mode' }).click();
  await expect(page.locator('#primary a[href="/docs/"]')).toBeInViewport();
  await expect(page.locator('html')).toHaveCSS('color-scheme', 'dark');
  await expect(page.locator('article code').first()).toHaveCSS(
    'background-color',
    'rgb(29, 43, 62)',
  );
});

test('open the site credits and find the font, icon, renderer and theme notices', async ({
  page,
}) => {
  await page.goto('/docs/');
  await page.getByRole('link', { name: 'Site licenses' }).click();
  const text = await page.locator('body').innerText();
  const index = text.split('\n\n')[1];
  for (const name of [
    'Geist',
    'Source Han Sans',
    'JetBrains Mono',
    'Cascadia Code',
    'Lucide',
    'Material Icon Theme',
    'Three.js',
    'Terminal and editor palettes',
  ])
    expect(index).toContain(name);
  for (const entry of [
    'The Geist Project Authors',
    'Lucide Icons and Contributors',
    'three.js authors',
    'GladTerm terminal and editor palette credits',
  ])
    expect(text).toContain(entry);
});

test('change the homepage language and open its documentation', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/');
  const languages = page.locator('.language-list a');
  await page.locator('header summary').click();
  await expect(languages).toHaveText([
    'English',
    'Français',
    'Español',
    '简体中文',
    '繁體中文',
    '日本語',
    '한국어',
  ]);
  const headings = new Set();
  for (const locale of ['fr', 'es', 'zh', 'zh-Hant', 'ja', 'ko', 'en']) {
    if (locale !== 'fr') await page.locator('header summary').click();
    await page.locator('.language-list a[lang="' + locale + '"]').click();
    await expect(page.locator('html')).toHaveAttribute('lang', locale);
    const path = locale === 'en' ? '/' : '/' + locale + '/';
    expect(new URL(page.url()).pathname).toBe(path);
    const canonical = 'https://gladterm.com' + path;
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', canonical);
    await expect(page.locator('link[hreflang="' + locale + '"]')).toHaveAttribute('href', canonical);
    const heading = await page.locator('h1').innerText();
    expect(headings.has(heading)).toBe(false);
    headings.add(heading);
    await expect(page.locator('.language-list [aria-current]')).toHaveAttribute('lang', locale);
    await expect(page.locator('link[hreflang]')).toHaveCount(8);
    const docs = 'a[href="' + path + 'docs/"]';
    const label = await page.locator('#primary ' + docs).getAttribute('title');
    await expect(page.locator('.release-info ' + docs)).toHaveText(label);
    await page.locator('#theme').click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.locator('#theme').click();
    if (locale === 'zh' || locale === 'zh-Hant') {
      const term = locale === 'zh' ? '终端' : '終端';
      const headline = locale === 'zh' ? '可定制终端' : '可自訂終端';
      await expect(page.locator('h1')).toContainText(headline);
      await expect(page.locator('meta[name="description"]')).toHaveAttribute(
        'content',
        new RegExp(term),
      );
      await expect(page.locator('meta[property="og:title"]')).toHaveAttribute(
        'content',
        new RegExp(headline),
      );
      if (locale === 'zh-Hant') await expect(page.locator('#fonts')).toContainText('字型');
    }
  }
  await page.locator('header summary').click();
  await page.locator('.language-list a[lang="es"]').click();
  await page.locator('.release-info a[href="/es/docs/"]').click();
  await expect(page.locator('html')).toHaveAttribute('lang', 'es');
  await expect(page.locator('article h1')).toBeVisible();
});

test('keep the guide and its section when changing the language', async ({ page }) => {
  await page.goto('/docs/theme/#language');
  for (const [locale, heading] of [
    ['ja', '言語'],
    ['fr', 'Langue'],
  ]) {
    await page.locator('header summary').click();
    await page.locator('.language-list a[lang="' + locale + '"]').click();
    await expect(page).toHaveURL('/' + locale + '/docs/theme/#language');
    await expect(page.locator('html')).toHaveAttribute('lang', locale);
    await expect(page.locator('#language')).toBeInViewport();
    await expect(page.locator('#language')).toHaveText(heading);
  }
  await expect(page.locator('article[lang=en]')).toHaveCount(0);
  await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
    'href',
    'https://gladterm.com/fr/docs/theme/',
  );
  await page.getByRole('searchbox').fill('settings.json');
  await expect(page.locator('#results a').first()).toHaveAttribute('href', /^\/fr\/docs\//);
  await page.keyboard.press('Escape');
  await page.locator('#chapters a').first().click();
  await expect(page).toHaveURL('/fr/docs/');
  await page.locator('header .brand').click();
  await expect(page).toHaveURL('/fr/');
});

test('a guide without a translation shows the English text with a note', async ({ page }) => {
  const name = readdirSync('dist/docs').find(
    (name) => existsSync(`../docs/${name}.md`) && !existsSync(`../docs/i18n/fr/${name}.md`),
  );
  test.skip(!name, 'Every guide has a French translation.');
  const path = '/docs/' + name + '/';
  const article = page.locator('article');
  await page.goto(path);
  const english = await article.innerText();
  await page.goto('/fr' + path);
  await expect(article).toHaveAttribute('lang', 'en');
  expect(await article.innerText()).toBe(english);
  // Search engines get the English address.
  await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
    'href',
    'https://gladterm.com' + path,
  );
  await expect(page.getByRole('note').getByRole('link')).toHaveAttribute('href', path);
});

test('translated guides keep the sections and links of the English guides', async ({
  page,
  request,
}) => {
  const sitemap = await (await request.get('/sitemap.xml')).text();
  const paths = Array.from(sitemap.matchAll(/gladterm\.com(\/[^/<]+)(\/docs\/[^<]*)</g));
  test.skip(!paths.length, 'No guide has a translation yet.');
  const read = async (path) =>
    page.evaluate(
      (html) => {
        const doc = new DOMParser().parseFromString(html, 'text/html');
        const all = (selector, name) =>
          Array.from(doc.querySelectorAll(selector), (el) => el.getAttribute(name));
        return {
          ids: all('article :is(h1, h2, h3, h4, h5, h6)', 'id'),
          links: all('article a', 'href').sort(),
          versions: all('link[hreflang]', 'href'),
        };
      },
      await (await request.get(path)).text(),
    );
  for (const [, prefix, path] of paths) {
    const guide = await read(prefix + path);
    const english = await read(path);
    expect(guide.ids, prefix + path).toEqual(english.ids);
    expect(guide.links, prefix + path).toEqual(
      english.links.map((href) => (href.startsWith('/') ? prefix + href : href)).sort(),
    );
    expect(guide.versions).toEqual(english.versions);
    expect(guide.versions).toContain('https://gladterm.com' + prefix + path);
  }
  const [, prefix, path] = paths.find(([, , path]) => path !== '/docs/');
  await page.goto(prefix + path);
  const heading = page.locator('article h1');
  const title = await heading.innerText();
  await page.goto(prefix + '/docs/');
  await page.getByRole('searchbox').fill(title);
  const result = page.locator('#results a').first();
  await expect(result).toHaveAttribute('href', new RegExp('^' + prefix + path + '(#|$)'));
  await result.click();
  await expect(page).toHaveURL(({ pathname }) => pathname === prefix + path);
  await expect(heading).toHaveText(title);
});

test('open languages by hover or Tab and browse them with arrow keys', async ({ page }) => {
  await page.goto('/');
  const trigger = page.locator('.language summary');
  const menu = page.locator('.language-list');
  const theme = page.locator('#theme');
  const repo = page.getByRole('link', { name: 'GitHub', exact: true });
  await trigger.hover();
  await expect(menu).toBeVisible();
  await menu.locator('[lang=fr]').hover();
  await expect(menu).toBeVisible();
  await theme.hover();
  await expect(menu).toBeHidden();
  await theme.focus();
  await page.keyboard.press('Shift+Tab');
  await expect(trigger).toBeFocused();
  await expect(menu).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(theme).toBeFocused();
  await expect(menu).toBeHidden();
  await page.keyboard.press('Tab');
  await expect(repo).toBeFocused();
  await expect(repo).toHaveAttribute('href', 'https://github.com/gladoffice/gladterm');
  await expect(repo.locator('svg')).toBeVisible();
  expect((await repo.boundingBox()).x).toBeGreaterThan((await theme.boundingBox()).x);
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('ArrowUp');
  await expect(menu.locator('[lang=ko]')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(menu.locator('[lang=en]')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
});

test('tap the language icon on a phone and read the selected homepage', async ({ browser }) => {
  const page = await browser.newPage({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 320, height: 680 },
  });
  watch(page.context());
  await page.goto('/');
  await page.locator('.language summary').tap();
  await page.locator('.language-list [lang=ja]').tap();
  await expect(page.locator('html')).toHaveAttribute('lang', 'ja');
  await expect(page.locator('h1')).toContainText('AI時代');
  await page.close();
});

test('use the header and version links to read the docs on narrow and wide screens', async ({
  page,
}) => {
  for (const width of [320, 1366]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/');
    await page.evaluate(() => document.fonts.ready);
    const nav = page.locator('#primary');
    const book = nav.getByRole('link', { name: 'Documentation', exact: true });
    await expect(book).toHaveAttribute('title', 'Documentation');
    await expect(book.locator('svg')).toBeVisible();
    for (const control of [book, nav.locator('summary'), nav.locator('#theme'), nav.locator('.github')]) {
      await expect(control).toBeInViewport({ ratio: 1 });
    }
    const info = page.locator('.release-info');
    const version = info.locator('.version');
    const docs = info.getByRole('link', { name: 'Documentation', exact: true });
    const first = await version.boundingBox();
    const second = await docs.boundingBox();
    expect(second.x).toBeCloseTo(first.x);
    expect(second.y).toBeGreaterThanOrEqual(first.y + first.height - 1);
    for (const key of ['font-size', 'color']) {
      const expected = await version.evaluate((el, key) => getComputedStyle(el).getPropertyValue(key), key);
      await expect(docs).toHaveCSS(key, expected);
    }
    await docs.click();
    await expect(page).toHaveURL(/\/docs\/$/);
    await expect(page.locator('article h1')).toBeVisible();
  }
});

test('reload only the file that the demo asked about', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const edit = demo.getByLabel('Demo editor');
  const file = (path) => demo.locator(`.tree [data-path="${path}"]`);
  await edit.fill('first draft');
  await file('src/city.rs').click();
  await edit.fill('second draft');
  await demo.getByLabel('Reload original file').click();
  // Opened without moving the focus or the pointer, the question stays.
  await file('src/main.rs').dispatchEvent('click');
  await demo.getByRole('button', { name: 'Discard edits to src/city.rs' }).click();
  await expect(edit).toHaveValue('first draft');
  await file('src/city.rs').click();
  await expect(edit).toHaveValue(/^pub struct City/);
});

test('create a demo file in the chosen folder or beside the chosen file', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const create = async (path, name) => {
    await demo.locator(`.tree [data-path="${path}"]`).click({ button: 'right' });
    await demo.getByRole('menuitem', { name: 'New file' }).click();
    await demo.getByRole('textbox', { name: 'New file name' }).fill(name);
    await page.keyboard.press('Enter');
  };
  await create('src', 'one.rs');
  await expect(demo.locator('#edit-path')).toHaveText('~/atlas/src/one.rs');
  await create('src/main.rs', 'two.rs');
  await expect(demo.locator('#edit-path')).toHaveText('~/atlas/src/two.rs');
  await create('Cargo.toml', 'three.rs');
  await expect(demo.locator('#edit-path')).toHaveText('~/atlas/three.rs');
  await demo.getByLabel('Folder actions').click();
  await demo.getByRole('menuitem', { name: 'New file' }).click();
  await demo.getByRole('textbox', { name: 'New file name' }).fill('four.rs');
  await page.keyboard.press('Enter');
  await expect(demo.locator('#edit-path')).toHaveText('~/atlas/four.rs');
});

test('quote a message at the caret without losing the draft', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const draft = demo.getByLabel('Chat message');
  const quote = demo.locator('.messages [data-quote]').first();
  await draft.fill('Before after');
  await draft.evaluate((el) => el.setSelectionRange(7, 7));
  await quote.click();
  const text = '> Which cities does @src/main.rs print? Please add Lima.\n';
  await expect(draft).toHaveValue('Before ' + text + 'after');
  await page.keyboard.type('and ');
  await expect(draft).toHaveValue('Before ' + text + 'and after');
  // Selected text stays. The quote goes to the end that moved.
  for (const [direction, value] of [
    ['forward', 'Before' + text + ' after'],
    ['backward', text + 'Before after'],
  ]) {
    await draft.fill('Before after');
    await draft.evaluate((el, direction) => el.setSelectionRange(0, 6, direction), direction);
    await quote.click();
    await expect(draft).toHaveValue(value);
  }
});

test('Copy comes first and Quote is there only for selected text', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const draft = demo.getByLabel('Chat message');
  const quote = demo.locator('#quote');
  await expect(demo.locator('.compose-tools button').first()).toHaveAccessibleName('Copy');
  await expect(quote).toBeHidden();
  await draft.fill('Before ');
  // Select as a person does. selectText() would move the caret of the draft.
  const question = demo.locator('.messages .question').first();
  await question.scrollIntoViewIfNeeded();
  const box = await question.boundingBox();
  await page.mouse.move(box.x + 3, box.y + 12);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 4, box.y + box.height - 8, { steps: 6 });
  await page.mouse.up();
  await expect(quote).toBeVisible();
  await quote.click();
  await expect(draft).toHaveValue(/^Before > Which cities [^]*src\/main\.rs[^]*Please add Lima\.\n$/);
  await expect(draft).toBeFocused();
});

test('Zoom expands the session of a split and keeps Files in the demo', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto('/#tour');
  const demo = page.locator('#tour');
  const zoom = demo.locator('#demo-zoom');
  const add = demo.getByRole('button', { name: 'New pane' });
  const files = demo.locator('.files');
  const editor = demo.locator('.editor');
  const session = demo.locator('.running');
  const sizes = () => Promise.all([files, editor, session].map((pane) => pane.boundingBox()));
  // Files and Editor share the dock at first, so the tab has no split.
  await expect(zoom).toBeHidden();
  await demo.locator('[data-show=split]').click();
  const before = await sizes();
  await zoom.click();
  await expect(zoom).toHaveText('Restore');
  await expect(editor).toBeHidden();
  expect(await files.boundingBox()).toEqual(before[0]);
  const expanded = await session.boundingBox();
  expect(expanded.width).toBeCloseTo(before[2].width, 0);
  expect(expanded.height).toBeCloseTo(before[0].height, 0);
  // New pane only opens the sidebar and leaves the zoom.
  await add.click();
  await expect(files).toBeVisible();
  await demo.getByLabel('Close left pane').click();
  await add.click();
  await expect(files).toBeVisible();
  await expect(editor).toBeHidden();
  await zoom.press('Enter');
  await expect(zoom).toHaveText('Zoom');
  expect(await sizes()).toEqual(before);
  // Another layout ends the zoom. Without Editor there is no split.
  await zoom.click();
  await demo.locator('[data-show=chat]').click();
  await expect(editor).toBeVisible();
  await expect(zoom).toBeHidden();
  await demo.locator('[data-show=split]').click();
  await expect(zoom).toHaveText('Zoom');
  await demo.getByLabel('Close Editor').click();
  await expect(zoom).toBeHidden();
});

test('Enter on Quote or an empty draft sends nothing', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const draft = demo.getByLabel('Chat message');
  const questions = demo.locator('.messages .question');
  await demo.getByRole('button', { name: 'Cancel' }).click();
  await draft.press('Enter');
  await expect(questions).toHaveCount(1);
  await draft.fill('My draft ');
  await demo.locator('.messages [data-quote]').first().focus();
  // A second press without a release repeats the key.
  for (let i = 0; i < 4; i++) await page.keyboard.down('Enter');
  await page.waitForTimeout(500);
  await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  await expect(draft).toHaveValue(/^My draft > Which cities/);
  await expect(questions).toHaveCount(1);
  await page.keyboard.press('Enter');
  await expect(questions).toHaveCount(2);
  await expect(draft).toHaveValue('');
});

test('find in the file of the demo that was searched, with columns as in the app', async ({
  page,
}) => {
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const edit = demo.getByLabel('Demo editor');
  await demo.getByLabel('Find in editor').click();
  await demo.locator('.tree [data-path="src/city.rs"]').dispatchEvent('click');
  await demo.locator('.matches button').nth(19).click();
  await expect(demo.locator('#edit-path')).toHaveText('~/atlas/src/main.rs');
  await expect(demo.locator('#caret')).toContainText('Ln 20');
  expect(errors).toEqual([]);
  await edit.fill('one\n👨‍👩‍👧é');
  await expect(demo.locator('#caret')).toHaveText('Ln 2, Col 3');
});

test('type in the editor of the demo only when it is ready', async ({ page }) => {
  let start;
  const ready = new Promise((resolve) => (start = resolve));
  await page.route(/\/Demo\.[^/]+\.js$/, async (route) => {
    await ready;
    await route.continue();
  });
  await page.goto('/', { waitUntil: 'commit' });
  const edit = page.getByLabel('Demo editor');
  await expect(edit).not.toBeEditable();
  start();
  await expect(edit).toBeEditable();
  await expect(edit).toHaveValue(/fn main/);
});

test('resize Editor in the demo while Files is closed', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const width = async () => (await demo.locator('.editor').boundingBox()).width;
  const divider = demo.getByLabel('Resize Editor');
  // Screen readers hear the share of the panes that Editor really has.
  const announced = async () => {
    const all = (await demo.locator('.panes').boundingBox()).width;
    const share = Math.round(((await width()) / all) * 100);
    await expect(divider).toHaveAttribute('aria-valuenow', String(share));
  };
  await announced();
  await demo.getByLabel('Close left pane').click();
  await announced();
  const start = await width();
  await divider.press('ArrowLeft');
  expect(await width()).toBeCloseTo(start - 16, 0);
  await announced();
  await divider.press('ArrowRight');
  expect(await width()).toBeCloseTo(start, 0);
});

test('the dividers of the demo stay within the limits they announce', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  for (const width of [761, 1440]) {
    await page.setViewportSize({ width, height: 1000 });
    for (const name of ['files', 'editor']) {
      await page.locator('#restore-layout').evaluate((button) => button.click());
      const divider = demo.locator('[data-resize=' + name + ']');
      const pane = demo.locator('#' + (await divider.getAttribute('aria-controls')));
      const size = async () => (await pane.boundingBox()).width;
      const value = async (key) => Number(await divider.getAttribute('aria-value' + key));
      const start = await size();
      await divider.press('ArrowRight');
      // Whole pixels may take half a pixel.
      expect(await size(), name + ' at ' + width).toBeGreaterThan(start - 0.6);
      await divider.hover();
      await page.mouse.down();
      await page.mouse.move(width, 500);
      expect(await value('now')).toBe(await value('max'));
      await page.mouse.move(0, 500);
      expect(await value('now')).toBe(await value('min'));
      await page.mouse.up();
      expect(await size()).toBeCloseTo(145, 0);
    }
  }
  await page.locator('[data-show=split]').click();
  const divider = demo.getByLabel('Resize Editor');
  await expect(divider).toHaveAttribute('aria-valuemin', '20');
  await expect(divider).toHaveAttribute('aria-valuemax', '70');
});

test('an ended shell stays empty after restoring the layout', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const input = demo.getByLabel('Demo command');
  await demo.locator('#demo-new').click();
  await input.fill('pwd');
  await input.press('Enter');
  await expect(demo.locator('.bash-log')).toContainText('/home/tom');
  await input.fill('half a command');
  await demo.getByLabel('Detach Bash').click();
  await demo.getByRole('button', { name: 'End session' }).click();
  await page.locator('#restore-layout').click();
  await demo.locator('#demo-new').click();
  await expect(demo.locator('.bash-log')).toBeEmpty();
  await expect(input).toHaveValue('');
});

test('git status and Worktree in the demo show saved changes, not drafts', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const log = demo.locator('.bash-log');
  const run = async (command, output) => {
    await demo.locator('#demo-new').click();
    for (const line of ['clear', command]) {
      await demo.getByLabel('Demo command').fill(line);
      await page.keyboard.press('Enter');
    }
    await expect(log).toBeVisible();
    await expect(log).toContainText(output);
    await demo.locator('.agent-tab [data-session]').click();
  };
  await demo.locator('.tree [data-path="src/city.rs"]').click();
  await demo.getByLabel('Demo editor').fill('// Not saved');
  await run('git status', 'Working tree clean');
  await run('cat src/city.rs', 'pub struct City');
  await demo.getByLabel('Folder actions').click();
  await demo.getByRole('menuitem', { name: 'New file' }).click();
  await demo.getByRole('textbox', { name: 'New file name' }).fill('new.rs');
  await page.keyboard.press('Enter');
  await run('git status', 'Untracked: new.rs');
  await expect(log).not.toContainText('Changed');
  await demo.locator('.ask').getByRole('radio', { name: 'Yes' }).check();
  await demo.getByRole('button', { name: 'Confirm' }).click();
  await run('git status', 'Changed: src/main.rs');
  await expect(log).not.toContainText('city.rs');
  await demo.locator('[data-side=git]').click();
  await demo.getByRole('button', { name: 'Worktree' }).click();
  await expect(demo.locator('.worktree button')).toHaveText(['M  main.rs']);
});

test('answering the request reads its notification and changes later replies', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const bell = demo.locator('#demo-notifications');
  const draft = demo.getByLabel('Chat message');
  const reply = demo.locator('.messages .reply').last();
  await expect(bell).toHaveAttribute('data-unread', '1');
  await demo.locator('.ask').getByRole('radio', { name: 'Yes' }).check();
  await demo.getByRole('button', { name: 'Confirm' }).click();
  await expect(bell).not.toHaveAttribute('data-unread');
  await expect(bell).toHaveAccessibleName('Notifications');
  await bell.click();
  await expect(demo.locator('.matches')).toBeEmpty();
  await page.keyboard.press('Escape');
  await draft.fill('How does this project start?');
  await draft.press('Enter');
  await expect(reply).toContainText('It creates four cities');
  await draft.fill('Explain this file');
  await draft.press('Enter');
  await expect(reply).toContainText('Paris, Tokyo, Oslo and Lima');
  // A draft is described by what it says.
  await demo.getByLabel('Demo editor').fill('fn main() {}');
  await draft.fill('Explain this file');
  await draft.press('Enter');
  await expect(reply).toContainText('1 lines. The file starts with:');
});

test('show messages on two sides and their buttons where they are needed', async ({ browser }) => {
  for (const [width, hasTouch] of [
    [1280, false],
    [390, true],
  ]) {
    const page = await browser.newPage({ viewport: { width, height: 844 }, hasTouch, isMobile: hasTouch });
    watch(page.context());
    await page.goto('/#tour');
    const area = await page.locator('.messages > div').boundingBox();
    const mine = page.locator('.message.you');
    const answer = page.locator('.message.claude');
    const sides = async (message) => {
      const box = await message.locator('.question, .reply').boundingBox();
      return [box.x - area.x, area.x + area.width - box.x - box.width].map(Math.round);
    };
    const [before, after] = await sides(mine);
    expect(after).toBe(0);
    expect(before).toBeGreaterThan(10);
    const [left, right] = await sides(answer);
    expect(left).toBe(0);
    expect(right).toBeGreaterThan(10);
    // This message has a table, so its bubble is as wide as one can be.
    expect(1 - right / area.width).toBeCloseTo(hasTouch ? 0.95 : 0.85, 2);
    for (const message of [mine, answer]) {
      const copy = message.locator('[data-copy-message]');
      if (hasTouch) {
        await expect(copy).toHaveCSS('opacity', '1');
        await message.locator('[data-source]').tap();
        await expect(message.locator('.source')).toBeVisible();
        continue;
      }
      await page.mouse.move(0, 0);
      await expect(copy).toHaveCSS('opacity', '0');
      await message.hover();
      await expect(copy).toHaveCSS('opacity', '1');
      await page.mouse.move(0, 0);
      await message.locator('[data-fold]').focus();
      await page.keyboard.press('Tab');
      await expect(message.locator('[data-source]')).toBeFocused();
      await expect(copy).toHaveCSS('opacity', '1');
      // The button that leads back stays while the source is shown.
      await page.keyboard.press('Enter');
      await expect(message.locator('.source')).toBeVisible();
      await page.locator('#send').focus();
      await expect(copy).toHaveCSS('opacity', '1');
    }
    await page.close();
  }
});

test('find a message of the demo that is collapsed or shown as source', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const message = demo.locator('.messages .message').filter({ has: page.locator('table') });
  const find = async () => {
    await demo.locator('.messages').evaluate((el) => (el.scrollTop = el.scrollHeight));
    await demo.getByRole('button', { name: 'Find in conversation' }).click();
    await demo.getByRole('textbox', { name: 'Find in conversation' }).fill('three cities so far');
    await page.keyboard.press('Enter');
  };
  await message.locator('[data-fold]').click();
  await expect(message.locator('.reply')).toBeHidden();
  await find();
  await expect(message.locator('.reply')).toBeInViewport();
  // Source opens a collapsed message.
  await message.locator('[data-fold]').click();
  await message.getByRole('button', { name: 'Source' }).click();
  await expect(message.locator('.source')).toBeVisible();
  await demo.locator('.messages > div').evaluate((el) => (el.style.paddingBottom = '2000px'));
  await find();
  await expect(message.locator('.source')).toBeInViewport();
});

test('link only the address in translated text', async ({ page }) => {
  for (const locale of ['ja', 'zh', 'ko']) {
    await page.goto('/' + locale + '/');
    const link = page.locator('.messages .link', { has: page.locator('a') });
    const address = 'https://doc.rust-lang.org/std/fmt/';
    await expect(link.locator('a')).toHaveAttribute('href', address);
    await expect(link.locator('a')).toHaveText(address);
    await expect(link.locator('button')).toHaveAttribute('data-copy', address);
  }
});

test('keep the divider between Files and Editor when the session was on the left', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto('/#tour');
  const demo = page.locator('#tour');
  const box = (name) => demo.locator(name).boundingBox();
  await demo.getByLabel('Move session pane').click();
  await demo.locator('[data-show=files]').click();
  const [files, handle, editor] = await Promise.all(
    ['.files', '[data-resize=files]', '.editor'].map(box),
  );
  expect(handle.x).toBeCloseTo(files.x + files.width, 0);
  expect(editor.x).toBeCloseTo(handle.x + handle.width, 0);
  await demo.getByLabel('Resize Files').press('ArrowRight');
  expect((await box('.files')).width).toBeCloseTo(files.width + 16, 0);
  await demo.locator('[data-show=chat]').click();
  expect((await box('.running')).x).toBeLessThan((await box('.files')).x);
});

test('leaving a picker of the demo with the keyboard closes it', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const picker = demo.locator('.picker');
  await demo.locator('#demo-settings').click();
  await page.keyboard.press('F6');
  await expect(picker).toBeVisible();
  await expect(demo.getByLabel('Chat mode')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Tab');
  await expect(picker).toBeVisible();
  for (let i = 0; i < 5; i++) await page.keyboard.press('Tab');
  await expect(picker).toBeHidden();
  await demo.locator('#demo-new').click();
  await demo.getByLabel('Detach Bash').click();
  const question = demo.getByRole('dialog', { name: 'Close tab?' });
  await expect(question).toBeVisible();
  for (let i = 0; i < 7; i++) await page.keyboard.press('Shift+Tab');
  await expect(question).toBeHidden();
  await demo.locator('.agent-tab [data-session]').click();
  await page.keyboard.press('F6');
  await expect(demo.getByLabel('Terminal mode')).toHaveAttribute('aria-pressed', 'true');
});

test('write from right to left in the Chat of the demo', async ({ page }) => {
  await page.goto('/#tour');
  const demo = page.locator('.screen');
  const direction = (locator) => locator.evaluate((el) => getComputedStyle(el).direction);
  await demo.getByRole('button', { name: 'Cancel' }).click();
  const draft = demo.getByLabel('Chat message');
  await draft.fill('مرحبا Rust!');
  expect(await direction(draft)).toBe('rtl');
  await draft.press('Enter');
  const question = demo.locator('.messages .question').last();
  await expect(question).toHaveText('مرحبا Rust!');
  expect(await direction(question)).toBe('rtl');
  expect(await direction(demo.locator('.messages .question').first())).toBe('ltr');
  expect(await direction(demo.locator('.messages .reply').last())).toBe('ltr');
  await demo.getByRole('button', { name: 'Find in conversation' }).click();
  const result = demo.locator('.matches button', { hasText: 'مرحبا' });
  expect(await direction(result)).toBe('rtl');
});

test('do not download the 3D robot without WebGL', async ({ page }) => {
  const downloads = [];
  page.on('request', (request) => {
    if (/\/robot\.[^/]+\.js$/.test(request.url())) downloads.push(request.url());
  });
  await page.addInitScript(() => {
    HTMLCanvasElement.prototype.getContext = () => null;
  });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const antenna = page.locator('.mascot .antenna');
  await antenna.getByRole('button').click();
  await expect(antenna).toHaveClass(/signal/);
  await page.locator('h1').hover();
  await page.waitForTimeout(300);
  expect(downloads).toEqual([]);
});

test('browse the guides on a phone after a search', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/docs/');
  const browse = page.getByRole('button', { name: 'Browse docs' });
  const chapters = page.locator('#chapters');
  const search = page.getByRole('searchbox');
  await search.fill('reattach');
  await expect(page.locator('#results a').first()).toBeVisible();
  await browse.click();
  await expect(browse).toHaveAttribute('aria-expanded', 'true');
  await expect(chapters).toBeVisible();
  await expect(page.locator('#results')).toBeHidden();
  await expect(search).toHaveValue('');
  await search.fill('reattach');
  await expect(chapters).toBeHidden();
  await expect(browse).toHaveAttribute('aria-expanded', 'false');
});

test('guide search finds text across links and code', async ({ page }) => {
  for (const locale of ['ko', 'zh', 'en']) {
    const root = locale === 'en' ? '/docs/' : '/' + locale + '/docs/';
    await page.goto(root);
    const entries = await (await page.request.get(root + 'search.json')).json();
    const text = entries.map((entry) => entry.text).join('\n');
    const paragraphs = await page
      .locator('article p:has(a, code, strong)')
      .evaluateAll((list) => list.map((p) => p.textContent));
    expect(paragraphs.length).toBeGreaterThan(0);
    for (const paragraph of paragraphs)
      expect(text).toContain(paragraph.replace(/\s+/g, ' ').trim().toLowerCase());
  }
  // French has special spaces before some marks. A copied phrase has them too.
  await page.goto('/fr/docs/');
  const phrase = await page
    .locator('article')
    .evaluate((el) => el.textContent.match(/[\wà-ÿ]+ [\wà-ÿ]+[\u00a0\u202f][;:?!]/)[0]);
  const search = page.getByRole('searchbox');
  await search.fill(phrase);
  await expect(page.locator('#results a').first()).toBeVisible();
});

test('Enter in guide search opens no result of a later text', async ({ page }) => {
  let answer;
  const ready = new Promise((resolve) => (answer = resolve));
  await page.route('**/search.json', async (route) => {
    await ready;
    await route.continue();
  });
  await page.goto('/docs/');
  const search = page.getByRole('searchbox');
  await search.fill('reattach');
  await search.press('Enter');
  await search.fill('fonts');
  answer();
  await expect(page.locator('#results a').first()).toBeVisible();
  // Leave time for a mistaken navigation to start.
  await page.waitForTimeout(300);
  await expect(page).toHaveURL(/\/docs\/$/);
});

test('the guides are listed on a phone when scripts are off', async ({ browser }) => {
  const page = await browser.newPage({
    javaScriptEnabled: false,
    viewport: { width: 375, height: 812 },
  });
  watch(page.context());
  await page.goto('/docs/');
  await expect(page.locator('#chapters a').first()).toBeVisible();
  await expect(page.locator('#browse')).toBeHidden();
  await page.close();
});

test('choose a language with the keyboard when scripts are off', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false });
  watch(page.context());
  await page.goto('/');
  await page.locator('.language summary').focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  await expect(page.locator('.language-list [lang=en]')).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
  await page.close();
});
