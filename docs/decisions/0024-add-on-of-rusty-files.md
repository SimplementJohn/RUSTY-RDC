---
status: accepted
date: 2026-12-27
---

# ADR 0024: An add-on of Rusty Files

## Context

[Rusty Files](https://github.com/gelenmedya/rustyfiles) lists programs that it installs, updates and removes. Its [rules](https://github.com/gelenmedya/rustyfiles/blob/main/docs/addons.md) want a zip built by the CI, no update by the program itself, nothing left behind, and the look of Rusty Files, also while the program runs. That look includes HyperGlass, which ADR 0007 left out.

## Decision

- The same program is the add-on. It knows it from its place, `<add-ons>\rusty-rdc\<version>\rusty-rdc.exe` beside `installed.json`, and not from the variable `RUSTYFILES_LOOK` alone, which the programs started by an add-on inherit.
- As an add-on it looks for no update and cannot install itself: Rusty Files does both. The GitHub tab says so.
- As an add-on it writes nothing outside of its folder but its settings and the sign-ins the user saves, as everywhere else. `--uninstall` then ends at once. It never touches a RUSTY-RDC that is installed beside it.
- "Rusty Files" is a fourth look, there only (since ADR 0025 also beside an installed Rusty Files) and the default there: the Rusty style with the colours, font, text size and material of `look.json`. The file is looked at once a second. The user can choose another style, and another language than the one of Rusty Files.
- HyperGlass is the crate `rf-glass` of Rusty Files, at a pinned commit. It is the only dependency that does not come from crates.io. Where it does not work, the windows get acrylic.
- HyperGlass draws below the picture of a window, a place that GPUI takes for itself. `vendor/gpui_renderer_d3d11` is GPUI's renderer with that one line changed.
- The dock, the connection bar and the sessions look as in every style.

## Consequences

- Each release has two more files, `rusty-rdc-<version>-addon-x64.zip` and `-arm64.zip`. Their names say what they are for: everybody else takes the `.exe`.
- Rusty Files pins a version. Each new one needs a pull request there. `rusty-files.yml` prepares it after each release and opens an issue here with a link; a person says what they tried and sends it. It holds no token that could open the request itself: such a token could also write to this repository.
- Settings and saved servers are those of a RUSTY-RDC that is installed too. When that one runs already, "Open" in Rusty Files brings it to the front, with its own look.
- Without an installation, `.rrdp` files do not open with a double-click.
- An update of GPUI has to bring the change of the renderer along.
