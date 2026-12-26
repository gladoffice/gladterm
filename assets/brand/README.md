# GladTerm logo kit

Download the [GladTerm logo kit](https://gladterm.com/GladTerm-logo-kit.zip) and open `preview-sheet.png` to compare the designs.

Use the horizontal logo in a website header or footer, in an empty workspace, or wherever a new reader needs the name. Use the square mark by itself in a compact toolbar or launcher. Preserve the proportions and the space between the mark and the lettering.

## Artwork

- In `svg/lockup/`, `gladterm-horizontal-color.svg` uses pure black lettering for light backgrounds. Choose `gladterm-horizontal-color-on-dark.svg` for white lettering on dark backgrounds. The mark stays sky blue and coral on both.
- `svg/lockup/` includes horizontal and stacked versions. The horizontal master has a 34-unit mark, a 5-unit gap and Geist Bold outlines at 26 units with −0.055 em tracking. Every letter is a path. No installed font or network request is needed.
- `svg/mark/` contains the mark, a terminal window with a prompt and a smiling cursor. `svg/wordmark/` contains just the name. The currentColor files inherit the surrounding color when embedded as inline SVG.
- `png/` includes transparent raster exports for presentations and software that cannot use SVG. Each file name ends with its width in pixels.
- `palette/` contains CSS, SCSS, JSON, a GIMP palette and a swatch sheet. Sky #0EA5E9 and coral #FF5A5F are the two mark colors.
- Give images the alternative text “GladTerm”. Keep the SVG title for inline use. Avoid a second visible copy of the name beside the horizontal logo.

## Grid and margins

- The mark uses a 16-unit grid. The frame fills it, is 2 units thick and has a radius of 2.5 outside and 0.5 inside. The prompt and the smile are 1.5 units thick with round ends. The smile sits on whole units and the prompt half a unit below them. They leave 1.25 units free to the frame, and 1.75 units above the prompt, which looks crowded with less.
- At 16 px the site and Windows use a version drawn pixel by pixel.
- The frame fills this share of the canvas:

| Use | Share | Background |
| --- | --- | --- |
| Toolbar, favicon | 100% | transparent |
| Windows | 100% | dark center |
| Linux, macOS | 81% | transparent |
| iPhone, Android, home screen of a phone | 64% | midnight |

## Web, desktop and mobile

- The website and desktop use the shared master in the GladTerm repository at `assets/gladterm-horizontal.svg`. The app icon at `assets/gladterm.svg` is the source of the mark.
- `web/` contains a scalable favicon, a 16/32/48 px ICO, a monochrome pinned tab, a touch icon, a sample manifest, standard and maskable PWA icons and a 1200 × 630 social card. Keep page-specific social cards for individual guides.
- For desktop launchers choose the transparent mark or one of the rounded tiles in `svg/app-icon/`. For a platform that applies its own shape, use the opaque 1024 px square exports in `png/app-icon/`.
- `mobile/android/` contains 108-unit adaptive icon source layers. Import a background, foreground and optional monochrome layer as vector drawables when building the Android resources. These are design sources.
- The mark and lettering identify the GladTerm project. The lettering was outlined from Geist Bold by the Geist Project Authors. See `Geist-OFL.txt` in the kit for the font license. No font files are included.
