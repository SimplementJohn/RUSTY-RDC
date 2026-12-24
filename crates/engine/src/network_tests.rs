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
