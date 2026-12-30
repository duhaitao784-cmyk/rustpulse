use std::{net::SocketAddr, time::SystemTime};

#[derive(Debug)]
pub struct NetworkSnapshot {
    /// 读取连接表前记录时间，之后才启动的同 PID 进程不能作为该记录的所有者。
    pub started_at: SystemTime,
    pub entries: Vec<Connection>,
    pub failures: Vec<(&'static str, u32)>,
}

impl NetworkSnapshot {
    pub fn empty() -> Self {
        Self {
            started_at: SystemTime::now(),
            entries: Vec::new(),
            failures: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Connection {
    pub local: SocketAddr,
    pub remote: Option<SocketAddr>,
    pub pid: u32,
    pub state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    Listen,
    Established,
    UdpBound,
    SynSent,
    SynReceived,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
    Closed,
    DeleteTcb,
    Unknown,
}

impl State {
    pub fn protocol(self) -> &'static str {
        if self == Self::UdpBound { "UDP" } else { "TCP" }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Listen => "监听中",
            Self::Established => "已建立",
            Self::UdpBound => "已绑定",
            Self::SynSent => "SYN SENT",
            Self::SynReceived => "SYN RCVD",
            Self::FinWait1 => "FIN WAIT 1",
            Self::FinWait2 => "FIN WAIT 2",
            Self::CloseWait => "CLOSE WAIT",
            Self::Closing => "CLOSING",
            Self::LastAck => "LAST ACK",
            Self::TimeWait => "TIME WAIT",
            Self::Closed => "已关闭",
            Self::DeleteTcb => "正在移除",
            Self::Unknown => "未知",
        }
    }
}
