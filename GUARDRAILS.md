# Guardrails: where RUSTY-RDC matches mstsc and where it may differ

Rules for every change, by people and by agents. If a rule here and a habit elsewhere disagree, this file wins.

"mstsc" is Remote Desktop Connection as shipped with Windows 11.

## Must match mstsc

| Area | Rule |
|---|---|
| Look | In both original styles: same windows, sizes, elements, order and spacing. Measure on a real `mstsc` window, at 100 % and 150 % scaling. |
| Texts | The words of `mstsc`, in every language. Own messages keep the same tone. |
| Behaviour | Defaults, Tab order, access keys, shortcuts, what each option enables or disables. |
| `.rdp` files | Same keys, types and meaning. A file saved here opens in `mstsc`. Keys we do not know survive a save. |
| Command line | Same options and meaning. An option we do not support says so. |
| Session | Full screen, connection bar and key combinations work as in `mstsc`. |

## May differ

| Area | Allowed |
|---|---|
| Dark theme | Follows Windows, live. Same layout as the light one. Colours come from `crates/ui/ui-kit/src/theme.rs`, never from a view. |
| GitHub tab | Version, project links and updates. See `docs/decisions/0006`. |
| Saved servers | The first tab. Colours and logos are ours, the settings are an `.rdp` file. They are in a list with a scroll bar, that of Windows in the original style. The main window opens on General all the same, in every style. See `docs/decisions/0010`. |
| Files | A saved server goes to a `.rrdp` file with its look, or to an `.rdp` file that `mstsc` reads. The user chooses, and sees what each keeps. Several computers never go to an `.rdp` file. See `docs/decisions/0015`. |
| SSH servers | A saved server can be a terminal instead of a remote desktop. RDP is the default everywhere, and nothing about SSH shows until the user chooses it. See `docs/decisions/0020`. |
| Groups | Several computers in one `.rrdp` file. The question before connecting names every one of them. See `docs/decisions/0012`. |
| Import | From the lists of other programs, after a window that shows every computer. No password is read, and nothing more of this computer is shared. See `docs/decisions/0013`. |
| Strip | Above the banner, one at a time, always with a way to close it: a new version, or a computer worth saving. |
| Several sessions | One program holds them all. By default they share one window, and a button of the dock separates them. The dock is in that window, or at the edge of the main monitor when the user prefers. It leads from one session to another, hides by itself, never takes the keyboard and moves only when Windows allows animations. It is dark with an orange wave in every style, also the original one. `Alt+1` to `Alt+9` do the same, with the left Alt key. On Windows, up to four sessions share the window side by side: taking one out never disconnects it, and closing them all asks first. See `docs/decisions/0011`, `0021` and `0022`. |
| Remote actions | In the menu of a session in the dock, through the keyboard of the session, or typed in its terminal for SSH. What disturbs others asks first. See `docs/decisions/0014`. |
| Rewind style | The default, "Original (Rewind)": the look of `mstsc` with our icons. |
| Rusty style | Its own look; the GitHub tab chooses the style and the material, HyperGlass included. Where Rusty Files is installed, the style can follow its look. Same windows, texts, order and behaviour. See `docs/decisions/0025`. |
| Add-on of Rusty Files | Installed by Rusty Files, it has the look and the language of Rusty Files, and no updates of its own. See `docs/decisions/0024`. |
| Stats for nerds | Alt+S with the left Alt key, or the signal icon. The ping goes only to the computer the user connects to, and only while the panel is open or a chart is pinned. What cannot be measured says so. See `docs/decisions/0008` and `0016`. |
| Installing | From the GitHub tab, for the current user only. `.rrdp` files are ours, with the content of an `.rdp` file or a group. For `.rdp` files we are only offered to the user: never take them from `mstsc`. See `docs/decisions/0009`. |
| Connection bar | It can be dragged to another monitor, and has a button for all monitors. Dragged down, or with a double-click, it makes the session a window, as the title bar of a maximized window does. A window leaves the other monitors and has a desktop of its own size. It hangs from the edge of the screen with a wave on each side, in the same grey in every style, also the original one: the user wants it so. A terminal that is maximized goes to full screen too, and has the same bar, on a line of its own while it is pinned. |
| Logo | Ours, in the title bar, the taskbar and the banner. |
| Icons | Our own in the Rewind and Rusty styles. The "Original (Windows)" style reads those of the local `mstsc`, with a plain drawing where there is none. |
| Bugs of mstsc | A bug that only affects the local window may be fixed. |
| Speed | Faster, less memory. |
| Languages | That of Windows if we have it, else English. The GitHub tab changes it. See `docs/decisions/0017`. |
| Settings | Stored in our own folder, see below. |
| Security | Stricter than `mstsc`, never weaker. |

## Certificates

1. Every TLS connection, to a server or a gateway, validates the certificate chain and the name. IronRDP does not do this by default: the engine turns it on.
2. When validation fails, the choice of the Advanced tab applies: warn, refuse or connect. The default is to warn.
3. A warning shows the name, the issuer, the fingerprint and the reason. Closing the window means no.
4. "Do not ask again" remembers that exact certificate for that computer. Another certificate asks again.
5. Without an answer from the user or the settings, the connection fails. There is no silent fallback to an unchecked connection.

## Keys of SSH servers

1. The first connection shows the kind of the key and its SHA-256 fingerprint, and the user decides. Closing the window means no.
2. Another key than the known one is a warning, with "No" as the default. It is never replaced without an answer.
3. A known key belongs to one computer and one port. It is not stored among the certificates. When the known keys cannot be read, the connection fails.
4. What a terminal shows is never logged. The server can neither read nor write the clipboard, and gets no access to the SSH agent.
5. The keys the user has already are tried before a password is asked for, at most five, and only once the key of the server is accepted. Which ones is never logged, and a passphrase is not saved.
6. The names of the files of a server are its own words: they never choose a folder of this computer, nor replace a file there. Nothing is replaced on the server without a yes. See `docs/decisions/0023`.

## Credentials

1. A password is stored in the Windows Credential Manager only, on Linux in the keyring of the desktop only, and only with a box the user can see and untick. It starts ticked in the window of a saved server, which is there to save.
2. Never put a password in an `.rdp` file, a setting, a log, an error or panic message, a `Debug` output or a command-line argument.
3. In memory, a password lives in a `Zeroizing<String>` and no longer than needed.
4. A password goes only to the computer it was saved for. When the address, the user or the protocol of a saved server changes, its password is deleted. The passphrase of a private key goes to no computer at all, and is deleted when the key file changes. A private key is never copied, and its path never goes to a `.rrdp` file.
5. Our entries are named `RustyRDC/<computer>`, `RustyRDC/gateway/<computer>`, `RustyRDC/saved/<id>` and `RustyRDC/key/<id>`. The `TERMSRV/<computer>` entries of `mstsc` are never changed or deleted. We read only their user name.

## Never

- Write to the settings, registry keys, sign-ins or `Default.rdp` of `mstsc`.
- Add an icon, picture or other file from Windows to the repository.
- Add a control that does nothing. A feature we do not have yet says so when it is used.
- Send telemetry, or connect to anything but what the user asked for and the update check they can turn off.
- Block the thread of the windows, above all while a system dialog is open: both wait for each other.
- Write a name or an address to the log around `log_file`: it hides them, and leaves libraries out.
- Put real data in code, tests, logs or screenshots: no host name, address, user name or real `.rdp` file. Use `--demo`, `*.example` names and the addresses `192.0.2.x`.

## Testing

- Automated tests connect to `127.0.0.1` only, to `crates/test-server`.
- Testing against a real computer needs the permission of its owner.
- A test that writes to the Credential Manager or the registry uses made-up names and removes what it created, also when it fails.
