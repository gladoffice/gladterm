import { test, expect } from '@playwright/test';
import { readdirSync, readFileSync } from 'node:fs';
import { Marked } from 'marked';
import sharp from 'sharp';

const origin = 'https://gladterm.com';
const paths = readdirSync('dist', { recursive: true })
  .filter((x) => x.endsWith('index.html'))
  // A guide without a translation shows the English text and is no page of its own.
  .filter((name) => !readFileSync('dist/' + name, 'utf8').includes('<article lang='))
  .map((name) => '/' + name.slice(0, -10));

test('discover every public page through robots.txt and the sitemap and read its link preview without JavaScript', async ({
  page,
  request,
}) => {
  const robots = await (await request.get('/robots.txt')).text();
  expect(robots).toContain('Sitemap: ' + origin + '/sitemap.xml');
  const xml = await (await request.get('/sitemap.xml')).text();
  const urls = await page.evaluate(
    (text) =>
      Array.from(
        new DOMParser()
          .parseFromString(text, 'application/xml')
          .querySelectorAll('urlset > url > loc'),
        (el) => el.textContent,
      ),
    xml,
  );
  expect(urls.sort()).toEqual(paths.map((path) => origin + path).sort());
  const titles = new Set(),
    descriptions = new Set(),
    images = new Set();
  for (const url of urls) {
    const path = new URL(url).pathname;
    const html = await (await request.get(path)).text();
    const meta = await page.evaluate((source) => {
      const doc = new DOMParser().parseFromString(source, 'text/html');
      const read = (name) =>
        doc.querySelector('meta[name="' + name + '"],meta[property="' + name + '"]')?.content;
      return {
        title: doc.title,
        description: read('description'),
        canonical: doc.querySelector('link[rel="canonical"]').getAttribute('href'),
        ogTitle: read('og:title'),
        ogDescription: read('og:description'),
        ogUrl: read('og:url'),
        image: read('og:image'),
        alt: read('og:image:alt'),
        twitter: read('twitter:image'),
        card: read('twitter:card'),
        nodes: JSON.parse(doc.querySelector('script[type="application/ld+json"]').textContent)[
          '@graph'
        ],
        markdown: doc.querySelector('link[type="text/markdown"]').getAttribute('href'),
        h1: doc.querySelector('main h1')?.textContent,
      };
    }, html);
    expect(meta.h1, url).toBeTruthy();
    expect(meta.canonical).toBe(url);
    expect(meta.ogUrl).toBe(url);
    expect(meta.ogTitle).toBe(meta.title);
    expect(meta.ogDescription).toBe(meta.description);
    expect(meta.twitter).toBe(meta.image);
    expect(meta.card).toBe('summary_large_image');
    expect(meta.alt).toBeTruthy();
    expect(meta.markdown).toBe(url + 'index.md');
    expect(new URL(meta.image).origin).toBe(origin);
    const png = await request.get(new URL(meta.image).pathname);
    expect(await sharp(await png.body()).metadata()).toMatchObject({
      width: 1200,
      height: 630,
      format: 'png',
    });
    const pageNode = meta.nodes.find((node) => node['@type'] === 'WebPage');
    expect(pageNode.url).toBe(url);
    if (!path.includes('/docs/'))
      expect(meta.nodes.find((n) => n['@type'] === 'SoftwareApplication')).toMatchObject({
        name: 'GladTerm',
        operatingSystem: 'Linux, macOS, Windows',
      });
    else {
      expect(pageNode.mainEntity['@type']).toBe('TechArticle');
      expect(pageNode.breadcrumb.itemListElement.at(-1).item).toBe(url);
    }
    titles.add(pageNode.inLanguage + meta.title);
    descriptions.add(pageNode.inLanguage + meta.description);
    // Translated guides share the image of the English guide.
    images.add(meta.image);
  }
  for (const set of [titles, descriptions]) expect(set.size).toBe(urls.length);
  expect(images.size).toBe(paths.filter((path) => !/^\/.+\/docs\//.test(path)).length);
});

test('read every guide from the AI index and follow its absolute links', async ({ request }) => {
  const index = await (await request.get('/llms.txt')).text();
  expect(index).toContain('The client and prototype reports describe earlier experiments.');
  const full = await (await request.get('/llms-full.txt')).text();
  const parser = new Marked();
  const guides = new Set();
  parser.walkTokens(parser.lexer(index), (token) => {
    if (token.type === 'link' && token.href.endsWith('/index.md')) guides.add(token.href);
  });
  const expected = paths
    .filter((path) => path.startsWith('/docs/'))
    .map((path) => origin + path + 'index.md');
  expect([...guides].sort()).toEqual(expected.sort());
  for (const href of guides) {
    const doc = await request.get(new URL(href).pathname);
    expect(doc.ok()).toBe(true);
    const text = await doc.text();
    expect(text).toMatch(/^# /);
    expect(full.includes(text), href).toBe(true);
    parser.walkTokens(parser.lexer(text), (token) => {
      if (token.type !== 'link') return;
      const link = new URL(token.href);
      if (link.origin === origin) expect(paths).toContain(link.pathname);
    });
  }
  expect(await (await request.get('/index.md')).text()).toContain(origin + '/llms.txt');
});

test('load icons from the website and recover from a missing page', async ({ page, request }) => {
  const manifest = await (await request.get('/site.webmanifest')).json();
  for (const icon of manifest.icons) {
    const file = await request.get(icon.src);
    const { width, height } = await sharp(await file.body()).metadata();
    expect(width + 'x' + height).toBe(icon.sizes);
  }
  await page.goto('/404.html');
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute('content', 'noindex');
  const vector = await request.get(
    await page.locator('link[type="image/svg+xml"]').getAttribute('href'),
  );
  expect(await vector.text()).toContain('viewBox="0 0 16 16"');
  const icon = await request.get(
    await page.locator('link[rel="icon"][type="image/png"]').getAttribute('href'),
  );
  expect(await sharp(await icon.body()).metadata()).toMatchObject({ width: 96, height: 96 });
  const ico = await request.get(
    await page.locator('link[rel="icon"][href$=".ico"]').getAttribute('href'),
  );
  expect((await ico.body()).readUInt16LE(4)).toBe(3);
  const apple = await request.get(
    await page.locator('[rel=apple-touch-icon]').getAttribute('href'),
  );
  expect(await sharp(await apple.body()).metadata()).toMatchObject({ width: 180, height: 180 });
  await page.getByText('Find a guide').click();
  await expect(page.getByRole('heading', { name: 'GladTerm user guide' })).toBeVisible();
});
