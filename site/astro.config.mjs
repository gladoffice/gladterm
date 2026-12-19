import { defineConfig } from 'astro/config';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { compress } from 'woff2-encoder';
import { defaultLocale, languages } from './src/lib/languages.js';

// Pack the same desktop fonts for browsers, including all scripts and OpenType features.
const webfonts = new URL('./.astro/webfonts/', import.meta.url);
await mkdir(webfonts, { recursive: true });
for (const name of [
  'Geist-Regular',
  'Geist-SemiBold',
  'Geist-Bold',
  'GeistMono-Regular',
  'JetBrainsMono-Regular',
]) {
  const source = new URL('../assets/fonts/' + name + '.ttf', import.meta.url);
  await writeFile(new URL(name + '.woff2', webfonts), await compress(await readFile(source)));
}

export default defineConfig({
  site: 'https://gladterm.com',
  i18n: { defaultLocale, locales: Object.keys(languages), routing: { prefixDefaultLocale: false } },
  security: {
    csp: {
      directives: [
        "default-src 'self'",
        "img-src 'self' data:",
        "object-src 'none'",
        "frame-src 'none'",
        "base-uri 'none'",
        "form-action 'none'",
      ],
    },
  },
  trailingSlash: 'always',
  devToolbar: { enabled: false },
});
