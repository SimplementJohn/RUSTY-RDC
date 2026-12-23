---
status: accepted
date: 2026-12-23
---

# ADR 0003: TLS uses rustls, because the certificate question needs it

## Context

Most computers show a self-signed certificate for Remote Desktop. `mstsc` then shows the certificate and asks. To do the same, the client must decide during the TLS handshake, before any credential is sent.

`ironrdp-tls` offers two backends. `native-tls` uses Schannel, the TLS of Windows, and builds without extra tools, but refuses the callback for that decision: it can only validate strictly or accept everything. `rustls` offers the callback, and brings `aws-lc-rs`, which has C and assembly code.

## Decision

We use the `rustls` backend. Certificates are validated strictly. When that fails, the callback applies the choice of the Advanced tab and shows the certificate if the user has to decide.

`AWS_LC_SYS_PREBUILT_NASM=1` in `.cargo/config.toml` makes the x64 build use the assembled objects shipped with the crate, so nobody has to install NASM.

## Consequences

- The certificate window can work as in `mstsc`, and nothing is sent to a server before the answer.
- Policies of the computer that configure Schannel (protocol versions, ciphers) do not apply to us.
- An ARM64 build may need clang and CMake. The runner image of GitHub has both.
