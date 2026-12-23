use std::io::Read as _;
use std::net::TcpStream;
use std::time::Duration;

use super::*;

#[test]
fn a_cut_connection_closes_and_the_server_goes_on() {
    let server = TestServer::start(640, 480, 0).unwrap();
    for _ in 0..2 {
        let mut client = TcpStream::connect(server.address()).unwrap();
        client.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        // Accepted, and waiting for the client to speak.
        assert!(client.read(&mut [0]).is_err());
        server.drop_connection();
        client.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let closed = client.read(&mut [0]);
        assert!(
            matches!(&closed, Ok(0))
                || matches!(&closed, Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset),
            "{closed:?}"
        );
    }
}

#[test]
fn dropping_the_server_frees_its_port() {
    let server = TestServer::start(640, 480, 60).unwrap();
    let address = server.address();
    drop(server);
    assert!(TcpStream::connect_timeout(&address, Duration::from_secs(5)).is_err());
}
