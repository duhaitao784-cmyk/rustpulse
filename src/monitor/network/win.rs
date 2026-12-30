//! Windows IP Helper 本机连接表。只读系统已有记录，不建立连接或解析主机名。
use crate::model::network::{Connection, NetworkSnapshot, State};

#[cfg(test)]
mod tests;
use std::{
    mem::offset_of,
    net::{Ipv4Addr, SocketAddr, SocketAddrV6},
};
use windows::Win32::{
    Foundation::{
        ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_DATA, ERROR_NOT_ENOUGH_MEMORY, NO_ERROR,
    },
    NetworkManagement::IpHelper::*,
    Networking::WinSock::{AF_INET, AF_INET6},
};

pub(super) fn collect(snapshot: &mut NetworkSnapshot) {
    for (name, tcp, family) in [
        ("TCPv4", true, AF_INET),
        ("TCPv6", true, AF_INET6),
        ("UDPv4", false, AF_INET),
        ("UDPv6", false, AF_INET6),
    ] {
        let table = read_table(|buffer, size| {
            let out = (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast());
            let family = u32::from(family.0);
            // SAFETY: 首次查询传空指针，后续的 size 为可写缓冲区字节数。
            // 调用同步完成，保留参数固定为 0。
            unsafe {
                if tcp {
                    GetExtendedTcpTable(out, size, false, family, TCP_TABLE_OWNER_PID_ALL, 0)
                } else {
                    GetExtendedUdpTable(out, size, false, family, UDP_TABLE_OWNER_PID, 0)
                }
            }
        });
        let result =
            table.and_then(|words| decode(&words, tcp, family == AF_INET6, &mut snapshot.entries));
        if let Err(code) = result {
            snapshot.failures.push((name, code));
        }
    }
}

// 探测长度和实际读取之间，新的连接可能导致表再次变大。
fn read_table(mut read: impl FnMut(&mut [u32], &mut u32) -> u32) -> Result<Vec<u32>, u32> {
    let mut words: Vec<u32> = Vec::new();
    for _ in 0..5 {
        let capacity = size_of_val(words.as_slice()) as u32;
        let mut bytes = capacity;
        let status = read(&mut words, &mut bytes);
        if status == NO_ERROR.0 {
            if bytes > capacity || bytes < 4 {
                return Err(ERROR_INVALID_DATA.0);
            }
            words.truncate(bytes as usize / 4);
            return Ok(words);
        }
        if status != ERROR_INSUFFICIENT_BUFFER.0 {
            return Err(status);
        }
        if bytes <= capacity {
            return Err(ERROR_INVALID_DATA.0);
        }
        if bytes > 64 * 1024 * 1024 {
            return Err(ERROR_NOT_ENOUGH_MEMORY.0);
        }
        words.resize((bytes as usize).div_ceil(4), 0);
    }
    Err(ERROR_INSUFFICIENT_BUFFER.0)
}

fn decode(words: &[u32], tcp: bool, ipv6: bool, entries: &mut Vec<Connection>) -> Result<(), u32> {
    let count = *words.first().ok_or(ERROR_INVALID_DATA.0)? as usize;
    macro_rules! rows {
        ($table:ty, $row:ty) => {{
            const OFFSET: usize = offset_of!($table, table);
            const { assert!(align_of::<$row>() <= align_of::<u32>()) };
            let available = size_of_val(words)
                .checked_sub(OFFSET)
                .ok_or(ERROR_INVALID_DATA.0)?;
            if count > available / size_of::<$row>() {
                return Err(ERROR_INVALID_DATA.0);
            }
            // SAFETY: 仅用于下面四种 OWNER_PID 结构，字段都是整数或字节数组。
            // 缓冲区按 DWORD 对齐，使用绑定的实际表偏移，已验证完整行数。
            unsafe {
                std::slice::from_raw_parts(words.as_ptr().byte_add(OFFSET).cast::<$row>(), count)
            }
        }};
    }
    match (tcp, ipv6) {
        (true, false) => {
            for r in rows!(MIB_TCPTABLE_OWNER_PID, MIB_TCPROW_OWNER_PID) {
                let state = tcp_state(r.dwState);
                entries.push(Connection {
                    local: v4(r.dwLocalAddr, r.dwLocalPort),
                    remote: (state != State::Listen).then(|| v4(r.dwRemoteAddr, r.dwRemotePort)),
                    state,
                    pid: r.dwOwningPid,
                });
            }
        }
        (true, true) => {
            for r in rows!(MIB_TCP6TABLE_OWNER_PID, MIB_TCP6ROW_OWNER_PID) {
                let state = tcp_state(r.dwState);
                entries.push(Connection {
                    local: v6(r.ucLocalAddr, r.dwLocalScopeId, r.dwLocalPort),
                    remote: (state != State::Listen)
                        .then(|| v6(r.ucRemoteAddr, r.dwRemoteScopeId, r.dwRemotePort)),
                    state,
                    pid: r.dwOwningPid,
                });
            }
        }
        (false, false) => {
            for r in rows!(MIB_UDPTABLE_OWNER_PID, MIB_UDPROW_OWNER_PID) {
                entries.push(Connection {
                    local: v4(r.dwLocalAddr, r.dwLocalPort),
                    remote: None,
                    state: State::UdpBound,
                    pid: r.dwOwningPid,
                });
            }
        }
        (false, true) => {
            for r in rows!(MIB_UDP6TABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID) {
                entries.push(Connection {
                    local: v6(r.ucLocalAddr, r.dwLocalScopeId, r.dwLocalPort),
                    remote: None,
                    state: State::UdpBound,
                    pid: r.dwOwningPid,
                });
            }
        }
    }
    Ok(())
}

// 端口存放在 DWORD 的低 16 位，IPv6 作用域 ID 也是网络字节序。
fn v4(address: u32, port: u32) -> SocketAddr {
    SocketAddr::from((
        Ipv4Addr::from(address.to_ne_bytes()),
        u16::from_be(port as u16),
    ))
}

fn v6(address: [u8; 16], scope: u32, port: u32) -> SocketAddr {
    SocketAddr::V6(SocketAddrV6::new(
        address.into(),
        u16::from_be(port as u16),
        0,
        u32::from_be(scope),
    ))
}

fn tcp_state(value: u32) -> State {
    match MIB_TCP_STATE(value as i32) {
        MIB_TCP_STATE_LISTEN => State::Listen,
        MIB_TCP_STATE_ESTAB => State::Established,
        MIB_TCP_STATE_SYN_SENT => State::SynSent,
        MIB_TCP_STATE_SYN_RCVD => State::SynReceived,
        MIB_TCP_STATE_FIN_WAIT1 => State::FinWait1,
        MIB_TCP_STATE_FIN_WAIT2 => State::FinWait2,
        MIB_TCP_STATE_CLOSE_WAIT => State::CloseWait,
        MIB_TCP_STATE_CLOSING => State::Closing,
        MIB_TCP_STATE_LAST_ACK => State::LastAck,
        MIB_TCP_STATE_TIME_WAIT => State::TimeWait,
        MIB_TCP_STATE_CLOSED => State::Closed,
        MIB_TCP_STATE_DELETE_TCB => State::DeleteTcb,
        _ => State::Unknown,
    }
}
