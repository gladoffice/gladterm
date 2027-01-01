import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');
const click = (selector, opened) => async (page) => {
  await page.locator(selector).click();
  if (opened) await expect(page.locator(opened)).toBeVisible();
};
// Each kind of page, and the parts of the home page and its demo that appear on demand.
const kinds = [
  ['/', click('.language summary')],
  ['/', click('[data-mode=terminal]')],
  ['/', click('[data-show=session]')],
  // The open window covers a part of this button.
  ['/', click('#demo-notifications', '.picker'), '#find-in-conversation'],
  ['/', click('[data-panel=layout]', '.sample .layout')],
  ['/', click('[data-panel=chat]', '.sample-chat')],
  // The demo has its own switch and starts dark.
  ['/', click('#demo-colors')],
  [
    '/',
    async (page) => {
      await page.locator('[data-show=files]').click();
      await page.locator('#files-view').click();
    },
  ],
  [
    '/fr/',
    async (page) => {
      await page.locator('.ask input').first().check();
      await page.locator('.ask-buttons button').last().click();
    },
  ],
  ['/docs/', (page) => page.locator('.find input').fill('theme')],
  ['/docs/theme/'],
  ['/zh/docs/compatibility/'],
  ['/404.html'],
];

for (const [colorScheme, width] of [
  ['light', 1280],
  ['dark', 390],
])
  test(`every kind of page follows WCAG 2.2 AA in ${colorScheme} at ${width} px`, async ({ page }) => {
    test.setTimeout(90000);
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width, height: 844 });
    for (const [i, [path, act, covered]] of kinds.entries()) {
      await page.goto(path);
      await act?.(page);
      await page.evaluate(axe);
      const found = await page.evaluate(async (exclude) => {
        const { violations } = await axe.run({ include: document, exclude }, {
          runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'],
        });
        return violations.flatMap(({ id, nodes }) => nodes.map(({ target }) => id + ' ' + target));
      }, covered ? [covered] : []);
      expect.soft(found, path + ' ' + i).toEqual([]);
    }
  });

test('tab through the home page, see where the focus is and leave the demo', async ({ page }) => {
  await page.goto('/');
  // Returns the focused element and what is wrong with it, or nothing at the end of the page.
  // `marked` tells whether the element before it looked different while it had the focus.
  const inspect = () =>
    page.evaluate(() => {
      const el = document.activeElement;
      // Text fields and radio buttons of the demo show the focus on the frame around them.
      const look = (x) =>
        [x, x.parentElement]
          .map(getComputedStyle)
          .map((s) => [s.outlineStyle === 'none' || s.outline, s.borderColor, s.boxShadow].join())
          .join();
      const { last } = window;
      const marked = !last || look(last.el) !== last.look;
      window.last = el === document.body ? null : { el, look: look(el) };
      if (!window.last) return { marked, end: true };
      const { x, y, width, height } = el.getBoundingClientRect();
      const top = document.elementFromPoint(x + width / 2, y + height / 2);
      const covered = !top || !(el.contains(top) || top.contains(el) || top.closest('label')?.contains(el));
      return {
        name: el.id || el.getAttribute('aria-label') || el.textContent.trim().slice(0, 40),
        demo: !!el.closest('.screen'),
        marked,
        problem:
          covered ||
          !width ||
          !height ||
          !el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) ||
          !!el.closest('[aria-hidden=true]'),
      };
    });
  async function walk(key) {
    const stops = [];
    await page.evaluate(() => (window.last = null));
    for (let i = 0; i < 300; i++) {
      await page.keyboard.press(key);
      const stop = await inspect();
      if (!stop.marked) stops.at(-1).problem = 'no visible focus';
      if (stop.end) return stops;
      stops.push(stop);
    }
    throw new Error(key + ' never leaves the page');
  }
  const forward = await walk('Tab');
  expect(forward.filter((stop) => stop.problem)).toEqual([]);
  expect(forward[0].name).toBe('Skip to content');
  // The demo is one stretch of the way, with the page before and after it.
  const inside = forward.map((stop) => stop.demo);
  expect(inside.indexOf(true)).toBeGreaterThan(0);
  expect(inside.slice(inside.indexOf(true), inside.lastIndexOf(true) + 1)).not.toContain(false);
  expect(inside.at(-1)).toBe(false);
  const names = forward.map((stop) => stop.name);
  for (const name of ['Demo editor', 'Chat message', 'restore-layout', 'Site licenses'])
    expect(names).toContain(name);
  expect((await walk('Shift+Tab')).filter((stop) => stop.problem)).toEqual([]);

  // A maximized demo covers the page, so the focus stays in it until Escape.
  const maximize = page.locator('#demo-max');
  await maximize.focus();
  await page.keyboard.press('Enter');
  const maximized = await walk('Tab');
  expect(maximized.length).toBeGreaterThan(50);
  expect(maximized.filter((stop) => !stop.demo || stop.problem)).toEqual([]);
  await maximize.focus();
  await page.keyboard.press('Escape');
  await page.locator('#theme').focus();
  await expect(page.locator('#theme')).toBeFocused();
});

test('use the overlays, answers and suggestion of the demo from the keyboard', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  const press = (key) => page.keyboard.press(key);
  const demo = page.locator('.screen');
  await page.locator('#demo-min').press('Enter');
  await page.locator('#demo-search').press('Enter');
  await expect(demo.locator('.picker input')).toBeInViewport();
  await press('Escape');

  await page.locator('[data-mode=terminal]').press('Enter');
  await demo.locator('.dialog button').first().focus();
  await press('Tab');
  await expect(demo.locator('.dialog .current')).toHaveText('2. No');
  await press('ArrowUp');
  await expect(demo.locator('.dialog .current')).toBeFocused();
  await press('Enter');
  await expect(demo.locator('.history')).toContainText('The new line is');

  await page.locator('[data-mode=chat]').press('Enter');
  const draft = demo.getByLabel('Chat message');
  await page.locator('#suggest').focus();
  await press('Tab');
  await expect(draft).toBeFocused();
  await press('Tab');
  await expect(draft).not.toBeFocused();
  await expect(draft).toHaveValue('');
  await draft.click();
  await press('Tab');
  await expect(draft).toHaveValue('Explain this file');

  await page.locator('#find-in-conversation').press('Enter');
  await page.keyboard.type('Which cities');
  await press('Enter');
  await expect(demo.locator('.message').first().locator('[data-fold]')).toBeFocused();
  // The heading of a message that is longer than the pane.
  await demo.locator('.messages').evaluate((el) => (el.scrollTop = 0));
  await page.locator('#find-in-conversation').press('Enter');
  await page.keyboard.type('Three cities so far');
  await press('Enter');
  const heading = demo.locator('.message', { has: page.locator('table') }).locator('[data-fold]');
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport({ ratio: 0.9 });
});

test('keep the Chat search in reach at 320 px with large text', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 700 });
  for (const path of ['/', '/es/']) {
    await page.goto(path);
    await page.locator('.screen').evaluate((el) => el.style.setProperty('--zoom', 1.25));
    const pane = await page.locator('.chat-head').boundingBox();
    const button = page.locator('#find-in-conversation');
    const search = await button.boundingBox();
    expect(search.x).toBeGreaterThanOrEqual(pane.x);
    expect(search.x + search.width).toBeLessThanOrEqual(pane.x + pane.width);
    await button.click();
    await expect(page.locator('.picker input')).toBeFocused();
  }
});

test('search finds the exact heading first and the skip link leads to the guide', async ({ page }) => {
  await page.goto('/fr/docs/');
  await page.getByRole('searchbox').fill('Fichiers');
  await expect(page.locator('#results a').first()).toHaveText(/^Fichiers( ·|$)/);
  await expect(page.locator('.found')).toHaveText(/^20 \/ \d+ /);
  await page.getByRole('searchbox').fill('Rules the code relies on');
  await expect(page.locator('#results [lang=en]').first()).toHaveText('Rules the code relies on');
  await page.goto('/docs/theme/');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  expect(await page.evaluate(() => !!document.activeElement.closest('article'))).toBe(true);
});
