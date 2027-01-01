import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  forbidOnly: !!process.env.CI,
  use: { baseURL: 'http://127.0.0.1:4392', contextOptions: { reducedMotion: 'reduce' } },
  webServer: [
    {
      command: 'python3 -m http.server 4392 --bind 127.0.0.1 --directory dist',
      url: 'http://127.0.0.1:4392/',
    },
    // Like Cloudflare Pages, this one applies _headers and _redirects and answers with 404.html.
    // It is too slow for the tests that read hundreds of pages.
    {
      command: 'wrangler pages dev dist --ip 127.0.0.1 --port 4393',
      url: 'http://127.0.0.1:4393/',
      env: { WRANGLER_SEND_METRICS: 'false' },
    },
  ],
});
