<div align="center">

<img src="crates/app/assets/icon/rusty-rdc-256.png" alt="RUSTY-RDC logo" width="120">

# RUSTY-RDC

**Windows Remote Desktop Connection, rebuilt in Rust. Same windows, same options, same `.rdp` files. With SSH terminals beside your remote desktops. For Windows, Linux and the Steam Deck.**

[![Test](https://github.com/SimplementJohn/RUSTY-RDC/actions/workflows/test.yml/badge.svg)](https://github.com/SimplementJohn/RUSTY-RDC/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/SimplementJohn/RUSTY-RDC?color=ff7a00)](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-c4642d)](https://www.gpui.rs/)
[![IronRDP](https://img.shields.io/badge/protocol-IronRDP-8a4a2b)](https://github.com/Devolutions/IronRDP)
[![russh](https://img.shields.io/badge/SSH-russh-8a4a2b)](https://github.com/Eugeny/russh)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20Steam%20Deck-3b3b3b)](#install)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043)](LICENSE)

[What's new](#whats-new) · [Install](#install) · [Features](#features) · [Appearance](#appearance) · [Languages](#nine-languages) · [How it works](#how-it-works) · [Problems](#when-something-goes-wrong) · [Limitations](#limitations) · [Roadmap](ROADMAP.md)

<a href="https://github.com/SimplementJohn/RUSTY-RDC/releases/latest"><img src="docs/images/hero.png" alt="The saved servers, a session with the Stats for nerds panel, and the HyperGlass sliders" width="900"></a><br>
<sub>The saved servers with Mica, a session with the Stats for nerds panel, and the settings of HyperGlass. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>

</div>

> [!NOTE]
> Unofficial project, not affiliated with Microsoft. Windows and Remote Desktop Connection are products of Microsoft. Every picture here shows made-up data, and its caption names the version of RUSTY-RDC it was taken from. Unless it says otherwise, it shows the Rusty style with Mica.

> [!WARNING]
> **Status: early.** First sessions with real Windows computers opened, on one and on three monitors. Everything else is tested against its own small RDP server, **not yet against real Windows hosts**: sound, drives, printers, gateway, remote restart... SSH terminals were tried with OpenSSH on one computer, not yet with servers in daily use. Keep `mstsc` at hand, and do not rely on RUSTY-RDC for important work yet.

## What's new

| Version | |
|---|---|
| **0.19** | [HyperGlass](#hyperglass), the glass of Rusty Files, with its five sliders. On a computer with Rusty Files, RUSTY-RDC can take [its look](#the-look-of-rusty-files) |
| **0.18** | An [add-on of Rusty Files](#install). The Rusty style has a line for each setting, new lists and new sliders |
| **0.17** | Up to four sessions [side by side](#several-at-once-the-split-screen), and [files over SSH](#files-of-an-ssh-server) |
| **0.12** | [One window](#every-session-one-dock) for every session, with the dock at its edge |

Tunnels over SSH are not there yet: see the [roadmap](ROADMAP.md). Every version is described in the [releases](https://github.com/SimplementJohn/RUSTY-RDC/releases).

## Install

Everything is in the [latest release](https://github.com/SimplementJohn/RUSTY-RDC/releases/latest):

| System | File |
|---|---|
| Windows 10 and 11 | `windows-x64.exe`, or `windows-arm64.exe` |
| Ubuntu 22.04, Debian 12 and newer | `linux-x64.deb` |
| [Steam Deck](#steam-deck), other Linux systems | `linux-x64.AppImage` |

The `addon` files are for [Rusty Files](https://github.com/gelenmedya/rustyfiles), which can install RUSTY-RDC as an add-on: it then has [the look of Rusty Files](#the-look-of-rusty-files), and gets its updates from there. RUSTY-RDC is not in its add-on list yet.

### Windows

Start the `.exe`. It runs as it is.

To keep it, press **Install...** in the GitHub tab. It needs no administrator rights. RUSTY-RDC then is in the Start menu and in the settings of Windows, where you can uninstall it, and saved connections get an icon of their own:

<p align="center">
  <img src="docs/images/file-icon.png" alt="The icon of a saved connection, in its sizes" width="420"><br>
  <sub>The icon of a saved connection, in its sizes.</sub>
</p>

- `.rrdp` files open with RUSTY-RDC at once. They hold one computer, as `.rdp` files do (choose the type in "Save As"), or a group of them.
- `.rdp` files stay with `mstsc` until you choose otherwise. Windows lets only you do that: **Open .rdp files...** in the GitHub tab, once installed, says what to choose and opens the right page.

The program has no Authenticode signature yet: Windows may show "Windows protected your PC" at the first start. [SECURITY.md](SECURITY.md#verify-a-download) explains how to verify a download.

### Ubuntu and Debian

Open the `.deb` with the software centre, or run `sudo apt install ./rusty-rdc-*-linux-x64.deb`. RUSTY-RDC then is in the menu of your applications and opens `.rrdp` and `.rdp` files. The GitHub tab tells you about a new version: install its `.deb` the same way.

### Steam Deck

1. Go to desktop mode and download the `.AppImage`.
2. Right-click the file, **Properties**, **Permissions**, and allow it to run. Start it.
3. Press **Install...** in the GitHub tab. It needs no password, and RUSTY-RDC then updates itself. To remove it: `~/.local/share/rusty-rdc/RUSTY-RDC.AppImage --uninstall`.
4. For the game mode, find RUSTY-RDC in the menu, right-click it and choose **Add to Steam**.

In the game mode everything is larger and a session fills the screen. `Steam` + `X` opens the keyboard on the screen. Save the passwords in desktop mode: the game mode cannot ask for the one of your keyring.

> [!IMPORTANT]
> The Linux version is new. It was tested on a virtual screen with the test server, **not yet on a real Steam Deck** nor on a real desktop. [What is missing on Linux](#limitations).

<p align="center">
  <img src="docs/images/linux.png" alt="RUSTY-RDC on Linux"><br>
  <sub>The Servers and GitHub tabs on Linux, in the Rusty style. There are no materials there. <i>RUSTY-RDC 0.19.0, Ubuntu.</i></sub>
</p>

## Features

| | |
|---|---|
| **Servers** | Saved with a colour, a logo, tags and a note. [Import](#bring-your-list) from RDCMan and mRemoteNG |
| **SSH** | [Terminals](#ssh-the-same-way) in the same list and the same dock: password, key file or agent |
| **Sessions** | Several at once in a [dock](#every-session-one-dock), one or all monitors, automatic reconnection |
| **Files** | `.rdp` as `mstsc`, or [`.rrdp`](#several-servers-in-one-file) with several servers in one |
| **Remote PC** | Task Manager, lock, restart, shut down, 60 pictures a second |
| **Stats** | [Ping, losses, throughput](#stats-for-nerds), in a panel or pinned to the screen |
| **Appearance** | [Mica, HyperGlass or the look of `mstsc`](#appearance), light and dark |
| **At home** | [Nine languages](#nine-languages), updates by itself |

### Your servers, one click away

<p align="center">
  <img src="docs/images/servers.png" alt="The saved servers, and the window to edit an SSH server"><br>
  <sub>The saved servers, and the window to edit an SSH server. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

Save each computer with a **name, a colour, a logo or a picture of your own**, and its sign-in. A click connects. Type to search, drag to sort, right-click for the rest. The password goes to the Windows Credential Manager, or the keyring of your Linux desktop, the settings to an `.rdp` file that `mstsc` can open.

Right-click a server and choose **Save as a file...** to take it with you, or **Save As...** in the Servers or the General tab to put all your servers in one file. Two kinds of file:

<p align="center">
  <img src="docs/images/format.png" alt="The choice between the two kinds of file"><br>
  <sub>The choice between the two kinds of file. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

| | `.rrdp` | `.rdp` |
|---|---|---|
| Connection settings | yes | yes |
| Name, colour, logo, tags | yes | no |
| Several servers | yes | no |
| Note, password | no | no |
| Opens with `mstsc` | no | yes |

### SSH, the same way

<p align="center">
  <img src="docs/images/terminal.png" alt="The terminal of an SSH server"><br>
  <sub>The terminal of an SSH server. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

Add a server, choose **Terminal (SSH)**, and it gets the `>_` logo and port 22. A click opens its terminal, in a window of its own. `vim`, `htop` and `tmux` have their colours and the mouse. If you have a key already, in `~/.ssh` or in an agent, it is tried before a password is asked for.

| To | Do this |
|---|---|
| Copy | Select, then `Ctrl+C` or `Ctrl+Shift+C`. With nothing selected, `Ctrl+C` stops the command as usual |
| Paste | `Ctrl+V`, `Ctrl+Shift+V` or a right-click. Several lines are asked about first, unless the program there can take them safely |
| Paste what you selected last | Middle button of the mouse, without copying first. With nothing selected yet, it pastes the clipboard. In a program that uses the mouse, hold `Shift` |
| Search | `Ctrl+Shift+F`, in the last 10,000 lines |
| Change the size of the text | `Ctrl` and the wheel. `Ctrl+0` goes back |
| Go full screen | `F11`, `Alt+Enter` or the maximize button. The bar at the top is that of a remote desktop: pin, signal, minimize, restore, close. Drag it down for a window |
| Send or fetch files | `Ctrl+Shift+E`, or drop files on the terminal: [see below](#files-of-an-ssh-server) |
| See how fast the connection is | `Ctrl+Shift+S`, or a click on the signal in the bar |
| Go to another session | `Alt+1` to `Alt+9`, in the order of the dock |

The first connection shows the fingerprint of the server, and you decide. If it changes later, a warning says so, with **No** as the default.

#### Files of an SSH server

<p align="center">
  <img src="docs/images/files.png" alt="The files of the server beside its terminal"><br>
  <sub>The files of the server beside its terminal. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

**Drop files or folders on the terminal**: they go to the server, over the same connection (SFTP), without a second sign-in. `Ctrl+Shift+E`, **Files** in the menu of the dock or the folder in the full screen bar open the panel:

- Files dropped on a folder go into it, elsewhere into the folder that is shown
- A double-click opens a folder or downloads a file. `Ctrl` and `Shift` select several
- What comes from the server goes to your **Downloads** folder, and never replaces a file there
- A file of the server is only replaced once you say so. A transfer that stops leaves nothing half written under the name of the file
- Links inside folders are left out, and the panel says how many

### Every session, one dock

<p align="center">
  <img src="docs/images/dock.png" alt="The dock, the menus of its sessions and its list of servers"><br>
  <sub>The dock, the menu of a remote desktop, the menu of an SSH server, and the servers behind "+". <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

Open as many sessions as you like: they share **one window**. A small orange **wave** at its edge shows where the **dock** hides: bring the mouse there and it slides out. A click goes to another session, remote desktop or terminal, in the same place and at the same size. In full screen one picture pushes the other away.

Two buttons of the dock change that, and are remembered:

- **Separate windows** gives each session a window of its own
- **Dock at the edge of the screen** takes the dock out of the window. It then stays at the edge of the main screen, also over other programs, until the last session is closed

- Drag a tile to change the order, right-click to minimize or disconnect
- Right-click also opens the Task Manager of the remote computer, sends `Ctrl+Alt+Del`, locks it, restarts it, shuts it down, or allows 60 pictures a second instead of 30
- For an SSH server it reconnects, shows [its files](#files-of-an-ssh-server), the system, the processes or the log, updates the packages (`apt`, `dnf`, `pacman`...), restarts or shuts down. The commands are typed in the terminal: you see them, and `sudo` asks you there
- Drag the dock by its handle to the left or right edge, or pin it to keep it open. It stays on the window of the session while you work in another program
- **+** opens a saved server or any other computer without leaving the session
- `Alt+1` to `Alt+9` go to that tile from the keyboard, and connect if it is not open yet. With one tile only, the keys are for the remote computer. The right `Alt` always is

#### Several at once: the split screen

<p align="center">
  <img src="docs/images/split-screen.png" alt="A terminal and a remote desktop side by side in one window"><br>
  <sub>A terminal and a remote desktop share the window. The remote desktop is the test picture of our own server. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

On Windows, up to **four** sessions share the window, remote desktops and terminals together:

- Right-click a tile of the dock, then **Split screen**: it opens beside the session you see, half and half
- Or drag a tile out of the dock onto the window: an edge gives it half, a **corner** a quarter, the middle of a session its place
- Drag the line between two sessions to change their sizes. A double-click makes them equal again
- Drag the title of a session to move it, or drop it on the round **bin** to take it out. It stays connected, in the dock
- They move, minimize and go to full screen together

### Several servers in one file

<p align="center">
  <img src="docs/images/group.png" alt="The window that makes a group" width="480"><br>
  <sub>The window that makes a group. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

**Make a group...** in the Servers tab puts several computers in one `.rrdp` file. Tick them, sort them, and give each a colour and a logo before you save. A double-click on the file shows the list, connects to all of them and fills the dock. A session you closed stays there in grey: a click connects again. Passwords are never in the file.

To change a `.rrdp` file later, right-click it and choose **Configure with RUSTY-RDC** (on Windows 11, under "Show more options"), or open it with **Open...** in the launcher. The Servers tab then shows the servers of the file: add, edit, sort or remove them, or take some from your own. Each change is saved in the file at once. The switch of each card says whether it **starts with the file**: start one, and the others wait in the dock for a click. **Close the file** brings your own servers back. A file with one computer can get others there too.

<p align="center">
  <img src="docs/images/file.png" alt="A file open in the Servers tab" width="420"><br>
  <sub>A file open in the Servers tab. The switches choose what starts with it. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

### Bring your list

<p align="center">
  <img src="docs/images/import.png" alt="The window that shows what an import found" width="560"><br>
  <sub>What an import found, before anything is saved. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

**Import...** in the Servers tab reads the lists of **RDCMan** and **mRemoteNG** (`.rdg`, `confCons.xml`, `.csv`) and as many `.rdp` files as you select. You see every computer before anything is saved. Folders become **tags**: a click on one shows its servers. Add a note, or mark your favourites to keep them first. Passwords are never read: each server asks once.

### Appearance

<p align="center">
  <img src="docs/images/styles.png" alt="The Display tab three times: Mica, HyperGlass and Original"><br>
  <sub>The same tab with Mica, HyperGlass and the Original (Rewind) style. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

**Appearance** in the GitHub tab changes the look at once, without a restart:

| | Original (Rewind) | Original (Windows) | Rusty |
|---|---|---|---|
| Look | That of `mstsc` | That of `mstsc` | The layout you know, larger, with rounded cards |
| Colours | Those of `mstsc` | Those of `mstsc` | The accent colour of your Windows |
| Behind the window | A plain colour | A plain colour | Mica, Mica Alt, acrylic, HyperGlass or a plain colour |
| Icons | Our own | Those of your Windows | Our own |

Original (Rewind) is the default. All follow the light or dark theme of Windows and have the same dock and connection bar.

<p align="center">
  <img src="docs/images/appearance.png" alt="The GitHub tab with Mica, and with the sliders of HyperGlass"><br>
  <sub>The GitHub tab with Mica, and with the sliders of HyperGlass. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

With **Mica**, Mica Alt and acrylic, one slider sets the opacity.

#### HyperGlass

HyperGlass is the engine of [Rusty Files](https://github.com/gelenmedya/rustyfiles) (`rf-glass`): it bends and blurs what lies behind the window, on the graphics card. Choose it in **Material**, then press **Settings...**:

| Slider | What it does |
|---|---|
| Frost | How much the glass blurs what is behind it |
| Tint | How much of the colour of the theme is in the glass |
| Edge refraction | How much the edges bend the picture |
| Color saturation | How strong the colours behind the window stay |
| Surface wash | How opaque the cards on the glass are |

**Reset to defaults** puts them back. Where HyperGlass cannot run, the window gets acrylic and the GitHub tab says so.

#### The look of Rusty Files

<p align="center">
  <img src="docs/images/rusty-files.png" alt="The Servers tab with a dark, a light and a HyperGlass look of Rusty Files"><br>
  <sub>Three looks taken from Rusty Files. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

If Rusty Files is on your computer, a fourth style appears, **Rusty Files**. It takes its theme, accent colour, font, size of the text and material, HyperGlass and its values included, and follows them while both run. It is the default there, unless you chose a style before. As an add-on, RUSTY-RDC also takes its language.

<p align="center">
  <img src="docs/images/icons.png" alt="Our own icons"><br>
  <sub>Our own icons.</sub>
</p>

### Stats for nerds

<table align="right"><tr><td align="center">
  <img src="docs/images/stats-panel.png" alt="The Stats for nerds panel" width="300"><br>
  <sub>The Stats for nerds panel.<br><i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</td></tr></table>

Press `Alt+S` in a remote desktop, or click the signal icon of the connection bar.

- **Ping** to the remote computer: last, lowest, average, highest, jitter
- **Lost packets**, marked in red on the chart
- **TCP throughput**, received and sent, and what was sent again
- **Pictures per second**, and the time to draw them
- **Transport**, delay and bandwidth, duration, reconnections

**Pin a chart** and it stays on the screen when you close the panel: only the curve, no text. While the panel is open, drag it where you want it. Then the mouse goes through it.

**UDP** runs beside TCP. With TCP, a lost packet holds up all that follow; UDP can shorten these hitches. If a session fails with UDP, RUSTY-RDC connects again without it, once. Untick it to do without from the next connection on.

Nothing is measured while the panel is closed and no chart is pinned. A computer that does not answer pings is shown as such, not as "100 % lost".

<br clear="both">

<p align="center">
  <img src="docs/images/stats.png" alt="Three pinned charts, two of them moved, and the panel"><br>
  <sub>Three pinned charts, two of them moved, and the panel. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

### One bar, every monitor

<p align="center">
  <img src="docs/images/connection-bar.png" alt="The connection bar of full screen"><br>
  <sub>The connection bar at the top of a full-screen session. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

The grey bar hangs from the top of the screen, with a curve on each side. Drag it along the edge, or onto another monitor: the session follows. The button beside the pin puts the running session on **all your monitors**, and back to one. Pulled down into a window, the session goes back to one monitor and takes the size of the window.

### Nine languages

<p align="center">
  <img src="docs/images/korean.png" alt="The Servers, Display and GitHub tabs in Korean"><br>
  <sub>The Servers, Display and GitHub tabs in Korean, with made-up data. <i>Windows 11.</i></sub>
</p>

RUSTY-RDC speaks the language of your Windows: **English, French, German, Spanish, Italian, Dutch, Polish, Brazilian Portuguese or Korean**, and English for any other. The GitHub tab changes it at once, without a restart.

French and English use the words of `mstsc`. German, Spanish, Italian, Dutch, Polish and Portuguese were translated with AI and no native speaker has read them yet. Korean comes from [a contributor](https://github.com/SimplementJohn/RUSTY-RDC/pull/75). Corrections are welcome in [`crates/win/languages`](crates/win/languages), one line for each text.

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
- Clipboard (text and files), on a thread of its own so that a slow server never blocks the windows
- Sound, microphone, drives, printers, ports, smart cards, WebAuthn
- Windows key combinations sent to the remote computer (Alt+Tab, the Windows key, Ctrl+Alt+End)

</details>

<details>
<summary><b>Security</b></summary>

- Server certificates are always checked. If one cannot be verified, the Advanced tab decides: warn, refuse or connect
- Passwords are saved only in the Windows Credential Manager or the keyring of the Linux desktop, never in an `.rdp` file, a log or a command line
- The key of an SSH server is checked before anything of yours is sent. A new or changed key is never accepted without you
- The passphrase of a key file never goes to a server, the agent is never forwarded, and a server cannot read or write your clipboard
- Every release is signed, and the program checks it before it updates itself

</details>

<details>
<summary><b>Updates</b></summary>

- Installs its own updates from GitHub, never during a session. The GitHub tab shows how much arrived
- It restarts by itself when nobody uses it, or when you press **Restart**. The dock shows a dot
- The GitHub tab turns updates off

<p align="center">
  <img src="docs/images/github-tab.png" alt="The GitHub tab" width="380"><br>
  <sub>The GitHub tab while an update arrives. <i>RUSTY-RDC 0.19.0, Windows 11.</i></sub>
</p>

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
| `/style:rewind`, `/style:original`, `/style:rusty` | Style for this run |
| `/material:<name>` | Material of the Rusty style for this run: `mica`, `mica-alt`, `acrylic`, `glass` or `solid` |
| `--demo[:<tab>]` | Made-up data, no connection. `--demo:stats` shows the panel, `--demo:terminal` a terminal, `--demo:update` a new version, `--demo:download` one on its way |
| `/edit <file.rdp>` | Open the file in the launcher |
| `/l` | List the monitors |
| `/?` | Help |

</details>

## Build from source

On Windows 10 or 11 you need:

- [rustup](https://rustup.rs/). It installs the Rust version pinned in [rust-toolchain.toml](rust-toolchain.toml) by itself
- [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/) with "Desktop development with C++", which includes the Windows SDK

```sh
git clone https://github.com/SimplementJohn/RUSTY-RDC
cd RUSTY-RDC
cargo run -p app              # the app
cargo run -p app -- --demo    # with made-up data, for screenshots
cargo build -p app --release  # target/release/rusty-rdc.exe
```

On Ubuntu or Debian you need rustup and `xargs sudo apt install -y < packaging/linux/build-packages.txt`. `scripts/test-linux.sh` runs the tests, and `packaging/linux/package.sh` makes the `.deb` and the AppImage.

NASM is not needed on Windows: on x64 the build uses the assembled objects that `aws-lc-sys` ships (`.cargo/config.toml`). Building **on an ARM64 computer** may also need CMake and clang (LLVM).

If the repository is on a network drive, point `CARGO_TARGET_DIR` at a local folder. The build is very slow otherwise.

## How it works

```mermaid
flowchart TD
    app["app: arguments, windows, --demo"]
    subgraph ui["crates/ui"]
        launcher["launcher"]
        dialogs["dialogs"]
        session["session"]
        terminal["terminal"]
        dock["dock"]
        split["split"]
        uikit["ui-kit"]
    end
    engine["engine: one RDP session"]
    ssh["ssh: one SSH session"]
    rdpfile["rdpfile: .rdp files, settings"]
    credentials["credentials"]
    win["win: Win32, X11"]
    ironrdp["IronRDP"]
    host[("Remote computer")]

    app --> ui
    launcher --> uikit
    dialogs --> uikit
    session --> uikit
    terminal --> uikit
    terminal --> ssh
    dock --> uikit
    split --> uikit
    ui --> engine
    ui --> rdpfile
    ui --> win
    app --> credentials
    app --> updater["updater"]
    engine --> rdpfile
    engine --> ironrdp
    ironrdp <-->|"TLS, CredSSP, RDP"| host
    ssh <-->|"SSH"| host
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
| `crates/ui/terminal` | The window of an SSH server |
| `crates/ui/dock` | The dock at the edge of the screen |
| `crates/ui/split` | Several sessions side by side |
| `crates/ui/ui-kit` | Theme and widgets |
| `crates/engine` | One session over IronRDP: configuration, events, certificates, reconnection |
| `crates/ssh` | One SSH session over russh, and the screen of its terminal, with the engine of Alacritty |
| `crates/rdpfile` | Reads and writes `.rdp` and `.rrdp` files, typed settings, saved servers, imports |
| `crates/credentials` | Saved sign-ins in the Windows Credential Manager, or the keyring of Linux |
| `crates/updater` | Finds, checks and installs new versions from GitHub |
| `crates/win` | The languages, and what Win32 or X11 does: keyboard, monitors, icons, registry, file dialogs |
| `crates/test-server` | A local RDP server and a local SSH server, for tests only |

</details>

The reasons behind the main choices are in [docs/decisions](docs/decisions/README.md).

## When something goes wrong

| What you see | What to do |
|---|---|
| A session ends, or connects again and again | Press `Alt+S`, untick **Allow UDP beside TCP**, and connect again. Before 0.10.0 the first sound could end a session: update |
| Every window stands still for some seconds after a copy or a screenshot | Update to 0.10.0 or later |
| "Windows protected your PC" | The program has no Authenticode signature yet. [Verify the download](SECURITY.md#verify-a-download) first |
| A double-click opens a `.rdp` file with `mstsc` | **Open .rdp files...** in the GitHub tab, once installed |
| Anything else | **Logs** in the GitHub tab opens the folder of `rusty-rdc.log`. Read it, then attach it to an [issue](https://github.com/SimplementJohn/RUSTY-RDC/issues): it holds no password, and names and addresses are replaced by `***`. The line `RUSTY-RDC ends` says that the program ended by itself |

## Limitations

- **Passwords saved by `mstsc` cannot be reused.** Windows does not give them to other applications. Enter them once in RUSTY-RDC.
- **Web account sign-in (Entra ID) does not work.** It needs an application registered in Entra. The option is shown and saved, and connecting with it says so.
- SSH has no tunnels yet. Its files cannot be renamed, deleted or dragged out of the panel, and a transfer that stops starts again from the beginning. Servers that only know old methods, such as `ssh-rsa` with SHA-1, are refused. An SSH server cannot be saved as an `.rdp` file: `mstsc` knows no SSH.
- `/shadow` and `/control` are not supported. They answer with a message.
- Mica and acrylic need Windows 11 22H2 or newer. Before that, the windows have a plain colour. HyperGlass was tried on Windows 11 only, and the title bar stays opaque over it.
- UDP and H.264 are on, but no test covers a whole session with them yet: the test server has neither. A session that fails while UDP is on goes on over TCP by itself.
- On Linux there are no smart cards, ports, WebAuthn, H.264, Mica or HyperGlass, and the settings of `mstsc` are not imported. Without a keyring no password is saved. Under Wayland it runs through XWayland.
- On Linux without a graphics card, as in a virtual machine, Ubuntu 22.04 shows black windows: its Mesa has a flaw. Use a newer system there.
- No macOS.
- The `mstsc` icons of the Original (Windows) style are read from your own Windows. If they are not there, RUSTY-RDC draws its own.

## Your data

RUSTY-RDC keeps its settings in `%APPDATA%\RustyRDC` and its sign-ins in the Windows Credential Manager under `RustyRDC/`. On Linux that is `~/.config/rusty-rdc` and the keyring. Saved servers are in its `servers` folder, without their passwords. The keys of the SSH servers you accepted are in `ssh hosts.txt`. A key file stays where it is: only its path is kept. It imports `Documents\Default.rdp` at the first start, and never changes the settings, history or sign-ins of `mstsc`.

"Logs" in the GitHub tab opens the folder of `rusty-rdc.log`: starts, connections, errors, crashes and freezes. It holds no password, and the names of computers and users and the addresses are replaced by `***`. It stays on your computer.

### Network

RUSTY-RDC connects to the computers you ask for, pings the remote desktops once a second while "Stats for nerds" is open or one of its charts is pinned, and connects to `api.github.com` and `github.com` to look for updates while the box in the GitHub tab is ticked, or when you press "Check now". It sends no telemetry.

## Contributing

Issues and pull requests are welcome, in English or in French. Start with [CONTRIBUTING.md](CONTRIBUTING.md), then [GUARDRAILS.md](GUARDRAILS.md): what must match `mstsc`, and the rules for certificates and passwords.

<a href="https://github.com/SimplementJohn/RUSTY-RDC/graphs/contributors"><img src="https://contrib.rocks/image?repo=SimplementJohn/RUSTY-RDC" alt="Contributors"></a>

## License

[MIT](LICENSE). The project workflow, scripts and document structure come from [rusty-teams](https://github.com/danieldaeschle/rusty-teams) by Daniel Däschle, see [NOTICE](NOTICE).
