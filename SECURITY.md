# Security

## Report a vulnerability

Report it privately: [Security > Report a vulnerability](https://github.com/SimplementJohn/RUSTY-RDC/security/advisories/new).

Do not open a public issue or pull request for it before a fix is released.

| Include | Example |
|---|---|
| Version and Windows version | `0.1.0 on Windows 11 25H2` |
| What an attacker can do | Read a saved password, run a command, pass a false certificate |
| Who can trigger it | A malicious server, someone on the network, a crafted `.rdp` file |
| Steps or proof | `file:line`, a crafted file, a log excerpt |

Leave out real host names, addresses, user names and passwords.

A bug in the protocol itself may belong to [IronRDP](https://github.com/Devolutions/IronRDP/security). If you are not sure, report it here.

## Supported versions

Only the latest release gets security fixes. The project is early and hardly verified against real Windows hosts, see the [README](README.md).

## What to expect

- Certificates of servers and gateways are always validated. The rules are in [GUARDRAILS.md](GUARDRAILS.md#certificates).
- Passwords are stored only in the Windows Credential Manager. Any program that runs under your Windows account can read them there: this is how generic credentials work in Windows. On Linux they are in the keyring of the desktop, with the same limit, and nowhere when there is none.
- A remote computer you share your drives or clipboard with can read them, as with `mstsc`.

## Updates

RUSTY-RDC installs a new version only when its Ed25519 signature is valid for that version, that architecture and those exact bytes. The key is in a GitHub environment that only version tags can use. The public key is in the source. The `.deb` belongs to the system: RUSTY-RDC reports new versions there and installs none. A build made from source updates itself only once you installed it from the GitHub tab, and on Linux only as an AppImage; otherwise it reports new versions and installs none.

## Verify a download

Every release file is built by `.github/workflows/build.yml` from the tagged commit. The release job signs a build provenance attestation for each file and lists all files in `SHA256SUMS`. The `.exe` files have no Authenticode signature yet, so Windows SmartScreen may warn.

Check that a file came from this repository's workflow, unchanged:

```sh
gh attestation verify rusty-rdc-<version>-windows-x64.exe --repo SimplementJohn/RUSTY-RDC
```

Or compare its checksum with the line in `SHA256SUMS`:

```powershell
Get-FileHash rusty-rdc-<version>-windows-x64.exe
```
