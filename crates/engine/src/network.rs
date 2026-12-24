//! What Windows knows about the way to the server: its answer to a ping, and our own sockets to it. No administrator
//! rights are needed.

use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::time::{Duration, Instant};

use windows::Wdk::Foundation::{NtQueryObject, ObjectBasicInformation};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{
    ICMP_ECHO_REPLY, ICMPV6_ECHO_REPLY_LH, IP_SUCCESS, Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle,
    IcmpCreateFile, IcmpSendEcho,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, IN6_ADDR, SIO_TCP_INFO, SO_TYPE, SOCK_DGRAM, SOCK_STREAM, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
    SOCKADDR_STORAGE, SOCKET, SOL_SOCKET, TCP_INFO_v0, WSAIoctl, getpeername, getsockopt,
};
use windows::core::PSTR;

/// Room for one answer, its data and what Windows adds, with the alignment of the structures.
type Reply = [u64; 32];

const DATA: [u8; 16] = *b"RUSTY-RDC  stats";

/// Pings one address after the other, from a thread that may wait.
pub(crate) struct Pinger {
    v4: HANDLE,
    v6: HANDLE,
}

impl Pinger {
    pub(crate) fn new() -> windows::core::Result<Self> {
        // SAFETY: no argument. Both are closed with `self`.
        unsafe {
            let v4 = IcmpCreateFile()?;
            let v6 = Icmp6CreateFile().inspect_err(|_| _ = IcmpCloseHandle(v4))?;
            Ok(Self { v4, v6 })
        }
    }

    /// `None`: no answer in time, or a router says that it cannot be reached.
    pub(crate) fn ping(&self, address: SocketAddr, timeout: Duration) -> Option<Duration> {
        let mut reply: Reply = [0; 32];
        let (out, size) = (reply.as_mut_ptr().cast::<c_void>(), size_of::<Reply>() as u32);
        let timeout = timeout.as_millis() as u32;
        let (data, length) = (DATA.as_ptr().cast::<c_void>(), DATA.len() as u16);
        // The answer counts whole milliseconds, and most local ones take less than one.
        let start = Instant::now();
        let status = match address {
            SocketAddr::V4(address) => {
                let address = u32::from_ne_bytes(address.ip().octets());
                // SAFETY: the data and the reply buffer have the sizes given, and outlive the call, which waits.
                let answers = unsafe { IcmpSendEcho(self.v4, address, data, length, None, out, size, timeout) };
                // SAFETY: with an answer, the buffer starts with this structure.
                (answers > 0).then(|| unsafe { out.cast::<ICMP_ECHO_REPLY>().read() }.Status)
            }
            SocketAddr::V6(address) => {
                let any = socket_address_v6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, 0, 0, 0));
                let address = socket_address_v6(address);
                // SAFETY: as above. Without event and routine, the call waits.
                let answers = unsafe {
                    Icmp6SendEcho2(
                        self.v6, None, None, None, &any, &address, data, length, None, out, size, timeout,
                    )
                };
                // SAFETY: as above.
                (answers > 0).then(|| unsafe { out.cast::<ICMPV6_ECHO_REPLY_LH>().read() }.Status)
            }
        };
        let elapsed = start.elapsed();
        (status == Some(IP_SUCCESS)).then_some(elapsed)
    }
}

impl Drop for Pinger {
    fn drop(&mut self) {
        // SAFETY: opened by `new`, closed once.
        unsafe {
            _ = IcmpCloseHandle(self.v4);
            _ = IcmpCloseHandle(self.v6);
        }
    }
}

/// Without the port, which a ping has not. The scope says which network a link-local address is on.
fn socket_address_v6(address: SocketAddrV6) -> SOCKADDR_IN6 {
    let mut target = SOCKADDR_IN6 {
        sin6_family: AF_INET6,
        ..Default::default()
    };
    target.sin6_addr = IN6_ADDR::from(*address.ip());
    target.Anonymous.sin6_scope_id = address.scope_id();
    target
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
    socket: SOCKET,
    peer: SocketAddr,
}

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
        let version = 0u32;
        let mut info = TCP_INFO_v0::default();
        let mut written = 0;
        // SAFETY: both buffers have the sizes given. The call only reads the state of the socket.
        let result = unsafe {
            WSAIoctl(
                self.socket,
                SIO_TCP_INFO,
                Some((&raw const version).cast()),
                size_of::<u32>() as u32,
                Some((&raw mut info).cast()),
                size_of::<TCP_INFO_v0>() as u32,
                &mut written,
                None,
                None,
            )
        };
        (result == 0).then(|| TcpCounters {
            received: info.BytesIn,
            sent: info.BytesOut,
            retransmitted: info.BytesRetrans.into(),
            round_trip: Duration::from_micros(info.RttUs.into()),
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
    /// Handles are multiples of four. We have some hundreds of them.
    const LAST_HANDLE: usize = 0x8000;
    let mut found = Sockets::default();
    for value in (4..=LAST_HANDLE).step_by(4) {
        let socket = SOCKET(value);
        let Some(peer) = peer(socket).filter(|peer| peers.contains(peer)) else {
            continue;
        };
        let borrowed = Some(Borrowed { socket, peer });
        match kind(socket) {
            Some(kind) if kind == SOCK_STREAM.0 => found.tcp = borrowed,
            Some(kind) if kind == SOCK_DGRAM.0 => found.udp = borrowed,
            _ => {}
        }
    }
    found
}

fn kind(socket: SOCKET) -> Option<i32> {
    let mut kind = 0i32;
    let mut length = size_of::<i32>() as i32;
    let out = PSTR((&raw mut kind).cast());
    // SAFETY: the buffer has the length given. Anything that is not a socket is an error.
    (unsafe { getsockopt(socket, SOL_SOCKET, SO_TYPE, out, &mut length) } == 0).then_some(kind)
}

/// Asked of the handle table alone. `getpeername` waits when another thread reads from a pipe or a file with the same
/// handle, and every other network call of the process waits with it. So only what Windows opens like a socket gets there.
fn may_be_socket(handle: usize) -> bool {
    /// PUBLIC_OBJECT_BASIC_INFORMATION: attributes, access, two counts, ten reserved.
    type Basic = [u32; 14];
    const SOCKET_ACCESS: u32 = 0x0016_019f;
    let mut basic: Basic = [0; 14];
    let size = size_of::<Basic>() as u32;
    let handle = HANDLE(handle as *mut c_void);
    // SAFETY: the buffer has the size given. A number that is no handle is an error.
    let status = unsafe {
        NtQueryObject(
            Some(handle),
            ObjectBasicInformation,
            Some((&raw mut basic).cast()),
            size,
            None,
        )
    };
    status.is_ok() && basic[1] == SOCKET_ACCESS
}

fn peer(socket: SOCKET) -> Option<SocketAddr> {
    if !may_be_socket(socket.0) {
        return None;
    }
    let mut storage = SOCKADDR_STORAGE::default();
    let mut length = size_of::<SOCKADDR_STORAGE>() as i32;
    let out = (&raw mut storage).cast::<SOCKADDR>();
    // SAFETY: the buffer has the length given. Anything that is not a connected socket is an error.
    if unsafe { getpeername(socket, out, &mut length) } != 0 {
        return None;
    }
    match storage.ss_family {
        // SAFETY: the family says which structure it is, and the storage has room and alignment for all.
        AF_INET => unsafe {
            let address = (&raw const storage).cast::<SOCKADDR_IN>().read();
            let ip = Ipv4Addr::from(address.sin_addr);
            Some(SocketAddr::from((ip, u16::from_be(address.sin_port))))
        },
        // SAFETY: as above.
        AF_INET6 => unsafe {
            let address = (&raw const storage).cast::<SOCKADDR_IN6>().read();
            let ip = Ipv6Addr::from(address.sin6_addr);
            let port = u16::from_be(address.sin6_port);
            Some(SocketAddrV6::new(ip, port, 0, address.Anonymous.sin6_scope_id).into())
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream, UdpSocket};

    use super::*;

    #[test]
    fn this_computer_answers_a_ping() {
        let pinger = Pinger::new().unwrap();
        let timeout = Duration::from_secs(1);
        let answer = pinger.ping((Ipv4Addr::LOCALHOST, 0).into(), timeout).unwrap();
        assert!(answer < timeout);
        // Not every computer has IPv6: then nothing answers.
        if let Some(answer) = pinger.ping((Ipv6Addr::LOCALHOST, 0).into(), timeout) {
            assert!(answer < timeout);
        }
    }

    #[test]
    fn our_own_sockets_are_found_and_counted() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        assert_eq!(sockets_to(&[address]), Sockets::default());
        let mut client = TcpStream::connect(address).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        let found = sockets_to(&[address]);
        assert_eq!(found.udp, None);
        let tcp = found.tcp.unwrap();
        let before = tcp.tcp_counters().unwrap();
        server.write_all(&[7; 5000]).unwrap();
        client.read_exact(&mut [0; 5000]).unwrap();
        client.write_all(&[7; 300]).unwrap();
        let after = tcp.tcp_counters().unwrap();
        assert_eq!(after.received - before.received, 5000);
        assert_eq!(after.sent - before.sent, 300);
        drop(client);
        assert_eq!(tcp.tcp_counters(), None);
    }

    #[test]
    fn a_pipe_someone_reads_does_not_block_the_search() {
        let (mut reader, mut writer) = std::io::pipe().unwrap();
        let reading = std::thread::spawn(move || reader.read(&mut [0; 1]).unwrap());
        // Until it waits.
        std::thread::sleep(Duration::from_millis(100));
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            sockets_to(&[]);
            _ = done.send(());
        });
        let result = finished.recv_timeout(Duration::from_secs(5));
        writer.write_all(&[1]).unwrap();
        reading.join().unwrap();
        result.unwrap();
    }

    #[test]
    fn udp_beside_tcp_is_seen() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.connect(server.local_addr().unwrap()).unwrap();
        let found = sockets_to(&[server.local_addr().unwrap()]);
        assert!(found.udp.unwrap().is_open());
        assert_eq!(found.tcp, None);
    }
}
