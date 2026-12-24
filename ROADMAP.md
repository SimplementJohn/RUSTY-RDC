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
| Managing many connections (tabs, folders, groups) | `mstsc` does not have it. |
| Reading the passwords `mstsc` saved | Windows protects them from other applications on purpose. |
