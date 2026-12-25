---
status: accepted
date: 2026-12-24
---

# ADR 0008: Measuring the connection, and UDP

## Context

Users want to see how good their connection is, and `mstsc` uses UDP beside TCP. `ironrdp-client` can use UDP, but gives no counters of its sockets.

## Decision

- UDP is offered on direct connections, with the same certificate check as TCP. The library goes on over TCP where it fails. The user can turn it off in the panel, for the next connection.
- A session that fails with a protocol error while UDP is on is connected to again, once, without it. The session still runs on the server, so the user only sees "reconnecting".
- We use a changed copy of `ironrdp-dvc`, in `vendor/`: the published one ends the session at the first sound that Windows sends over UDP. Its `CHANGES-RUSTY-RDC.md` says when to remove it.
- The ping uses the ICMP functions of Windows, which need no administrator rights. It runs once a second, only while the panel is open or a chart is pinned (ADR 0016), and only to the computer the user asked for.
- The traffic comes from `SIO_TCP_INFO`. We find the socket among the handles of our own process, by the address it is connected to.
- A computer that never answered is "does not answer pings". A packet counts as lost only after a first answer.
- A missing value says "not available". We never estimate one.

## Consequences

- Behind a gateway there is no ping and no UDP, only the TCP delay to the gateway.
- Two sessions to the same address in one process could be mixed up. The program has one session per process.
- "TCP + UDP" means that the UDP socket is connected. It does not say how much goes through it.
