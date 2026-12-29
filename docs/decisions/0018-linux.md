---
status: accepted
date: 2026-12-24
---

# ADR 0018: Linux, as a .deb and an AppImage

## Context

The program was for Windows only, and the roadmap said so. Users asked for it on Ubuntu and on the Steam Deck. The RDP part (IronRDP) and the interface (GPUI) run on Linux already. What was missing is what `crates/win` does with Win32.

## Decision

- **One program, one source.** `crates/win` keeps its name and its functions. Each has a second body in `src/linux`. Other crates have a file for each system only where the systems differ: saved passwords, folders, devices, measures, native dialogs.
- **X11, also under Wayland** through XWayland. Wayland does not let a program place its windows, keep the dock at an edge of the screen, or take Alt+Tab for the session.
- **Passwords go to the keyring of the desktop** (Secret Service: GNOME Keyring, KWallet, KeePassXC). Without one they are not saved. Nothing falls back to a file. A closed keyring is opened in the background, so the windows do not wait for the user. A keyring that does not answer at all can hold them for four seconds, then it is left alone for a minute. In the game mode of Steam nobody would see that question, so it is not asked.
- **No Windows icons, no Windows fonts.** Selawik, which has the widths of Segoe UI, and a small font made of Lucide icons are in the Linux program.
- **Two files.** The `.deb` is for Debian and Ubuntu, and the system owns it: the program tells about new versions and does not install them. The AppImage is for every other system. It needs no administrator, so it suits the read-only system of the Steam Deck, and it updates itself with the same signature as on Windows.
- Both are built on Ubuntu 22.04, the oldest system we support.

## Consequences

- Every change is compiled, checked and tested on both systems.
- Not there on Linux: smart cards, ports, WebAuthn, H.264, a material behind the windows, and the import of the settings of `mstsc`.
- Kerberos works only with the servers named in `/etc/krb5.conf`: the DNS code that would find them has known flaws and stays off. Otherwise the sign-in uses NTLM.
- GPUI draws with Vulkan. On a computer without a graphics card, Mesa 23.2 (Ubuntu 22.04) shows black windows: it has a flaw with windows that can be transparent.
- No macOS.
