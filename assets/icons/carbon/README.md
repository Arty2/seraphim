# IBM Carbon icons

The 32 px SVGs from [`@carbon/icons`](https://github.com/carbon-design-system/carbon/tree/main/packages/icons)
v11.92.0 (`certificate--check.svg`, `compare.svg`, `error--outline.svg`, `global-filters.svg`, `network-time-protocol.svg`, `power.svg`, `rotate--clockwise.svg`, `share.svg`, `sight.svg`,
`sync-settings.svg`, `text-link.svg`, `user--simulation.svg` and `voice-activate.svg` v11.94.0) that Seraphim's UI uses.
Licensed under Apache-2.0 — see `LICENSE`.

To add an icon: copy `svg/32/<name>.svg` from the npm package (`npm pack @carbon/icons`)
into this folder and reference it by file name. The app tints icons at draw time, so the
SVGs stay single-colour (`currentColor`-free paths, filled black by default).

Some are Seraphim's own, made from Carbon icons (same license): `repeat--dot.svg` is
`repeat.svg` with a dot at its centre, for the soundboard's Loop on one track. The
`inset--*.svg`, where a shared screen has the camera, are `expand-screen--filled.svg` without its
arrow, turned to each corner, and the same two boxes side by side.
