//! What the system knows about the way to the server: its answer to a ping, and our own sockets to it. No administrator
//! rights are needed.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd, RawFd};
use std::time::{Duration, Instant};

const DATA: [u8; 16] = *b"RUSTY-RDC  stats";

/// Pings one address after the other, from a thread that may wait.
pub(crate) struct Pinger(());

impl Pinger {
    /// Fails where the system keeps pings for the administrator (`net.ipv4.ping_group_range`).
    pub(crate) fn new() -> io::Result<Self> {
        socket(libc::AF_INET, libc::IPPROTO_ICMP).map(|_| Self(()))
    }

    /// `None`: no answer in time, or a router says that it cannot be reached.
    pub(crate) fn ping(&self, address: SocketAddr, timeout: Duration) -> Option<Duration> {
        // The numbers of a question and of its answer.
        let (family, protocol, asks, answers) = match address {
            SocketAddr::V4(_) => (libc::AF_INET, libc::IPPROTO_ICMP, 8, 0),
            SocketAddr::V6(_) => (libc::AF_INET6, libc::IPPROTO_ICMPV6, 128, 129),
        };
        let socket = socket(family, protocol).ok()?;
        // A new socket for each: the system only gives it the answers to its own questions. It also fills in the
        // checksum and the identifier.
        let mut packet = [0; 8 + DATA.len()];
        packet[0] = asks;
        packet[8..].copy_from_slice(&DATA);
        let start = Instant::now();
        send(&socket, &packet, address).ok()?;
        loop {
            let left = timeout.checked_sub(start.elapsed())?;
            if !wait(&socket, left) {
                return None;
            }
            let mut answer = [0u8; 256];
            // SAFETY: the buffer has the length given.
            let length = unsafe { libc::recv(socket.as_raw_fd(), answer.as_mut_ptr().cast(), answer.len(), 0) };
            let answer = answer.get(..usize::try_from(length).ok()?)?;
            if answer.first() == Some(&answers) && answer.get(8..) == Some(&DATA[..]) {
                return Some(start.elapsed());
            }
        }
    }
}

fn socket(family: i32, protocol: i32) -> io::Result<OwnedFd> {
    // SAFETY: plain call. On success the number is ours alone.
    unsafe {
        let socket = libc::socket(family, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, protocol);
        if socket < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedFd::from_raw_fd(socket))
    }
}

fn send(socket: &OwnedFd, packet: &[u8], address: SocketAddr) -> io::Result<()> {
    let sent = match address {
        SocketAddr::V4(address) => {
            // SAFETY: a structure of numbers, for which 0 is valid.
            let mut to: libc::sockaddr_in = unsafe { std::mem::zeroed() };
            to.sin_family = libc::AF_INET as u16;
            to.sin_addr.s_addr = u32::from_ne_bytes(address.ip().octets());
            // SAFETY: both buffers have the lengths given.
            unsafe {
                libc::sendto(
                    socket.as_raw_fd(),
                    packet.as_ptr().cast(),
                    packet.len(),
                    0,
                    (&raw const to).cast(),
                    size_of_val(&to) as u32,
                )
            }
        }
        SocketAddr::V6(address) => {
            // SAFETY: as above.
            let mut to: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
            to.sin6_family = libc::AF_INET6 as u16;
            to.sin6_addr.s6_addr = address.ip().octets();
            to.sin6_scope_id = address.scope_id();
            // SAFETY: as above.
            unsafe {
                libc::sendto(
                    socket.as_raw_fd(),
                    packet.as_ptr().cast(),
                    packet.len(),
                    0,
                    (&raw const to).cast(),
                    size_of_val(&to) as u32,
                )
            }
        }
    };
    if sent < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn wait(socket: &OwnedFd, left: Duration) -> bool {
    let mut poll = libc::pollfd {
        fd: socket.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one structure, as said.
    unsafe { libc::poll(&mut poll, 1, left.as_millis() as i32) > 0 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TcpCounters {
    pub(crate) received: u64,
    pub(crate) sent: u64,
    pub(crate) retransmitted: u64,
    pub(crate) round_trip: Duration,
}

/// A socket of this process, opened by `ironrdp-client`, which does not hand it out. It may close at any time, and its
/// number may then name something else: every use checks again where it leads, and only reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Borrowed {
    socket: RawFd,
    peer: SocketAddr,
}

/// The start of `struct tcp_info` of the kernel, up to what we read. It only ever grows at its end.
#[repr(C)]
#[derive(Default)]
struct TcpInfo {
    states: [u8; 8],
    /// `rto` to `reordering`: the round trip time is the twelfth after the first four, in microseconds.
    times: [u32; 24],
    /// `pacing_rate`, `max_pacing_rate`, `bytes_acked`, `bytes_received`.
    amounts: [u64; 4],
    /// `segs_out`, `segs_in`, `notsent_bytes`, `min_rtt`, `data_segs_in`, `data_segs_out`.
    segments: [u32; 6],
    /// `delivery_rate`, `busy_time`, `rwnd_limited`, `sndbuf_limited`.
    rates: [u64; 4],
    /// `delivered`, `delivered_ce`.
    delivered: [u32; 2],
    /// `bytes_sent`, `bytes_retrans`.
    sent: [u64; 2],
}

const ROUND_TRIP: usize = 15;

impl Borrowed {
    pub(crate) fn peer(self) -> SocketAddr {
        self.peer
    }

    pub(crate) fn is_open(self) -> bool {
        peer(self.socket) == Some(self.peer)
    }

    pub(crate) fn tcp_counters(self) -> Option<TcpCounters> {
        if !self.is_open() {
            return None;
        }
        let mut info = TcpInfo::default();
        let mut length = size_of::<TcpInfo>() as u32;
        // SAFETY: the buffer has the length given. An older kernel writes less, and the rest stays 0.
        let result = unsafe {
            libc::getsockopt(
                self.socket,
                libc::IPPROTO_TCP,
                libc::TCP_INFO,
                (&raw mut info).cast(),
                &mut length,
            )
        };
        (result == 0).then(|| TcpCounters {
            received: info.amounts[3],
            // Without what was sent again, as in Windows.
            sent: info.sent[0].saturating_sub(info.sent[1]),
            retransmitted: info.sent[1],
            round_trip: Duration::from_micros(info.times[ROUND_TRIP].into()),
        })
    }
}

/// Our TCP and UDP sockets to one of these addresses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sockets {
    pub(crate) tcp: Option<Borrowed>,
    pub(crate) udp: Option<Borrowed>,
}

pub(crate) fn sockets_to(peers: &[SocketAddr]) -> Sockets {
    let mut found = Sockets::default();
    let open = std::fs::read_dir("/proc/self/fd").into_iter().flatten().flatten();
    for socket in open.filter_map(|entry| entry.file_name().to_str()?.parse::<RawFd>().ok()) {
        let Some(peer) = peer(socket).filter(|peer| peers.contains(peer)) else {
            continue;
        };
        let borrowed = Some(Borrowed { socket, peer });
        match kind(socket) {
            Some(libc::SOCK_STREAM) => found.tcp = borrowed,
            Some(libc::SOCK_DGRAM) => found.udp = borrowed,
            _ => {}
        }
    }
    found
}

fn kind(socket: RawFd) -> Option<i32> {
    let mut kind = 0i32;
    let mut length = size_of::<i32>() as u32;
    // SAFETY: the buffer has the length given. Anything that is not a socket is an error.
    let result = unsafe {
        libc::getsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            (&raw mut kind).cast(),
            &mut length,
        )
    };
    (result == 0).then_some(kind)
}

fn peer(socket: RawFd) -> Option<SocketAddr> {
    // SAFETY: a structure of numbers, for which 0 is valid.
    let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut length = size_of_val(&storage) as u32;
    // SAFETY: the buffer has the length given. Anything that is not a connected socket is an error.
    if unsafe { libc::getpeername(socket, (&raw mut storage).cast(), &mut length) } != 0 {
        return None;
    }
    match i32::from(storage.ss_family) {
        libc::AF_INET => {
            // SAFETY: the family says which structure it is, and the storage has room and alignment for all.
            let address = unsafe { (&raw const storage).cast::<libc::sockaddr_in>().read() };
            let ip = Ipv4Addr::from(address.sin_addr.s_addr.to_ne_bytes());
            Some(SocketAddr::from((ip, u16::from_be(address.sin_port))))
        }
        libc::AF_INET6 => {
            // SAFETY: as above.
            let address = unsafe { (&raw const storage).cast::<libc::sockaddr_in6>().read() };
            let ip = Ipv6Addr::from(address.sin6_addr.s6_addr);
            Some(SocketAddrV6::new(ip, u16::from_be(address.sin6_port), 0, address.sin6_scope_id).into())
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
