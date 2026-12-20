# GladTerm logo kit

Download the [GladTerm logo kit](https://gladterm.com/GladTerm-logo-kit.zip) and open `preview-sheet.png` to compare the designs.

Use the horizontal logo in a website header or footer, in an empty workspace, or wherever a new reader needs the name. Use the square robot by itself in a compact toolbar or launcher. Preserve the proportions and the space between the robot and the lettering.

## Artwork

- In `svg/lockup/`, `gladterm-horizontal-color.svg` uses pure black lettering for light backgrounds. Choose `gladterm-horizontal-color-on-dark.svg` for white lettering on dark backgrounds. The robot stays sky blue and coral on both.
- `svg/lockup/` includes horizontal and stacked versions. The horizontal master has a 34-unit robot, a 4-unit gap and Geist Bold outlines at 26 units with −0.055 em tracking. Every letter is a path. No installed font or network request is needed.
- `svg/mark/` contains the robot. `svg/wordmark/` contains just the name. The currentColor files inherit the surrounding color when embedded as inline SVG.
- `png/` includes transparent raster exports for presentations and software that cannot use SVG. Each file name ends with its width in pixels.
- `palette/` contains CSS, SCSS, JSON, a GIMP palette and a swatch sheet. Sky #0EA5E9 and coral #FF5A5F are the two mark colors.
- Give images the alternative text “GladTerm”. Keep the SVG title for inline use. Avoid a second visible copy of the name beside the horizontal logo.

## Web, desktop and mobile

- The website and desktop use the shared master in the GladTerm repository at `assets/gladterm-horizontal.svg`. The app icon at `assets/gladterm.svg` is the source of the robot.
- `web/` contains a scalable favicon, a 16/32/48 px ICO, a monochrome pinned tab, a touch icon, a sample manifest, standard and maskable PWA icons and a 1200 × 630 social card. Keep page-specific social cards for individual guides.
- For desktop launchers choose the transparent robot or one of the rounded tiles in `svg/app-icon/`. For a platform that applies its own shape, use the opaque 1024 px square exports in `png/app-icon/`.
- `mobile/android/` contains 108-unit adaptive icon source layers. Import a background, foreground and optional monochrome layer as vector drawables when building the Android resources. These are design sources.
- The robot and lettering identify the GladTerm project. The lettering was outlined from Geist Bold by the Geist Project Authors. See `Geist-OFL.txt` in the kit for the font license. No font files are included.
