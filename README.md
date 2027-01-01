# CAMCarve Drawer Box

A SolidCraft plugin that draws the parts of a drawer box laid flat on the sheet, with their corner
joints, the bottom's groove and the slide's notches. It models them in 3D, both as cut and
assembled, and writes the toolpaths into the design's routing job with the app's own routing
commands, so each is a toolpath like one made from the Routing tab's forms.

It is built like CAMCarve Lightbox Frame: Rust compiled to a WebAssembly component.

**Status:** being built. The first release's features are tracked in this repository's issues.

## Slides

The **Slides** field fills in the clearances from the slide maker's published spec sheet. Numbers
you type stay as typed. The run says in its warnings where the box breaks the maker's rules, and
never changes a size you entered.

- **Blum TANDEM plus BLUMOTION 563H (undermount).** From Blum's 2017 catalog, pages 14 and 15:
  - The inside width is the opening less 42 mm.
  - The sides are 13 to 16 mm thick.
  - The box is at most the opening's height less 21 mm, with 14 mm under it and at least 7 mm over it.
  - Drawer lengths are 229, 305, 381, 457 and 533 mm (9 to 21 in), each with the least cabinet depth it needs.
  - The back is notched 35 mm from the box's outside face by 13 mm high at each bottom corner.
  - Blum's 2013 edition gives the opening less 20 mm and 6 mm over; the newer figures are used.
  - The locking devices' bores are left to Blum's template.
- **Accuride 3832E (side-mount).** From Accuride's 3832E/3834E quick reference (2016):
  - 1/2 in each side, up to 1/32 in more.
  - The slide is 1.8 in high.
  - Lengths run 6 to 28 in. The reply names the longest slide the box takes.

## Building

- `cargo test` and `cargo clippy --all-targets -- -D warnings` run the drawer's sizing and the
  form's reading natively.
- `tools/package.sh` builds the WebAssembly component and `dist/drawer-box.zip`. It needs the
  `wasm32-unknown-unknown` target and `wasm-tools`.
- `solidcraft-cli plugin test dist/drawer-box.zip` runs every case in `tests/` on the host. Until a
  SolidCraft release has the routing commands, the host is the `routing-cli` pre-release of
  CAMCarve/routing, as in CI.
- The form's fields are written in `tools/manifest.py`. Run `python3 -I tools/manifest.py plugin.json`
  after changing them; it also writes `src/defaults.json`.
