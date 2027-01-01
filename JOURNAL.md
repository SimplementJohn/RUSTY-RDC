# Journal

Where RUSTY-RDC stands, day by day. The newest first. The rules for keeping it are in `CLAUDE.md`.

## Where things stand

- **Published version**: 0.21.0.
- **RUSTY-RDC is in the list of Rusty Files** since 2026-12-27, version 0.19.0, "experimental": [#6870](https://github.com/gelenmedya/rustyfiles/pull/6870).
- **Waiting for us**: the request for 0.21.0, [#8766](https://github.com/gelenmedya/rustyfiles/pull/8766), is read and found fine. Before the merge, its maintainer wants the VirusTotal link of the x64 zip. Followed in #85.
- **Updates there**: `rusty-files.yml` prepares the request after each version and opens an issue here. The zip goes to VirusTotal by itself once its key is set. John ticks what was tried and sends it. Do not delete the fork `SimplementJohn/rustyfiles`.
- **Next, in order** (details in `ROADMAP.md`):
  1. [ ] Try it with real Windows servers: sign-in, certificates, resize, clipboard, sound, drives, printers, gateway, UDP, H.264
  2. [ ] Try it on Windows 10, an ARM PC, a PC without a graphics card
  3. [ ] Answer the first reports and repair
  4. [ ] First update accepted through `rusty-files.yml`: the workflow ran for 0.20.0 and 0.21.0, the merge of #8766 is missing
  5. [ ] Step 0.9: which servers answer, Wake-on-LAN, quick search
- **Good to know**: few things were tried with real Windows servers. See "Status: early" in the README.

## 2027-01-01

- The project is in English only: issues, pull requests, comments, documents and this journal, which was translated. The rule is in `AGENTS.md`. The program itself keeps its nine languages.
- The issues that `rusty-files.yml` opens are in English too.
- Open issues sorted: #80 (send 0.20.0) closed, 0.21.0 replaces it. #85 (send 0.21.0) stays open until the VirusTotal link is posted.
- Report of a user on Linux, repaired: after opening a server from the Servers tab, the main window came back over the session. The closing "Connecting to" dialog gave the focus back to the main window, and on Linux that also showed it again. Windows does not do that.
  - Tried in the real program with the SSH test server (Openbox, virtual screen): 3 times out of 3 in front before, 3 out of 3 hidden after. Cancelling a dialog still gives the focus back to the main window.
  - Not tried: a Remote Desktop session, which takes the same path, and other window managers (GNOME, KDE).

- `rusty-files.yml` sends the x64 zip to VirusTotal and puts the result in the request. It needs the secret `VIRUSTOTAL_API_KEY` in the environment `rusty-files`; without it, the issue asks for the upload by hand, as before. The script has tests; the scan itself has not run yet.

## 2026-12-31

- First reports of a user, repaired:
  - The dock followed the window of a session with a delay. Measured in the real program, with the test server: a whole move behind at each step (8 px out of 8). Now 0: the window takes the dock along in the same call to Windows.
  - The same move on Linux (Openbox, virtual screen): 4.7 ms behind before, 0.45 ms after.
  - Middle click in an SSH terminal: pastes the text selected last, otherwise the clipboard. On Linux, it is the selection of the system.
  - The dots of the "···" button of the cards are in the middle.
- Two new D-Bus vulnerabilities on Linux (RUSTSEC-2026-0740 and 0741): `zbus` and `zvariant` updated. Version 5.19.2 of `zbus` also repairs the one of the 27th: the copy in `vendor/zbus` is removed, its test stays.
- Version 0.21.0: these repairs (#82, #84). Next, send the request prepared by `rusty-files.yml`; the one for 0.20.0 (#80) had not been sent yet.
- Not tried: a real SSH server, the middle click on a Linux screen, and going from one screen to another with a different scale during the move.

## 2026-12-29

- First contribution from outside: the interface in Korean, [#75](https://github.com/SimplementJohn/RUSTY-RDC/pull/75), merged. Nine languages.
- Tried on Windows 11 with `--demo`: the seven tabs of the main window show well. The "Save As" button went over two lines: it now widens with its text.
- Not tried in Korean yet: the other windows, and Linux on a screen (the automatic tests pass there).
- Roadmap merged (#74). The action that publishes the versions goes to 3.1.0 (#1).
- HyperGlass sometimes fully transparent: repaired. The window let everything through before the first picture of the glass. Measured on Windows 11, where the capture of Windows fails and where the glass starts more slowly: the acrylic now holds the place. A lost glass is tried again after 5 s, 30 s and 2 min, and the log of the program says why it stopped.
- Also repaired, without having seen it on screen: the material follows Windows when it goes from light to dark.
- Not found: why the glass stopped once, 12 s after a start. The reason will be in the log of the program next time.
- Version 0.20.0: Korean and the repair of HyperGlass (#79). Next, send the request prepared by `rusty-files.yml`.

## 2026-12-27

- Rules of the Rusty Files list read, gaps found, add-on mode written: the look of Rusty Files followed live (HyperGlass included), no update or installation by the program itself, `--uninstall` without side effects. See `docs/decisions/0024`.
- `vendor/gpui_renderer_d3d11`: a copy of the renderer of GPUI, one line changed, to make room for HyperGlass.
- Tried on Windows 11, in a fake add-on folder: dark, light and black themes, HyperGlass, Mica, text at 125%, language, all changed while the program runs; `--uninstall`. All tests pass.
- Not tried yet: Windows 10, an ARM PC.
- Public repository checked before publishing (files, history, pictures, PRs, versions): no personal data found.
- Version 0.18.0 published: the first with the zips of the add-on.
- In a test copy of Rusty Files, with a local list: the page shows, Install and Remove work. A RUSTY-RDC installed beside it is not touched.
- Rusty style closer to Rusty Files: the Appearance card has one line per setting, the lists and sliders have the same shape. The Original styles do not change. Published in version 0.18.1.
- Update from 0.18.0 to 0.18.1 from the test copy of Rusty Files: works.
- HyperGlass in the Rusty style for everyone, with the five settings of Rusty Files. A RUSTY-RDC installed beside Rusty Files can take its look, by default if no style was chosen. See `docs/decisions/0025`.
- README redone in English, all pictures taken again (Rusty style with Mica, HyperGlass, Original).
- Not tried yet: the look of Rusty Files in a normally installed RUSTY-RDC (only an automatic test).
- Vulnerability of `zbus` 5 on Linux (RUSTSEC-2026-0724): a crafted message cut the connection to D-Bus. No repaired version 5, so a repaired copy in `vendor/zbus`, with an end-to-end test. To remove when GPUI goes to a repaired version.
- Version 0.19.0 published. The update to it and "Open" tried in the test copy of Rusty Files: it works.
- Request to be added sent to Rusty Files: [#6870](https://github.com/gelenmedya/rustyfiles/pull/6870).
- First answer: interested, will read the code of 0.19.0. Asks for a VirusTotal result of the x64 zip, and "rustyfiles" in lowercase in our texts. Both are done and sent: 0 alerts out of 54.
- A Rusty Files window with a local list looks like the real one: RUSTY-RDC was visible in it, then no longer. It was never in the official list before the request.
- Updates at Rusty Files prepared by CI: after each version, `rusty-files.yml` checks the zips, changes our entry on our fork and opens an issue here with the request already filled in. John ticks what was tried and sends it. Script tried with the real files of 0.19.0; the whole workflow, not yet: it needs a version newer than 0.19.0. Its key, `RUSTY_FILES_FORK_KEY`, is in place: it writes only to the fork, and only `main` can use it.
- Request [#6870](https://github.com/gelenmedya/rustyfiles/pull/6870) accepted at 18:11. The sensitive parts of the code were read there (passwords, network, certificates, SSH, updates), not all of it, and no connection was tried.
- Roadmap updated: a "Now" part says what to do first.
- This journal starts.

## 2026-12-26

- Versions 0.13.0 to 0.17.1: up to four sessions side by side, file transfer over SSH, Original (Rewind) style by default, menu of the SSH servers, connection bar of the terminals.
- Decision: propose RUSTY-RDC to Rusty Files.

## 2026-12-25

- Versions 0.9.0 to 0.12.1: SSH servers in a terminal, one window for all sessions, `.rrdp` files that can be changed. The cuts at the first sound are repaired.

## 2026-12-24

- Versions 0.1.0 to 0.8.0: first published versions, saved servers, dock, groups, imports, eight languages, Linux and Steam Deck.

## 2026-12-23

- Start of the project: interface, engine, update, organisation of the repository.
