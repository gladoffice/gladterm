import { expect, test } from '@playwright/test';

test('use the header and footer logos to return home in either theme', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'no-preference' });
  await page.goto('/docs/theme/');
  for (const [area, color] of [['header', 'rgb(0, 0, 0)'], ['footer', 'rgb(255, 255, 255)']]) {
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
