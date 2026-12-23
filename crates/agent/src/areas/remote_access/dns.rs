//! Finds out whether this server answers DNS, whatever program or container does it.

use std::{
    net::{IpAddr, UdpSocket},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(2);
const DNS_PORT: u16 = 53;
const REFUSED: u8 = 5;
const HEADER_LENGTH: usize = 12;
/// Asks for the name servers of the root, which every resolver knows.
const QUERY: [u8; 17] = [
    0x68, 0x70, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1,
];

/// The first of the server's own addresses where a DNS server answers.
pub fn find_server(addresses: &[IpAddr]) -> Option<IpAddr> {
    addresses
        .iter()
        .copied()
        .find(|address| answers(*address, DNS_PORT))
}

pub fn answers(address: IpAddr, port: u16) -> bool {
    ask(address, port).unwrap_or(false)
}

fn ask(address: IpAddr, port: u16) -> std::io::Result<bool> {
    let socket = UdpSocket::bind((unspecified_like(address), 0))?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.connect((address, port))?;
    socket.send(&QUERY)?;

    let mut answer = [0; 512];
    let length = socket.recv(&mut answer)?;

    Ok(length >= HEADER_LENGTH
        && answer[..2] == QUERY[..2]
        && answer[2] & 0x80 != 0
        && answer[3] & 0x0f != REFUSED)
}

fn unspecified_like(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V4(_) => IpAddr::from([0, 0, 0, 0]),
        IpAddr::V6(_) => IpAddr::from([0_u16; 8]),
    }
}
