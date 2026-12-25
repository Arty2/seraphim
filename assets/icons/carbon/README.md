# IBM Carbon icons

The 32 px SVGs from [`@carbon/icons`](https://github.com/carbon-design-system/carbon/tree/main/packages/icons)
v11.92.0 (`error--outline.svg`, `global-filters.svg`, `network-time-protocol.svg`, `power.svg`, `rotate--clockwise.svg`, `share.svg`, `sync-settings.svg`,
`text-link.svg` and `touch--1-down.svg` v11.94.0) that Seraphim's UI uses.
Licensed under Apache-2.0 — see `LICENSE`.

To add an icon: copy `svg/32/<name>.svg` from the npm package (`npm pack @carbon/icons`)
into this folder and reference it by file name. The app tints icons at draw time, so the
SVGs stay single-colour (`currentColor`-free paths, filled black by default).

One is Seraphim's own, made from a Carbon icon (same license): `repeat--dot.svg` is
`repeat.svg` with a dot at its centre, for the soundboard's Loop on one track.
