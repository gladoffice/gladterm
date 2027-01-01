import { test, expect } from '@playwright/test';
import { readdirSync, readFileSync } from 'node:fs';
import { Marked } from 'marked';
import sharp from 'sharp';

const origin = 'https://gladterm.com';
const pages = 'http://127.0.0.1:4393';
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

test('every page names its one address, its language versions and its preview', async ({ page }) => {
  const files = readdirSync('dist', { recursive: true }).filter((x) => x.endsWith('index.html'));
  const sources = files.map((name) => {
    const html = readFileSync('dist/' + name, 'utf8');
    return {
      url: origin + '/' + name.slice(0, -10),
      head: html.slice(0, html.indexOf('</head>')),
      h1: html.match(/<h1\b/g)?.length,
      bare: html.match(/<img\b(?![^>]*\balt\b)/g)?.length ?? 0,
    };
  });
  const found = await page.evaluate(
    (list) =>
      list.map(({ head, ...rest }) => {
        const doc = new DOMParser().parseFromString(head, 'text/html');
        const links = (selector) =>
          [...doc.querySelectorAll(selector)].map((el) => [el.hreflang, el.getAttribute('href')]);
        const meta = {};
        for (const el of doc.querySelectorAll('meta[name], meta[property]'))
          (meta[el.getAttribute('name') ?? el.getAttribute('property')] ??= []).push(el.content);
        return {
          ...rest,
          meta,
          lang: doc.documentElement.lang,
          canonical: links('link[rel=canonical]').map(([, href]) => href),
          versions: links('link[hreflang]'),
          nodes: JSON.parse(doc.querySelector('script[type="application/ld+json"]').text)['@graph'],
        };
      }),
    sources,
  );
  const expected = {
    description: /^.{25,250}$/,
    robots: /^index/,
    'og:site_name': /^GladTerm$/,
    'og:type': /^(website|article)$/,
    'og:locale': /^[a-z]{2}_[A-Z]{2}$/,
    'og:image': /^https:\/\/gladterm\.com\/share\/.+\.png$/,
    'og:image:width': /^1200$/,
    'og:image:height': /^630$/,
    'og:image:type': /^image\/png$/,
    'og:image:alt': /./,
  };
  const pages = new Map(found.map((entry) => [entry.url, entry]));
  const sitemap = new Set(paths.map((path) => origin + path));
  const wrong = [];
  for (const { url, meta, lang, canonical, versions, h1, bare, nodes } of found) {
    const check = (ok, what) => ok || wrong.push(url + ' ' + what);
    const own = sitemap.has(url);
    const folder = url.slice(origin.length).match(/^\/(fr|es|zh-Hant|zh|ja|ko)\//)?.[1] ?? 'en';
    check(lang === folder, 'lang');
    // An untranslated guide belongs to the English page.
    const address = own ? url : url.replace('/' + lang + '/', '/');
    check(canonical.join() === address && sitemap.has(address), 'canonical');
    check(own || !versions.length, 'hreflang of a copy');
    if (versions.length) {
      const codes = new Map(versions);
      check(codes.size === versions.length && codes.get(lang) === url, 'hreflang');
      check(codes.get('en') && codes.get('x-default') === codes.get('en'), 'x-default');
      check(meta['og:locale:alternate']?.length === versions.length - 2, 'og:locale:alternate');
      for (const [code, href] of versions) {
        const other = pages.get(href);
        check(sitemap.has(href) && String(other?.versions) === String(versions), 'back from ' + href);
        check(code === 'x-default' || other?.lang === code, 'language of ' + href);
      }
    }
    for (const [name, value] of Object.entries(expected))
      check(meta[name]?.length === 1 && value.test(meta[name][0]), name);
    check(h1 === 1, 'h1');
    check(!bare, 'picture without alt');
    // References in the structured data lead to a node of the page or to the app on the homepage.
    const ids = [origin + '/#app', ...nodes.map((node) => node['@id'])];
    for (const [, id] of JSON.stringify(nodes).matchAll(/\{"@id":"([^"]+)"\}/g))
      check(ids.includes(id), id);
  }
  expect(found.length).toBeGreaterThan(paths.length);
  expect(wrong).toEqual([]);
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

test('serve redirects and headers like Cloudflare Pages', async ({ request }) => {
  for (const [from, to] of [
    ['/docs/daily', '/docs/linux-release/'],
    ['/fr/docs/daily/', '/fr/docs/linux-release/'],
  ]) {
    const moved = await request.get(pages + from, { maxRedirects: 0 });
    expect(moved.status()).toBe(301);
    expect(moved.headers().location).toBe(to);
    expect((await request.get(pages + to)).status()).toBe(200);
  }
  const style = readdirSync('dist/_astro').find((name) => name.endsWith('.css'));
  for (const [path, expected] of [
    ['/', { 'content-security-policy': "frame-ancestors 'none'" }],
    ['/zh/docs/theme/', { 'content-security-policy': "frame-ancestors 'none'" }],
    ['/install.sh', { 'cache-control': 'no-cache', 'content-type': 'text/plain; charset=utf-8' }],
    ['/docs/theme/index.md', { 'content-type': 'text/markdown; charset=utf-8', 'x-robots-tag': 'noindex' }],
    ['/_astro/' + style, { 'cache-control': 'public, max-age=31536000, immutable' }],
  ]) {
    const response = await request.get(pages + path, { maxRedirects: 0 });
    expect(response.status(), path).toBe(200);
    expect(response.headers(), path).toMatchObject(expected);
  }
});

test('load icons from the website and recover from a missing page', async ({ page, request }) => {
  const manifest = await (await request.get('/site.webmanifest')).json();
  for (const icon of manifest.icons) {
    const file = await request.get(icon.src);
    const { width, height } = await sharp(await file.body()).metadata();
    expect(width + 'x' + height).toBe(icon.sizes);
  }
  const missing = await page.goto(pages + '/fr/docs/no-such-guide/');
  expect(missing.status()).toBe(404);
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
