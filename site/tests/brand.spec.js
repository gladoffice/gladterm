import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import sharp from 'sharp';
import { unzipSync } from 'three/addons/libs/fflate.module.js';

test('download the logo kit and open its designs without external fonts', async ({ page }) => {
  await page.goto('/');
  const pending = page.waitForEvent('download');
  await page.locator('footer').getByRole('link', { name: 'Logo kit (ZIP)' }).click();
  const download = await pending;
  expect(download.suggestedFilename()).toBe('GladTerm-logo-kit.zip');
  const files = unzipSync(readFileSync(await download.path()));
  const file = (name) => Buffer.from(files['GladTerm-logo-kit/' + name]);
  expect(file('svg/mark/gladterm-color.svg')).toEqual(readFileSync('../assets/gladterm.svg'));
  expect(file('Geist-OFL.txt')).toEqual(readFileSync('../assets/fonts/Geist-OFL.txt'));
  expect(await sharp(file('preview-sheet.png')).metadata()).toMatchObject({
    width: 1200,
    height: 864,
  });
  for (const [style, color] of [
    ['color', '#000000'],
    ['color-on-dark', '#FFFFFF'],
  ]) {
    const logo = file('svg/lockup/gladterm-horizontal-' + style + '.svg').toString();
    expect(logo).toContain('fill="' + color + '"');
    expect(logo).not.toContain('<text');
    const png = file('png/lockup/gladterm-horizontal-' + style + '-590.png');
    const { data, info } = await sharp(png).raw().toBuffer({ resolveWithObject: true });
    expect(info.width).toBe(590);
    expect(data.includes(Buffer.from(color.slice(1) + 'ff', 'hex'))).toBe(true);
  }
});

test('use the header and footer logos to return home in either theme', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'no-preference' });
  await page.goto('/docs/theme/');
  for (const [area, color] of [
    ['header', 'rgb(0, 0, 0)'],
    ['footer', 'rgb(255, 255, 255)'],
  ]) {
    const home = page.locator(area).getByRole('link', { name: 'GladTerm', exact: true });
    await expect(home.locator('svg title')).toHaveText('GladTerm');
    await expect(home.locator('path.wordmark')).toHaveCSS('fill', color);
    await home.hover();
    await expect(home.locator('.smile')).toHaveCSS('animation-name', 'draw-smile');
    await home.click();
    await expect(page).toHaveURL('/');
    await expect(page.locator('#download h2')).toHaveText('Get GladTerm');
    if (area === 'header') {
      await page.getByRole('button', { name: 'Switch to dark mode' }).click();
      await page.goto('/docs/theme/');
    }
  }
  await page.setViewportSize({ width: 320, height: 740 });
  await page.goto('/zh/');
  await page.locator('footer .brand').click();
  await expect(page).toHaveURL('/zh/');
  await expect(page.locator('#download h2')).toHaveText('获取GladTerm');
});
