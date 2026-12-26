# GladTerm website

Run the following commands in `site/` with Node.js 24, Bun and upstream OpenCC 1.4.1 (install with `pipx install OpenCC==1.4.1`). The Astro site reads the project’s Markdown, desktop theme library, bundled fonts, logo, Lua example and release version directly from this checkout.

```sh
bun install --frozen-lockfile
bun run dev --host 127.0.0.1 --port 4391
```

The version and localized phase below the homepage download buttons and in the download section come from the root Cargo manifest. Use the [version command](../CONTRIBUTING.md#prepare-a-version) before publishing. The macOS and Windows tables always link to their packages. The browser only recommends an AppImage when it recognizes a supported Linux architecture and finds a matching download in the table.

On the development server, open [the download preview](http://127.0.0.1:4391/preview/downloads/) to compare Linux, macOS and Windows tables. Choose a system and architecture to see the highlight in either theme. The production build omits the preview route.

## Export the logo kit

The footer links to [Logo kit (ZIP)](https://gladterm.com/GladTerm-logo-kit.zip). Astro builds this archive from the desktop [mark](../assets/gladterm.svg), [horizontal logo](../assets/gladterm-horizontal.svg), [palette and usage guide](../assets/brand/README.md) and bundled Geist font. All lettering in the logo files is outlined.

After installing the site dependencies, run `node scripts/logo-kit.mjs` from the repository root to write `target/GladTerm-logo-kit/` and `target/GladTerm-logo-kit.zip`. Open `preview-sheet.png` in the generated folder to inspect the designs. Keep the generated files out of Git.

## Translate the homepage

The homepage has English, French, Spanish, Simplified Chinese, Traditional Chinese, Japanese and Korean versions. English lives at `/`. The other editions use `/fr/`, `/es/`, `/zh/`, `/zh-Hant/`, `/ja/` and `/ko/`. The book icon in the header and the Documentation link below the version both open the English guides.

Use Sol for bulk translations. The catalogs in `src/i18n/` map English text to French, Spanish, Simplified Chinese, Japanese and Korean, in that order. Keep placeholders unchanged. The build generates Traditional Chinese from Simplified Chinese with OpenCC’s `s2twp.json` Taiwan phrase dictionary. Each locale has its own HTML, Markdown and social preview image.

## Publish a guide

Add the English Markdown file under `docs/` at the repository root. Add its source ID without the extension, a short page title and a one-sentence summary to the appropriate section in [guides.js](src/lib/guides.js). Use relative Markdown links between guides. The build generates the sidebar, search index, HTML, Markdown, social preview, sitemap and AI reference files from that entry.

A guide published at `/docs/theme/` has a text version at `/docs/theme/index.md` and a sharing image at `/share/docs/theme.png`. Only the canonical HTML pages belong in the sitemap. The homepage uses `/share/gladterm.png`. The images use the bundled Geist fonts and a transparent render of the homepage robot in `src/assets/robot.webp`. This image is also the homepage poster. Update it when changing the model in `src/lib/robot.js`.

The homepage loads Three.js on the first tap or mouse or pen movement over the intro or demo while the robot is visible. After turning toward a tap, the robot holds its pose for 1.2 seconds before returning to rest. Scrolling alone leaves the poster in place. Closing the demo tilts the robot back and shows a blue sleeping face. The robot ignores pointer movement until the demo reopens. Visitors who prefer reduced motion, have no WebGL or close the demo before the 3D renderer starts see a static rendering of the same pose. The sleeping poster loads only when needed. Astro generates responsive images and packs the main desktop fonts as WOFF2 in `.astro/webfonts/`. The generated files stay out of version control. Only content-hashed assets under `/_astro/` receive a year of immutable caching.

## Check the static site

```sh
bun run playwright install --only-shell chromium
bun run build
bun run test
```

The tests serve `dist/` locally on port 4392. They check navigation, keyboard controls, offline assets, the interactive previews and the metadata and links that readers and crawlers receive. Check the home and guide sharing images at thumbnail size when editing the layout.

The [website workflow](../.github/workflows/site.yml) tests every pull request and push that changes the site, the documentation or a README file. Only `main` is deployed. Before deploying to Cloudflare Pages, it checks that all download links on the built homepage match public GitHub release assets. When a version bump lands before the packages, the current site stays live. A successful [tagged Linux release](../.github/workflows/preview.yml) automatically triggers a new build and test of `main`. To retry a deployment, run **Website** manually on `main`.

Deployment reads the repository variable `CLOUDFLARE_ACCOUNT_ID` and the Actions secret `CLOUDFLARE_API_TOKEN`. Set the public origin in `astro.config.mjs` so previews and production use the same canonical URLs.

## Update the interactive workspace

The homepage opens in a dark split view with Chat, independently of the site theme. Chat and Terminal show the same scripted session from [conversation.js](src/lib/conversation.js), which waits for an answer to a permission request. Edit the sample project in [atlas.js](src/lib/atlas.js). Astro resolves file and folder icons from the desktop Material Icon Theme tables at build time. Keep real screenshots, shell history, credentials and personal paths out of the examples. The demo runs entirely in the browser. Terminal commands and Chat replies are local simulations, and reloading clears edits.

The [performance section](src/components/Performance.astro) links each measurement to its workload. Keep the scope of each comparison visible next to the result.
