//! A small RDP server for the tests, bound to 127.0.0.1, with a made-up account.

use std::net::SocketAddr;

pub const USERNAME: &str = "demo";
pub const PASSWORD: &str = "demo-only";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Connected,
    Key {
        scancode: u8,
        extended: bool,
        pressed: bool,
    },
    MouseMove {
        x: u16,
        y: u16,
    },
    Resize {
        width: u16,
        height: u16,
    },
}

/// Stops when dropped.
pub struct TestServer {
    _private: (),
}

impl TestServer {
    /// Listens on a free port. The picture is a gradient that moves `updates_per_second` times a second.
    pub fn start(_width: u16, _height: u16, _updates_per_second: u32) -> anyhow::Result<Self> {
        todo!()
    }

    pub fn address(&self) -> SocketAddr {
        todo!()
    }

    /// What the server received since the last call.
    pub fn seen(&self) -> Vec<Seen> {
        todo!()
    }

    /// Cuts the TCP connection without a goodbye.
    pub fn drop_connection(&self) {
        todo!()
    }
}
