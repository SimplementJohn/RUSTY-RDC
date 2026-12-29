# Roadmap

What we are building, in order. No dates.

The numbers below name steps, not releases: the program is at 0.19 and some boxes of earlier steps are still open.

## Now

| | What | Why it comes first |
|---|---|---|
| 1 | **Check it against real Windows hosts**: sign-in, certificates, resize, clipboard, sound, drives, printers, gateway, UDP, H.264 | People install it from Rusty Files now. Most of this was only tried with our test server |
| 2 | **Try it where it never ran**: Windows 10, an ARM64 PC, a PC without a graphics card | The same |
| 3 | **Answer the first reports**, and repair what breaks | Trust in a program that handles passwords |
| 4 | **The first update through Rusty Files**, prepared by `rusty-files.yml` | The workflow has not run as a whole yet |
| 5 | [Which servers answer](#09-which-servers-answer) | The next new feature |

## 0.1: a client you can use every day

Released as an early version. The open boxes are written and wait for a check against a real Windows host.

- [x] Launcher with its tabs, `.rdp` files, history
- [ ] Sessions: sign-in, certificates, resize, full screen, several monitors, keyboard
- [ ] Clipboard, sound, microphone, drives, printers, ports, smart cards, WebAuthn
- [ ] Remote Desktop gateway, automatic reconnection
- [x] Command line of `mstsc`
- [ ] **Verified against real Windows hosts.** Version 0.1.0 is an early version released before that, and says so

## 0.2: faster, and easier to look into

- [x] Two styles, with icons of our own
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

## 0.7: finding and importing

- [x] Import from RDCMan, mRemoteNG and `.rdp` files
- [x] Tags, notes and favourites
- [x] A right-click on a `.rrdp` file configures it
- [x] A server saved as a file keeps its look, or stays readable by `mstsc`
- [x] Charts of the stats that stay on the screen
- [x] Restart, shut down, lock and 60 fps from the dock

## 0.8: in your language

- [x] Eight languages, following Windows or chosen in the GitHub tab
- [x] A progress bar for updates
- [x] "Save As" proposes one file with every server

## 0.9: which servers answer

- [ ] A dot on each server, and "Connect as soon as it answers"
- [ ] Wake-on-LAN
- [ ] Choosing the monitors of a session
- [ ] A quick search from anywhere, with the keyboard
- [ ] One account for several servers
- [ ] Your own tools in the menu of a server

## 0.11: SSH servers too

- [x] SSH servers in the list, the dock and the `.rrdp` files, each in a terminal window
- [x] Password, key file or SSH agent
- [x] One window for every session, with the dock in it
- [x] Up to four sessions side by side in it, on Windows
- [ ] The same on Linux
- [x] File transfer (SFTP) in the same connection
- [ ] Tunnels

## 0.12: tools for a session

- [ ] Reconnect, restart the clipboard, type a text, take a picture
- [ ] A history of connections, and the sessions of last time

## 1.0: lists to share

- [x] An add-on for Rusty Files, with its look
- [x] HyperGlass for the Rusty style
- [x] In the add-on list of Rusty Files, as experimental
- [x] A request for each new version, prepared by our workflow
- [ ] No longer marked as experimental there
- [ ] A list on a network share, read only
- [ ] Remembering a file you trust

## Later

- Web account sign-in (Entra ID). It needs a registered application
- `/shadow` and `/control`
- A signed `.exe`

## Out of scope

| Feature | Why |
|---|---|
| macOS | Much of the program talks to the system. Microsoft has a client of its own there. |
| Remote Desktop server | This is a client. |
| Folders of servers | Tags do the same, and a server can have several. |
| VNC and other protocols | One program that does Remote Desktop and SSH well. |
| Reading the passwords `mstsc` saved | Windows protects them from other applications on purpose. |
