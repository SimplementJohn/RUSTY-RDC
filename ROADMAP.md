# Roadmap

What we are building, in order. No dates.

## 0.1: a client you can use every day

Released as an early version. The open boxes are written and wait for a check against a real Windows host.

- [x] Launcher with its tabs, `.rdp` files, history
- [ ] Sessions: sign-in, certificates, resize, full screen, several monitors, keyboard
- [ ] Clipboard, sound, microphone, drives, printers, ports, smart cards, WebAuthn
- [ ] Remote Desktop gateway, automatic reconnection
- [x] Command line of `mstsc`
- [ ] **Verified against real Windows hosts.** Version 0.1.0 is an early version released before that, and says so

## 0.2: faster, and easier to look into

- [x] Three styles, with icons of our own
- [x] Stats for nerds: ping, lost packets, throughput, pictures per second
- [x] The connection bar goes to another monitor, one button for all monitors
- [ ] UDP and H.264, checked against a real Windows host

## 0.3: at home in Windows

- [x] Installs itself for the current user, with an icon for saved connections

## 0.4: your servers, one click away

- [x] Saved servers with a name, a colour, a logo and their own sign-in
- [x] A new version is proposed in the main window

## 0.5: several sessions at once

- [x] One program for every session
- [x] A dock at the edge of the screen to go from one to another

## 0.6: several servers in one file

- [x] Groups of servers in a `.rrdp` file, with their colours and logos

## Later

- A glass material for the Rusty style
- Web account sign-in (Entra ID). It needs a registered application
- `/shadow` and `/control`
- A signed `.exe`

## Out of scope

| Feature | Why |
|---|---|
| Linux and macOS | The goal is a clone of a Windows program, and much of it is Win32. Other good clients exist there. |
| Remote Desktop server | This is a client. |
| Folders of servers, lists shared on a network | Cards with a search field and `.rrdp` groups are enough for one person. |
| Reading the passwords `mstsc` saved | Windows protects them from other applications on purpose. |
