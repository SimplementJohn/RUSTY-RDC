# Decisions

Short notes for choices that are easy to argue about again. `ROADMAP.md` says what we build. `GUARDRAILS.md` says where we must match `mstsc`. A decision record says why we took one reasonable path over another.

Write one when a future contributor would otherwise have to guess. Skip it for a bug fix, a refactoring, or anything `GUARDRAILS.md` already settles.

## How to add one

1. Copy `0000-template.md` to `NNNN-short-title.md`, with the next free number.
2. Fill in `status` and `date`. The status starts as `proposed` and becomes `accepted` when the pull request is merged.
3. If a later decision replaces it, set the old one to `superseded` and fill in `superseded-by`. Do not rewrite it.

## Records

| | Decision |
|---|---|
| [0001](0001-gpui-instead-of-win32-controls.md) | The interface uses GPUI instead of Win32 controls |
| [0002](0002-ironrdp-instead-of-mstscax.md) | The protocol is IronRDP, not mstscax |
| [0003](0003-tls-uses-rustls.md) | TLS uses rustls, because the certificate question needs it |
| [0004](0004-icons-come-from-the-local-mstsc.md) | Icons are read from the local mstsc |
| [0005](0005-own-settings-and-credentials.md) | Own settings folder and own credentials |
| [0006](0006-dark-theme-and-github-tab.md) | A dark theme, a GitHub tab and automatic updates |
| [0007](0007-rusty-style.md) | Three styles |
| [0008](0008-stats-and-udp.md) | Measuring the connection, and UDP |
| [0009](0009-installs-itself.md) | The program installs itself, and `.rrdp` files |
| [0010](0010-saved-servers.md) | Saved servers |
| [0011](0011-one-program-and-a-dock.md) | One program for every session, and a dock |
| [0012](0012-groups-in-one-file.md) | Several computers in one `.rrdp` file |
| [0013](0013-lists-of-other-programs.md) | Importing the lists of other programs |
| [0014](0014-actions-on-the-remote-computer.md) | Actions on the remote computer |
| [0015](0015-two-kinds-of-files.md) | Two kinds of files, and the user chooses |
| [0016](0016-pinned-charts.md) | Charts that stay on the screen |
| [0017](0017-languages.md) | More languages than two |
| [0018](0018-linux.md) | Linux, as a .deb and an AppImage |
| [0019](0019-the-clipboard-has-its-own-thread.md) | The clipboard has its own thread |
| [0020](0020-ssh.md) | SSH servers, beside the remote desktops |
| [0021](0021-one-window-for-every-session.md) | One window for every session, with the dock in it |
| [0022](0022-split-screen.md) | Several sessions side by side in one window |
| [0023](0023-files-over-ssh.md) | The files of an SSH server |
| [0024](0024-add-on-of-rusty-files.md) | An add-on of Rusty Files |
| [0025](0025-hyperglass-and-the-look-of-rusty-files.md) | HyperGlass for everybody, and the look of Rusty Files beside it |
