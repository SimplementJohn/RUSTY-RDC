# Changes to gpui_renderer_d3d11 0.3.0

This is the crate from crates.io, with one change in `src/directx_renderer.rs`: the picture of a window is a topmost DirectComposition target instead of the one below.

A window has one place for each. HyperGlass (`rf-glass`, see `docs/decisions/0024`) draws behind the picture and needs the lower one. We have no child windows, which a topmost picture would cover.

Remove this folder and the `[patch.crates-io]` entry once GPUI lets the program choose.
