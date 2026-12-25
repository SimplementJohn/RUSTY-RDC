# Changes to ironrdp-dvc 0.11.0

This is the crate from crates.io, with two changes in `src/client.rs`:

- Data that arrives over UDP for an open channel which the server did not list in its Soft-Sync request is taken. Windows does this with the first sound of a session, and the library ended the session. The change comes from https://github.com/Devolutions/IronRDP/pull/2502.
- Data that arrives over UDP for a channel that is not open is dropped. TCP and UDP have no common order, so it can be the last data of a channel that has just been closed.

`crates/engine/tests/tunnel.rs` tests both. Remove this folder and the `[patch.crates-io]` entry once a published version has the first change, and check the second one then.
