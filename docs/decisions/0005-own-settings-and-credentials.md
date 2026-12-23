---
status: accepted
date: 2026-12-23
---

# ADR 0005: Own settings folder and own credentials

## Context

`mstsc` keeps its last settings in `Documents\Default.rdp`, its history in the registry and its passwords in the Credential Manager as `TERMSRV/<computer>` domain credentials. Sharing all of that would make the two programs feel like one. But a bug of ours could then break the client people rely on, and Windows does not give the password of a domain credential to an application anyway.

## Decision

- Settings live in `%APPDATA%\RustyRDC`. `Default.rdp` is imported once, at the first start.
- Sign-ins are generic credentials named `RustyRDC/<computer>`.
- The history and the user names of `mstsc` are read, to suggest them. Nothing of `mstsc` is ever written.

## Consequences

- RUSTY-RDC can be tried and removed without any effect on `mstsc`.
- Passwords have to be entered once more, and later changes to the settings of one program do not reach the other.
- A generic credential can be read by any program of the same Windows user. SECURITY.md says so.
