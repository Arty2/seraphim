# IBM Carbon icons

The 32 px SVGs from [`@carbon/icons`](https://github.com/carbon-design-system/carbon/tree/main/packages/icons)
v11.92.0 that Seraphim's UI uses (the same set the mockups in `design/mockups/` draw from).
Licensed under Apache-2.0 — see `LICENSE`.

To add an icon: copy `svg/32/<name>.svg` from the npm package (`npm pack @carbon/icons`)
into this folder and reference it by file name. The app tints icons at draw time, so the
SVGs stay single-colour (`currentColor`-free paths, filled black by default).
