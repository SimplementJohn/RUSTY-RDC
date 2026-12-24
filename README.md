<div align="center">

<img src="crates/app/assets/icon/rusty-rdc-256.png" alt="RUSTY-RDC logo" width="120">

# RUSTY-RDC

**Windows Remote Desktop Connection, rebuilt in Rust. Same windows, same options, same `.rdp` files.**

[![Test](https://github.com/SimplementJohn/RUSTY-RDC/actions/workflows/test.yml/badge.svg)](https://github.com/SimplementJohn/RUSTY-RDC/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/SimplementJohn/RUSTY-RDC?color=ff7a00)](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-c4642d)](https://www.gpui.rs/)
[![IronRDP](https://img.shields.io/badge/protocol-IronRDP-8a4a2b)](https://github.com/Devolutions/IronRDP)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-3b3b3b)](#install)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[Install](#install) · [Features](#features) · [Languages](#eight-languages) · [How it works](#how-it-works) · [Limitations](#limitations) · [Roadmap](ROADMAP.md) · [Français](#français)

<a href="https://github.com/SimplementJohn/RUSTY-RDC/releases/latest"><img src="docs/images/hero.png" alt="The launcher, its Local Resources tab, and a session with the Stats for nerds panel" width="900"></a>

</div>

> [!NOTE]
> Unofficial project, not affiliated with Microsoft. Windows and Remote Desktop Connection are products of Microsoft. Every picture here shows made-up data.

> [!WARNING]
> **Status: early.** First sessions with real Windows computers opened, on one and on three monitors. Everything else is tested against its own small RDP server, **not yet against real Windows hosts**: sound, drives, printers, gateway, remote restart... Keep `mstsc` at hand, and do not rely on RUSTY-RDC for important work yet.

## Install

Download the `.exe` from the [latest release](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest), `x64` for most computers, and start it. It runs as it is.

To keep it, press **Install...** in the GitHub tab. It needs no administrator rights. RUSTY-RDC then is in the Start menu and in the settings of Windows, where you can uninstall it, and saved connections get an icon of their own:

<img src="docs/images/file-icon.png" alt="The icon of a saved connection, in its sizes" width="420">

- `.rrdp` files open with RUSTY-RDC at once. They hold one computer, as `.rdp` files do (choose the type in "Save As"), or a group of them.
- `.rdp` files stay with `mstsc` until you choose otherwise. Windows lets only you do that: **Open .rdp files...** in the GitHub tab, once installed, says what to choose and opens the right page.

The program has no Authenticode signature yet: Windows may show "Windows protected your PC" at the first start. [SECURITY.md](SECURITY.md#verify-a-download) explains how to verify a download.

## Features

| | |
|---|---|
| **Servers** | Saved with a colour, a logo, tags and a note. [Import](#bring-your-list) from RDCMan and mRemoteNG |
| **Sessions** | Several at once in a [dock](#every-session-one-dock), one or all monitors, automatic reconnection |
| **Files** | `.rdp` as `mstsc`, or [`.rrdp`](#several-servers-in-one-file) with several servers in one |
| **Remote PC** | Task Manager, lock, restart, shut down, 60 pictures a second |
| **Stats** | [Ping, losses, throughput](#stats-for-nerds), in a panel or pinned to the screen |
| **At home** | [Eight languages](#eight-languages), three styles, light and dark, updates by itself |

### Your servers, one click away

![The saved servers, and the window to edit one](docs/images/servers.png)

Save each computer with a **name, a colour, a logo or a picture of your own**, and its sign-in. A click connects. Type to search, drag to sort, right-click for the rest. The password goes to the Windows Credential Manager, the settings to an `.rdp` file that `mstsc` can open.

Right-click a server and choose **Save as a file...** to take it with you, or **Save As...** in the General tab to put all your servers in one file. Two kinds of file:

![The choice between the two kinds of file](docs/images/format.png)

| | `.rrdp` | `.rdp` |
|---|---|---|
| Connection settings | yes | yes |
| Name, colour, logo, tags | yes | no |
| Several servers | yes | no |
| Note, password | no | no |
| Opens with `mstsc` | no | yes |

### Every session, one dock

![The dock at the edge of the screen](docs/images/dock.png)

Open as many sessions as you like. A small **wave** at the edge of the main screen shows where the **dock** hides: bring the mouse there and it slides out. A click goes to a session, and in full screen one picture pushes the other away.

<img align="right" src="docs/images/remote-actions.png" alt="The menu of a tile in the dock" width="240">

- Drag a tile to change the order, right-click to minimize or disconnect
- Right-click also opens the Task Manager of the remote computer, sends `Ctrl+Alt+Del`, locks it, restarts it, shuts it down, or allows 60 pictures a second instead of 30
- Drag the dock by its handle to the left or right edge, or pin it to keep it open
- **+** opens a saved server or any other computer without leaving the session
- `Ctrl+Alt+Left` and `Ctrl+Alt+Right` change session from the keyboard

<br clear="right">

### Several servers in one file

![The window that makes a group](docs/images/group.png)

**Make a group...** in the Servers tab puts several computers in one `.rrdp` file. Tick them, sort them, and give each a colour and a logo before you save. A double-click on the file shows the list, connects to all of them and fills the dock. A session you closed stays there in grey: a click connects again. Passwords are never in the file.

To change a `.rrdp` file later, right-click it and choose **Configure with RUSTY-RDC** (on Windows 11, under "Show more options"). A file with one computer can get others there too.

### Bring your list

![The window that shows what an import found](docs/images/import.png)

**Import...** in the Servers tab reads the lists of **RDCMan** and **mRemoteNG** (`.rdg`, `confCons.xml`, `.csv`) and as many `.rdp` files as you select. You see every computer before anything is saved. Folders become **tags**: a click on one shows its servers. Add a note, or mark your favourites to keep them first. Passwords are never read: each server asks once.

### Three styles

![The Mica, Original and Rusty styles](docs/images/styles.png)

**Mica** is the default: the layout you know, in orange, over the material of Windows 11. **Original** looks like `mstsc`. **Rusty** is larger, over Mica, Mica Alt or acrylic. All follow the light or dark theme of Windows, and the GitHub tab changes them at once.

![The icons of the Mica and Rusty styles](docs/images/icons.png)

### Stats for nerds

<img align="right" src="docs/images/stats-panel.png" alt="The Stats for nerds panel" width="300">

Press `Ctrl+Alt+S` in a session, or click the signal icon of the connection bar.

- **Ping** to the remote computer: last, lowest, average, highest, jitter
- **Lost packets**, marked in red on the chart
- **TCP throughput**, received and sent, and what was sent again
- **Pictures per second**, and the time to draw them
- **Transport**, delay and bandwidth, duration, reconnections

**Pin a chart** and it stays on the screen when you close the panel: only the curve, no text, in the corner you choose. The mouse goes through it.

**UDP** runs beside TCP. With TCP, a lost packet holds up all that follow; UDP can shorten these hitches. Untick it if the connection becomes unstable: it counts from the next connection on.

Nothing is measured while the panel is closed and no chart is pinned. A computer that does not answer pings is shown as such, not as "100 % lost".

<br clear="both">

![Three pinned charts in a corner, and the panel](docs/images/stats.png)

### One bar, every monitor

![The connection bar of full screen](docs/images/connection-bar.png)

Drag the bar along the edge, or onto another monitor: the session follows. The button beside the pin puts the running session on **all your monitors**, and back to one.

### Eight languages

RUSTY-RDC speaks the language of your Windows: **English, French, German, Spanish, Italian, Dutch, Polish or Brazilian Portuguese**, and English for any other. The GitHub tab changes it at once, without a restart.

French and English use the words of `mstsc`. The six others were translated with AI and no native speaker has read them yet: corrections are welcome in [`crates/win/languages`](crates/win/languages), one line for each text.

### And the rest

<details>
<summary><b>Launcher</b></summary>

- The small window and the full one with its tabs: Servers, General, Display, Local Resources, Experience, Advanced
- Opens and saves `.rdp` files, and keeps the settings it does not know
- Suggests the computers and user names `mstsc` remembers. It only reads them

</details>

<details>
<summary><b>Session</b></summary>

- Network Level Authentication (CredSSP), Remote Desktop gateway, automatic reconnection
- UDP beside TCP on direct connections, H.264 with the decoder of Windows
- Dynamic resize, full screen, several monitors
- Clipboard (text and files), sound, microphone, drives, printers, ports, smart cards, WebAuthn
- Windows key combinations sent to the remote computer (Alt+Tab, the Windows key, Ctrl+Alt+End)

</details>

<details>
<summary><b>Security</b></summary>

- Server certificates are always checked. If one cannot be verified, the Advanced tab decides: warn, refuse or connect
- Passwords are saved only in the Windows Credential Manager, never in an `.rdp` file, a log or a command line
- Every release is signed, and the program checks it before it updates itself

</details>

<details>
<summary><b>Updates</b></summary>

- Installs its own updates from GitHub, never during a session. The GitHub tab shows how much arrived
- It restarts by itself when nobody uses it, or when you press **Restart**. The dock shows a dot
- The GitHub tab turns updates off

<img src="docs/images/github-tab.png" alt="The GitHub tab" width="380">

</details>

## Command line

The options of `mstsc`, and a few of our own.

<details>
<summary><b>All options</b></summary>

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
| `/lang:<code>` | Language for this run: `de`, `en`, `es`, `fr`, `it`, `nl`, `pl` or `pt` |
| `/theme:light`, `/theme:dark` | Theme, instead of the one of Windows |
| `/style:mica`, `/style:original`, `/style:rusty` | Style for this run |
| `--demo[:<tab>]` | Made-up data, no connection. `--demo:stats` shows the panel, `--demo:update` a new version, `--demo:download` one on its way |
| `/edit <file.rdp>` | Open the file in the launcher |
| `/l` | List the monitors |
| `/?` | Help |

</details>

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
        dock["dock"]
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
    dock --> uikit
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

<details>
<summary><b>The crates</b></summary>

| Crate | What it does |
|---|---|
| `crates/app` | The program `rusty-rdc.exe`: arguments, windows, `--demo` |
| `crates/ui/launcher` | The main window and its seven tabs |
| `crates/ui/dialogs` | Credentials, certificate, audio, resources, gateway and error windows |
| `crates/ui/session` | The remote desktop window, connection bar, stats, full screen |
| `crates/ui/dock` | The dock at the edge of the screen |
| `crates/ui/ui-kit` | Theme and widgets |
| `crates/engine` | One session over IronRDP: configuration, events, certificates, reconnection |
| `crates/rdpfile` | Reads and writes `.rdp` and `.rrdp` files, typed settings, saved servers, imports |
| `crates/credentials` | Saved sign-ins in the Windows Credential Manager |
| `crates/updater` | Finds, checks and installs new versions from GitHub |
| `crates/win` | The languages, and the Win32 calls: keyboard hook, monitors, icons, registry, file dialogs |
| `crates/test-server` | A local RDP server, for tests only |

</details>

The reasons behind the main choices are in [docs/decisions](docs/decisions/README.md).

## Limitations

- **Passwords saved by `mstsc` cannot be reused.** Windows does not give them to other applications. Enter them once in RUSTY-RDC.
- **Web account sign-in (Entra ID) does not work.** It needs an application registered in Entra. The option is shown and saved, and connecting with it says so.
- `/shadow` and `/control` are not supported. They answer with a message.
- Mica and acrylic need Windows 11 22H2 or newer. Before that, the windows have a plain colour.
- UDP and H.264 are on, but no test covers them yet: the test server has neither.
- Windows only. No Linux, no macOS.
- The `mstsc` icons of the original style are read from your own Windows. If they are not there, RUSTY-RDC draws its own.

## Your data

RUSTY-RDC keeps its settings in `%APPDATA%\RustyRDC` and its sign-ins in the Windows Credential Manager under `RustyRDC/`. Saved servers are in its `servers` folder, without their passwords. It imports `Documents\Default.rdp` at the first start, and never changes the settings, history or sign-ins of `mstsc`.

"Logs" in the GitHub tab opens the folder of `rusty-rdc.log`: starts, connections, errors, crashes and freezes. It holds no password, and the names of computers and users and the addresses are replaced by `***`. It stays on your computer.

### Network

RUSTY-RDC connects to the computers you ask for, pings them once a second while "Stats for nerds" is open or one of its charts is pinned, and connects to `api.github.com` and `github.com` to look for updates while the box in the GitHub tab is ticked, or when you press "Check now". It sends no telemetry.

## Français

**Un clone natif de « Connexion Bureau à distance » (`mstsc`), écrit en Rust.** Mêmes fenêtres, mêmes options, mêmes fichiers `.rdp`. L'interface parle huit langues et suit celle de Windows. L'onglet GitHub permet d'en changer.

> [!NOTE]
> Projet non officiel, sans lien avec Microsoft.

> [!WARNING]
> **État : tout début.** Les premières sessions avec de vrais ordinateurs Windows s'ouvrent, sur un et sur trois écrans. Le reste n'est testé qu'avec son propre petit serveur RDP local, **pas encore avec de vrais ordinateurs Windows**. Gardez `mstsc` sous la main.

- **Installer** : téléchargez le `.exe` `x64` de la [dernière version](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest) et lancez-le. Pour le garder, cliquez sur « Installer... » dans l'onglet GitHub : menu Démarrer, désinstallation depuis les Paramètres, sans droits d'administrateur. Le programme n'a pas encore de signature Authenticode : Windows peut afficher un avertissement au premier lancement.
- **Fichiers** : une fois installé, les fichiers `.rrdp` s'ouvrent avec RUSTY-RDC et portent son icône. Ils contiennent un ordinateur, comme un `.rdp`, ou un groupe. Pour les `.rdp`, Windows vous laisse choisir vous-même : bouton « Associer les .rdp... » dans l'onglet GitHub, qui explique quoi choisir. « Enregistrer sous... » dans l'onglet Général propose un seul `.rrdp` avec tous vos serveurs. Clic droit sur un serveur, « Enregistrer en fichier... » : `.rrdp` garde nom, couleur, logo et étiquettes, `.rdp` reste lisible par Windows.
- **Serveurs** : enregistrez chaque ordinateur avec un nom, une couleur, un logo ou votre image, et ses identifiants. Un clic connecte. Tapez pour chercher, glissez pour ranger, clic droit pour le reste.
- **Groupes** : « Créer un groupe... » met plusieurs serveurs dans un seul fichier `.rrdp`, avec leurs couleurs et leurs logos. Un double-clic les connecte tous et remplit le dock. Jamais de mot de passe dans le fichier. Pour le modifier : clic droit sur le fichier, « Configurer avec RUSTY-RDC » (sous Windows 11, dans « Afficher plus d'options »).
- **Importer** : les listes de RDCMan et mRemoteNG, et vos fichiers `.rdp`, avec un aperçu avant d'enregistrer. Les dossiers deviennent des étiquettes. Les mots de passe ne sont jamais lus.
- **Mises à jour** : automatiques depuis GitHub, signées, jamais pendant une session. L'application redémarre seule quand personne ne s'en sert, ou d'un clic sur « Redémarrer ». L'onglet GitHub permet de les désactiver.
- **Apparence** : trois styles, « Mica » (par défaut), « Original » comme `mstsc`, et « Rusty » plus grand (Mica, Mica Alt, acrylique ou uni), clair ou sombre selon Windows. Tout se règle dans l'onglet GitHub.
- **Dock** : plusieurs sessions dans un seul programme. Une petite vague au bord de l'écran principal montre où passer la souris. Clic pour changer de session, glisser pour le mettre à gauche ou à droite, `Ctrl+Alt+Gauche` / `Droite` au clavier. Clic droit : gestionnaire des tâches, verrouiller, redémarrer ou éteindre le PC distant, passer à 60 images/s.
- **Stats pour nerds** : `Ctrl+Alt+S` pendant une session, ou un clic sur l'icône de signal. Ping, paquets perdus, débit, images par seconde, transport. Épinglez un graphique : il reste à l'écran sans texte, dans le coin choisi, et laisse passer la souris.
- **Barre de connexion** : faites-la glisser le long du bord ou vers un autre écran, la session suit. Le bouton à côté de l'épingle met la session sur tous les écrans, puis revient à un seul.
- **Compiler** : installez [rustup](https://rustup.rs/) et les Build Tools de Visual Studio (« Développement Desktop en C++ »), puis lancez `cargo run -p app`. Avec `-- --demo`, l'application affiche des données fictives.
- **Mots de passe** : Windows ne donne pas aux autres applications ceux que `mstsc` a enregistrés. Saisissez-les une fois dans RUSTY-RDC, qui les garde uniquement dans le Gestionnaire d'identifiants Windows.
- **Journaux** : « Journaux » dans l'onglet GitHub ouvre leur dossier. Sans mot de passe, noms et adresses remplacés par `***`, et rien n'est envoyé.
- **Certificats** : toujours vérifiés. L'onglet Avancé décide quoi faire en cas d'échec : avertir, refuser ou connecter.
- **Vos réglages `mstsc` ne sont jamais modifiés.** Ceux de RUSTY-RDC sont dans `%APPDATA%\RustyRDC`.
- **Limites** : pas de connexion par compte web (Entra ID), pas de `/shadow` ni de `/control`, Windows seulement.

Les tickets et pull requests en français sont les bienvenus. Le code et les commentaires sont en anglais.

## Contributing

Issues and pull requests are welcome, in English or in French. Start with [CONTRIBUTING.md](CONTRIBUTING.md), then [GUARDRAILS.md](GUARDRAILS.md): what must match `mstsc`, and the rules for certificates and passwords.

<a href="https://github.com/SimplementJohn/RUSTY-RDC/graphs/contributors"><img src="https://contrib.rocks/image?repo=SimplementJohn/RUSTY-RDC" alt="Contributors"></a>

## License

[MIT](LICENSE). The project workflow, scripts and document structure come from [rusty-teams](https://github.com/danieldaeschle/rusty-teams) by Daniel Däschle, see [NOTICE](NOTICE).
