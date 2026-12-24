# RUSTY-RDC

**A native Rust clone of Windows Remote Desktop Connection (`mstsc`).** Same windows, same options, same `.rdp` files. The interface is drawn with [GPUI](https://www.gpui.rs/), the protocol is [IronRDP](https://github.com/Devolutions/IronRDP).

[![Test](https://github.com/SimplementJohn/RUSTY-RDC/actions/workflows/test.yml/badge.svg)](https://github.com/SimplementJohn/RUSTY-RDC/actions/workflows/test.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[Français](#français) · [Build](#build-from-source) · [Limitations](#limitations) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md)

> [!NOTE]
> Unofficial project, not affiliated with Microsoft. Windows and Remote Desktop Connection are products of Microsoft.

> [!WARNING]
> **Status: early.** So far it is tested against its own small RDP server on the same computer, and is **unverified against real Windows hosts**. Keep `mstsc` at hand, and do not rely on RUSTY-RDC for important work yet.

![The original style, and the Rusty style with its GitHub tab](docs/images/launcher.png)

## Features

**Launcher**

- The small window and the full one with its tabs: General, Display, Local Resources, Experience, Advanced
- Opens and saves `.rdp` files, and keeps the settings it does not know
- Suggests the computers and user names `mstsc` remembers. It only reads them
- French or English, light or dark, following Windows
- Three styles: "Mica", the default, with our own icons; "Original", as `mstsc`; and "Rusty", larger, over Mica, Mica Alt or acrylic. The GitHub tab changes them
- Installs its own updates from GitHub, signed, and never during a session. The GitHub tab turns this off

**Session**

- Network Level Authentication (CredSSP), Remote Desktop gateway, automatic reconnection
- Dynamic resize, full screen, several monitors, a connection bar that can be pinned
- Clipboard (text and files), sound, microphone, drives, printers, ports, smart cards, WebAuthn
- Windows key combinations sent to the remote computer (Alt+Tab, the Windows key, Ctrl+Alt+End)

**Security**

- Server certificates are always checked. If one cannot be verified, the Advanced tab decides: warn, refuse or connect
- Passwords are saved only in the Windows Credential Manager, never in an `.rdp` file, a log or a command line

## Install

Download the `.exe` from the [latest release](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest), `x64` for most computers, and start it. There is nothing to install. Keep it in a folder of your own, such as `Documents`, so that it can update itself.

The program has no Authenticode signature yet: Windows may show "Windows protected your PC" at the first start. [SECURITY.md](SECURITY.md#verify-a-download) explains how to verify a download.

## Command line

```text
rusty-rdc [file.rdp] [/v:server[:port]] [options]
```

| Option | Effect |
|---|---|
| `/v:<server[:port]>` | The computer to connect to |
| `/f` | Full screen |
| `/w:<width>` `/h:<height>` | Size of the remote desktop |
| `/multimon`, `/span` | Use all monitors |
| `/admin` | Administrative session |
| `/public` | Public mode: nothing is cached on disk |
| `/prompt` | Always ask for the credentials |
| `/restrictedAdmin`, `/remoteGuard` | Connect without sending the password to the remote computer |
| `/lang:fr`, `/lang:en` | Language of the interface |
| `/theme:light`, `/theme:dark` | Theme, instead of the one of Windows |
| `/style:mica`, `/style:original`, `/style:rusty` | Style for this run |
| `--demo[:<tab>]` | Made-up data, no connection |
| `/edit <file.rdp>` | Open the file in the launcher |
| `/l` | List the monitors |
| `/?` | Help |

## Build from source

You need Windows 10 or 11 and:

- [rustup](https://rustup.rs/). It installs the Rust version pinned in [rust-toolchain.toml](rust-toolchain.toml) by itself
- [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/) with "Desktop development with C++", which includes the Windows SDK

```sh
git clone https://github.com/SimplementJohn/RUSTY-RDC
cd RUSTY-RDC
cargo run -p app              # the app
cargo run -p app -- --demo    # with made-up data, for screenshots
cargo build -p app --release  # target/release/rusty-rdc.exe
```

NASM is not needed: on x64 the build uses the assembled objects that `aws-lc-sys` ships (`.cargo/config.toml`). Building **on an ARM64 computer** may also need CMake and clang (LLVM).

If the repository is on a network drive, point `CARGO_TARGET_DIR` at a local folder. The build is very slow otherwise.

## How it works

```mermaid
flowchart TD
    app["app: arguments, windows, --demo"]
    subgraph ui["crates/ui"]
        launcher["launcher"]
        dialogs["dialogs"]
        session["session"]
        uikit["ui-kit"]
    end
    engine["engine: one RDP session"]
    rdpfile["rdpfile: .rdp files, settings"]
    credentials["credentials"]
    win["win: Win32"]
    ironrdp["IronRDP"]
    host[("Remote computer")]

    app --> ui
    launcher --> uikit
    dialogs --> uikit
    session --> uikit
    ui --> engine
    ui --> rdpfile
    ui --> win
    app --> credentials
    app --> updater["updater"]
    engine --> rdpfile
    engine --> ironrdp
    ironrdp <-->|"TLS, CredSSP, RDP"| host
```

The engine writes the remote picture into a framebuffer cut in tiles. The session window uploads only the tiles that changed to the GPU.

| Crate | What it does |
|---|---|
| `crates/app` | The program `rusty-rdc.exe`: arguments, windows, `--demo` |
| `crates/ui/launcher` | The main window and its six tabs |
| `crates/ui/dialogs` | Credentials, certificate, audio, resources, gateway and error windows |
| `crates/ui/session` | The remote desktop window, connection bar, full screen |
| `crates/ui/ui-kit` | Theme, widgets and translations |
| `crates/engine` | One session over IronRDP: configuration, events, certificates, reconnection |
| `crates/rdpfile` | Reads and writes `.rdp` files, typed settings |
| `crates/credentials` | Saved sign-ins in the Windows Credential Manager |
| `crates/updater` | Finds, checks and installs new versions from GitHub |
| `crates/win` | The Win32 calls: keyboard hook, monitors, icons, registry, file dialogs |
| `crates/test-server` | A local RDP server, for tests only |

The reasons behind the main choices are in [docs/decisions](docs/decisions/README.md).

## Limitations

- **Passwords saved by `mstsc` cannot be reused.** Windows does not give them to other applications. Enter them once in RUSTY-RDC.
- **Web account sign-in (Entra ID) does not work.** It needs an application registered in Entra. The option is shown and saved, and connecting with it says so.
- `/shadow` and `/control` are not supported. They answer with a message.
- Mica and acrylic need Windows 11 22H2 or newer. Before that, the windows have a plain colour.
- Windows only. No Linux, no macOS.
- The `mstsc` icons of the original style are read from your own Windows. If they are not there, RUSTY-RDC draws its own.

## Your data

RUSTY-RDC keeps its settings in `%APPDATA%\RustyRDC` and its sign-ins in the Windows Credential Manager under `RustyRDC/<computer>`. It imports `Documents\Default.rdp` at the first start, and never changes the settings, history or sign-ins of `mstsc`.

"Logs" in the GitHub tab opens the folder of `rusty-rdc.log`: starts, connections, errors, crashes and freezes. It holds no password, and the names of computers and users and the addresses are replaced by `***`. It stays on your computer.

### Network

RUSTY-RDC connects to the computers you ask for, and to `api.github.com` and `github.com` to look for updates while the box in the GitHub tab is ticked, or when you press "Check now". It sends no telemetry.

## Français

**Un clone natif de « Connexion Bureau à distance » (`mstsc`), écrit en Rust.** Mêmes fenêtres, mêmes options, mêmes fichiers `.rdp`. L'interface est en français ou en anglais, selon la langue de Windows.

> [!NOTE]
> Projet non officiel, sans lien avec Microsoft.

> [!WARNING]
> **État : tout début.** Le logiciel n'est testé pour l'instant qu'avec son propre petit serveur RDP local. Il n'a **pas encore été vérifié avec de vrais ordinateurs Windows**. Gardez `mstsc` sous la main.

- **Installer** : téléchargez le `.exe` `x64` de la [dernière version](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest) et lancez-le. Rangez-le dans un dossier à vous (Documents par exemple) pour qu'il puisse se mettre à jour seul. Le programme n'a pas encore de signature Authenticode : Windows peut afficher un avertissement au premier lancement.
- **Mises à jour** : automatiques depuis GitHub, signées, jamais pendant une session. L'onglet GitHub permet de les désactiver.
- **Apparence** : trois styles, « Mica » (par défaut), « Original » comme `mstsc`, et « Rusty » plus grand (Mica, Mica Alt, acrylique ou uni), clair ou sombre selon Windows. Tout se règle dans l'onglet GitHub.
- **Compiler** : installez [rustup](https://rustup.rs/) et les Build Tools de Visual Studio (« Développement Desktop en C++ »), puis lancez `cargo run -p app`. Avec `-- --demo`, l'application affiche des données fictives.
- **Mots de passe** : Windows ne donne pas aux autres applications ceux que `mstsc` a enregistrés. Saisissez-les une fois dans RUSTY-RDC, qui les garde uniquement dans le Gestionnaire d'identifiants Windows.
- **Journaux** : « Journaux » dans l'onglet GitHub ouvre leur dossier. Sans mot de passe, noms et adresses remplacés par `***`, et rien n'est envoyé.
- **Certificats** : toujours vérifiés. L'onglet Avancé décide quoi faire en cas d'échec : avertir, refuser ou connecter.
- **Vos réglages `mstsc` ne sont jamais modifiés.** Ceux de RUSTY-RDC sont dans `%APPDATA%\RustyRDC`.
- **Limites** : pas de connexion par compte web (Entra ID), pas de `/shadow` ni de `/control`, Windows seulement.

Les tickets et pull requests en français sont les bienvenus. Le code et les commentaires sont en anglais.

## License

[MIT](LICENSE). The project workflow, scripts and document structure come from [rusty-teams](https://github.com/danieldaeschle/rusty-teams) by Daniel Däschle, see [NOTICE](NOTICE).
