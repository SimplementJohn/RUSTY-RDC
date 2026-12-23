---
status: accepted
date: 2026-12-23
---

# ADR 0002: The protocol is IronRDP, not mstscax

## Context

Windows ships its RDP client as an ActiveX control, `mstscax.dll`. Hosting it would give complete compatibility at once, but the result would be a new frame around Microsoft's client: closed code, COM hosting, its own window inside ours, and nothing to improve. IronRDP is an open RDP implementation in Rust, under MIT or Apache-2.0.

## Decision

Sessions run on the `ironrdp-client` crate. Only `crates/engine` knows it, and its public API contains no IronRDP type.

## Consequences

- The whole client is open code that can be read, tested and fixed.
- What IronRDP cannot do, we cannot do, until it is added there.
- Compatibility with real hosts has to be proven by tests, it does not come for free. The README says what is not verified.
- The versions are pinned exactly, because the API still changes often.
