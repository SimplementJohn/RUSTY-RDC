# AGENTS.md

RUSTY-RDC: a native clone of Windows Remote Desktop Connection (`mstsc`) in Rust, with GPUI and IronRDP. It also opens SSH servers. For Windows, and for Linux (X11, `docs/decisions/0018`).

## Read first

- `GUARDRAILS.md`: what must match `mstsc`, and the rules for certificates and credentials. It wins over everything else.
- `CONTRIBUTING.md`: scope and pull request rules.

## Commands

| Task | Command |
|---|---|
| Run with made-up data | `cargo run -p app -- --demo` |
| Format | `cargo fmt` |
| Lint, as in CI | `cargo clippy --workspace --all-targets -- -D warnings` |
| Test one crate | `cargo test -p <crate> <filter>` |
| Test everything | `cargo t` |
| Test on Linux, with a keyring for the tests | `scripts/test-linux.sh` |
| Make the `.deb` and the AppImage | `packaging/linux/package.sh target/release/rusty-rdc <version> <folder>` |
| Dependencies | `cargo deny --locked check licenses sources advisories` |
| CI scripts | `cd .github/scripts && python -m unittest` |
| Picture of a window | `powershell -ExecutionPolicy Bypass -File scripts/window-shot.ps1 -Exe <rusty-rdc.exe> -Out <shot.png> -Arguments "--demo" -WaitSeconds 2` |

`window-shot.ps1` works in the background. Prefer its `-PostKeys` to `-Keys`, which takes the focus from the user.

If the repository is on a network drive, set `CARGO_TARGET_DIR` to a local folder.

## Rules

- The project is in English only: code, comments, commits, issues, pull requests, answers, documents, and what the workflows write. The one exception is the translations the program shows.
- Comments in the code say why, not what.
- Every text the user sees goes through `ui_kit::i18n::tr(french, english)`. Take the words from `mstsc`. Add the text to each file of `crates/win/languages`: English, a tab, the translation. A test finds what is missing.
- `unsafe` lives in `crates/win` where possible, always with a `SAFETY` comment.
- No password in a log, an error, a `Debug` output or a file. Certificates are never accepted without the user's choice.
- Tests connect to `127.0.0.1` only, and use `*.example` names and `192.0.2.x` addresses.
- Never read, print or commit real `.rdp` files, saved credentials or the `mstsc` history of the computer you work on.
- No placeholder: a feature that is not there says so.

## Where a change lives

| Change | Place |
|---|---|
| Command line, start, which window opens when, `--demo` | `crates/app` |
| Main window, its tabs, what an option enables | `crates/ui/launcher` |
| Credentials, certificate, audio, resources, gateway and error windows | `crates/ui/dialogs` |
| Remote picture, mouse, connection bar, full screen, monitors | `crates/ui/session` |
| The dock beside the sessions | `crates/ui/dock` |
| Several sessions side by side: places, titles, what a drag shows | `crates/ui/split`; what it does to the sessions in `crates/app/src/side.rs` |
| Which sessions are open, later starts of the program | `crates/app/src/sessions.rs` |
| Colours, fonts, buttons, lists, sliders | `crates/ui/ui-kit` |
| Connecting, reconnecting, certificates, what goes to IronRDP | `crates/engine` |
| Connecting to an SSH server, its screen, its files (`files.rs`) | `crates/ssh` |
| The window of a terminal | `crates/ui/terminal` |
| Tiles and dirty regions | `crates/engine/src/frame.rs` |
| Keys of `.rdp` files, their defaults | `crates/rdpfile`: file format in `document.rs`, typed settings in `settings.rs` |
| The add-on of Rusty Files | `crates/app/src/add_on.rs` reads its look, `crates/ui/ui-kit/src/host.rs` gives it to the theme, `crates/win/src/glass.rs` draws the glass |
| Saved sign-ins | `crates/credentials` |
| Finding, checking and installing updates | `crates/updater` |
| Languages, keyboard, monitors, icons, registry, file dialogs | `crates/win`; for Linux `crates/win/src/linux`, with the same functions |
| Menu entry, kinds of files and packages of Linux | `packaging/linux` |
| The server the tests connect to | `crates/test-server` |
| Workflows, release, PR gate | `.github` |
| Changed copies of libraries | `vendor`, each with a `CHANGES-RUSTY-RDC.md` |

A new option of an `.rdp` file usually touches `rdpfile` (key and type), `launcher` or `dialogs` (control) and `engine` (effect).

## Crate layers

| Layer | Crates | May use |
|---|---|---|
| Program | `app` | everything below, not `test-server` in the shipped program |
| Windows | `launcher`, `dialogs`, `session`, `terminal`, `dock`, `split` | `ui-kit` and the base |
| Widgets | `ui-kit` | `win` |
| Base | `engine`, `rdpfile`, `credentials`, `ssh`, `updater`, `win` | `engine` uses `rdpfile` and `credentials`; the others use none of ours |
| Tests | `test-server` | a dev-dependency only |

- The window crates do not use each other. `app` connects them with events and callbacks.
- `engine` has no interface code, and no IronRDP type in its public API.
- GPUI is used only in `app` and `crates/ui`.
- `crates/app/tests/layers.rs` checks this table, and that views take their colours from `ui-kit/src/theme.rs`. Lengths go through `theme::dp`: the Rusty style is larger.

## Before you open the PR

1. Run the format, lint and test commands above.
2. Read the diff again as a reviewer would, best with a fresh agent session. Fix what is real.
3. Title: `type(scope): message`, from the user's view.
4. Fill in the Summary and Tests sections of the template. Tests says what ran and what did not. Never write that something works if you did not run it.
5. A change under `crates/ui/` in a `src/` folder needs a screenshot taken with `--demo`. No visible change: tick `- [x] No visible change` and say why.
6. Look at the `Ready for review` check, or run `python .github/scripts/pr_gate.py --dry-run <PR number>`. The labels `gate: no visual` and `gate: skip` are for maintainers only.
