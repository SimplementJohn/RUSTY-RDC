# Changes to zbus 5.19.0

This is the crate from crates.io, without its examples, benchmarks and tests, and with the repair of [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724). One message with an unknown header field, or an unknown flag, ended the connection to D-Bus: no more file dialogs, keyring or accessibility on Linux. Version 6.9.0 has the repair, version 5 does not, and GPUI, accesskit and atspi need version 5.

- `src/message/field_code.rs` and `src/message/fields.rs`: a field with an unknown code is left out. The code 0 is still an error.
- `src/message/skip.rs`, new: passes over the value of such a field without reading it as a value. A file descriptor in it would be an error otherwise.
- `src/message/header.rs`: unknown flags are left out.

The idea comes from https://github.com/z-galaxy/zbus/pull/2251. The code is our own, as version 6 reads messages in another way.

`crates/win/tests/dbus.rs` tests it. Remove this folder and the `[patch.crates-io]` entry once `cargo tree --target x86_64-unknown-linux-gnu -i zbus@5.19.0` finds nothing, or a version 5 has the repair.
