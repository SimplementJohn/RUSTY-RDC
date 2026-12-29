---
status: accepted
date: 2026-12-23
---

# ADR 0006: A dark theme, a GitHub tab and automatic updates

## Context

`mstsc` has a light theme only, no version page and is updated by Windows. RUSTY-RDC is a single program people download.

## Decision

- The app follows the light or dark app theme of Windows, live. The light theme stays that of `mstsc`. The dark one keeps the same layout, on dark greys with the orange of the logo.
- A sixth tab, GitHub, shows the version, the links of the project and the updates.
- Updates come from the latest full GitHub release. The app downloads one in the background, installs it only with a valid Ed25519 signature over version, architecture and content, and never interrupts a session to restart.
- When nobody has touched the mouse or the keyboard for 15 seconds, and nothing is open but the main window with its saved settings, the app restarts by itself, once for each version. Otherwise the main window proposes it.
- The user can turn automatic updates off.

## Consequences

- The app contacts `api.github.com` when automatic updates are on. GitHub sees the IP address and the version, nothing else is sent.
- Losing the signing key means that installed versions cannot update themselves any more. Leaking it lets whoever can also publish a release here replace the program.
- The public key is in the source, so a local build updates itself too once it is installed from the GitHub tab. One that is not installed only reports new versions: it must not replace what the compiler wrote.
