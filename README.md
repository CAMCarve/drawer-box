# CAMCarve Drawer Box

A SolidCraft plugin that draws the parts of a drawer box laid flat on the sheet, with their corner
joints, the bottom's groove and the slide's notches. It models them in 3D, both as cut and
assembled, and writes the toolpaths into the design's routing job with the app's own routing
commands, so each is a toolpath like one made from the Routing tab's forms.

It is built like CAMCarve Lightbox Frame: Rust compiled to a WebAssembly component.

**Status:** being built. The first release's features are tracked in this repository's issues.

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
