---
status: accepted
date: 2026-12-24
---

# ADR 0013: Importing the lists of other programs

## Context

People come with a list: RDCMan, mRemoteNG, or a folder of `.rdp` files. Typing it again is what keeps them from changing. The saved servers also had no way to be sorted once there are many.

## Decision

- "Import..." reads `.rdg` files, `confCons.xml`, the CSV export of mRemoteNG, `.rdp` and `.rrdp` files, several at once. The window shows every computer before anything is saved. Those that are saved already, same address and same user, are not ticked.
- Name, address, port, user name, gateway and comment are taken, with what they inherit from their folder. Each folder becomes a tag.
- Passwords are never read, not even to be decrypted. A `confCons.xml` that is encrypted as a whole is refused, with the way out.
- A card connects without the question asked for a file. So an import never turns on drives, ports or the microphone, and never turns off the certificate warning, whatever the file says.
- The XML parser is `roxmltree`: it refuses document types, so a file can neither read another one nor grow in memory. Files are limited to 32 MB, lists to 2000 computers, folders to 32 levels. No error message quotes the file.
- Tags, a note and a mark for favourites are keys of ours in the file of the server. Notes and favourites do not go into a `.rrdp` group, which is made to be given away. Tags do.

## Consequences

- Tags take the place of folders. A server can have several.
- SSH, VNC and other entries are counted and left out.
- An imported server asks for its password at the first connection.
