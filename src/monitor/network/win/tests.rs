use super::*;
use std::net::{TcpListener, TcpStream, UdpSocket};

#[test]
fn port_and_scope_use_network_order_and_listener_has_no_remote() {
    assert_eq!(
        v4(
            u32::from_ne_bytes([127, 0, 0, 1]),
            0xdead_0000 | 8081u16.to_be() as u32
        ),
        "127.0.0.1:8081".parse().unwrap()
    );
    let mut bytes = [0; 16];
    bytes[0] = 0xfe;
    bytes[1] = 0x80;
    bytes[15] = 1;
    assert_eq!(
        v6(bytes, 12u32.to_be(), 443u16.to_be() as u32).to_string(),
        "[fe80::1%12]:443"
    );
    let mut entries = Vec::new();
    decode(
        &[1, 2, 0, 8080u16.to_be() as u32, u32::MAX, 123, 456],
        true,
        false,
        &mut entries,
    )
    .unwrap();
    assert_eq!(entries[0].local.port(), 8080);
    assert_eq!(entries[0].remote, None);
    assert_eq!(entries[0].pid, 456);
    assert_eq!(entries[0].state, State::Listen);
}

#[test]
fn changing_table_size_retries_and_invalid_lengths_never_expose_partial_rows() {
    let table = read_table(|buf, size| match buf.len() {
        0 => {
            *size = 8;
            ERROR_INSUFFICIENT_BUFFER.0
        }
        2 => {
            *size = 16;
            ERROR_INSUFFICIENT_BUFFER.0
        }
        _ => {
            buf[0] = 1;
            NO_ERROR.0
        }
    })
    .unwrap();
    let mut entries = Vec::new();
    assert!(decode(&table, true, true, &mut entries).is_err());
    assert!(decode(&[u32::MAX, 0, 0, 0], false, false, &mut entries).is_err());
    assert!(decode(&[], false, true, &mut entries).is_err());
    assert!(entries.is_empty());
    assert!(
        read_table(|_, size| {
            *size = u32::MAX;
            ERROR_INSUFFICIENT_BUFFER.0
        })
        .is_err()
    );
    assert_eq!(read_table(|_, _| 5), Err(5));
}

fn loopback(address: &str) {
    let listener = TcpListener::bind(address).unwrap();
    let server = listener.local_addr().unwrap();
    let client = TcpStream::connect(server).unwrap();
    let (_accepted, peer) = listener.accept().unwrap();
    assert_eq!(peer, client.local_addr().unwrap());
    let udp = UdpSocket::bind(address).unwrap();
    let udp_addr = udp.local_addr().unwrap();
    let snapshot = super::super::sample();
    let has = |state, local, remote| {
        snapshot.entries.contains(&Connection {
            state,
            local,
            remote,
            pid: std::process::id(),
        })
    };
    assert!(has(State::Listen, server, None));
    assert!(has(State::Established, server, Some(peer)));
    assert!(has(State::Established, peer, Some(server)));
    assert!(has(State::UdpBound, udp_addr, None));
    drop(udp);
    drop(listener);
    let next = super::super::sample();
    assert!(!next.entries.iter().any(|c| c.pid == std::process::id()
        && ((c.state == State::Listen && c.local == server)
            || (c.state == State::UdpBound && c.local == udp_addr))));
}

#[test]
fn finds_local_tcp_listener_both_ends_of_a_connection_and_udp_owner() {
    loopback("127.0.0.1:0");
    if TcpListener::bind("[::1]:0").is_ok() {
        loopback("[::1]:0");
    }
}
