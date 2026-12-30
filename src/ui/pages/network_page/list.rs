use crate::model::{
    Process, ProcessKey,
    network::{Connection, NetworkSnapshot, State},
};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    net::SocketAddr,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Scope {
    #[default]
    Local,
    Remote,
    Pid,
    Name,
    Address,
}

impl Scope {
    pub const ALL: [Self; 5] = [
        Self::Local,
        Self::Remote,
        Self::Pid,
        Self::Name,
        Self::Address,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "本地端口",
            Self::Remote => "远端端口",
            Self::Pid => "PID",
            Self::Name => "进程名",
            Self::Address => "IP 地址",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Local => "输入本地端口号，如 8080",
            Self::Remote => "输入远端端口号，如 443",
            Self::Pid => "输入完整的进程 ID",
            Self::Name => "输入进程名称，如 java",
            Self::Address => "搜索本地或远端 IP 地址",
        }
    }

    pub fn port(self) -> bool {
        matches!(self, Self::Local | Self::Remote)
    }
}

enum Query {
    All,
    Local(u16),
    Remote(u16),
    Pid(u32),
    Name(String),
    Address(String),
}

impl Query {
    fn parse(scope: Scope, text: &str) -> Result<Self, &'static str> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(Self::All);
        }
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        match scope {
            Scope::Local | Scope::Remote => {
                let port = text
                    .parse::<u16>()
                    .ok()
                    .filter(|&n| digits && n > 0)
                    .ok_or("请输入 1 至 65535 之间的整数端口号")?;
                Ok(if scope == Scope::Local {
                    Self::Local(port)
                } else {
                    Self::Remote(port)
                })
            }
            Scope::Pid => text
                .parse::<u32>()
                .ok()
                .filter(|&n| digits && n > 0)
                .map(Self::Pid)
                .ok_or("请输入有效的进程 ID"),
            Scope::Name => Ok(Self::Name(text.to_lowercase())),
            Scope::Address => Ok(Self::Address(text.to_ascii_lowercase())),
        }
    }

    fn matches(&self, c: Connection, owner: Option<&Process>) -> bool {
        match self {
            Self::All => true,
            Self::Local(n) => c.local.port() == *n,
            Self::Remote(n) => c.remote.is_some_and(|r| r.port() == *n),
            Self::Pid(n) => c.pid == *n,
            Self::Name(q) => owner.is_some_and(|p| p.name.to_lowercase().contains(q)),
            Self::Address(q) => {
                host(c.local).contains(q) || c.remote.is_some_and(|r| host(r).contains(q))
            }
        }
    }
}

pub(super) fn host(addr: SocketAddr) -> String {
    if let SocketAddr::V6(v6) = addr
        && v6.scope_id() != 0
    {
        return format!("{}%{}", v6.ip(), v6.scope_id());
    }
    addr.ip().to_string()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Category {
    #[default]
    All,
    Listeners,
    Established,
    OtherTcp,
    Udp,
}

impl Category {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Listeners,
        Self::Established,
        Self::OtherTcp,
        Self::Udp,
    ];

    pub fn matches(self, state: State) -> bool {
        match self {
            Self::All => true,
            Self::Listeners => state == State::Listen,
            Self::Established => state == State::Established,
            Self::OtherTcp => {
                !matches!(state, State::Listen | State::Established | State::UdpBound)
            }
            Self::Udp => state == State::UdpBound,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
pub(super) enum Family {
    #[default]
    All,
    V4,
    V6,
}

impl Family {
    fn matches(self, addr: SocketAddr) -> bool {
        match self {
            Self::All => true,
            Self::V4 => addr.is_ipv4(),
            Self::V6 => addr.is_ipv6(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
pub(super) enum Column {
    #[default]
    Port,
    Protocol,
    Local,
    Remote,
    State,
    Process,
    Pid,
}

impl Column {
    pub fn label(self) -> &'static str {
        match self {
            Self::Port => "本地端口",
            Self::Protocol => "协议",
            Self::Local => "本地地址",
            Self::Remote => "远端地址与端口",
            Self::State => "状态",
            Self::Process => "所属进程",
            Self::Pid => "PID",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub socket: Connection,
    owner: Option<usize>,
}

impl Entry {
    pub fn process(self, data: &[Process]) -> Option<&Process> {
        self.owner
            .and_then(|i| data.get(i))
            .filter(|p| p.key.pid == self.socket.pid)
    }

    pub fn key(self, data: &[Process]) -> (Connection, Option<ProcessKey>) {
        (self.socket, self.process(data).map(|p| p.key))
    }

    pub fn name(self, data: &[Process]) -> &str {
        self.process(data).map_or(
            if self.socket.pid == 0 {
                "未提供 PID"
            } else {
                "未识别进程"
            },
            |p| p.name.as_str(),
        )
    }

    fn compare(self, other: Self, field: Column, data: &[Process]) -> Ordering {
        let (a, b) = (self.socket, other.socket);
        let order = match field {
            Column::Port => a.local.port().cmp(&b.local.port()),
            Column::Protocol => a.state.protocol().cmp(b.state.protocol()),
            Column::Local => a.local.cmp(&b.local),
            Column::Remote => a.remote.cmp(&b.remote),
            Column::State => a.state.cmp(&b.state),
            Column::Process => self
                .name(data)
                .chars()
                .flat_map(char::to_lowercase)
                .cmp(other.name(data).chars().flat_map(char::to_lowercase)),
            Column::Pid => a.pid.cmp(&b.pid),
        };
        order.then_with(|| {
            (a.local.port(), a.state, a.local, a.remote, a.pid).cmp(&(
                b.local.port(),
                b.state,
                b.local,
                b.remote,
                b.pid,
            ))
        })
    }
}

#[derive(Default)]
pub(super) struct ConnectionList {
    pub query: String,
    pub scope: Scope,
    pub category: Category,
    pub family: Family,
    pub sort: Column,
    pub descending: bool,
    pub selected: Option<(Connection, Option<ProcessKey>)>,
    pub visible: Vec<Entry>,
    pub counts: [usize; Category::ALL.len()],
    pub owners: usize,
    pub invalid: Option<&'static str>,
    pub failures: Vec<(&'static str, u32)>,
    snapshot: Option<NetworkSnapshot>,
    dirty: bool,
}

impl ConnectionList {
    pub fn update(&mut self, mut snapshot: NetworkSnapshot) {
        self.failures = std::mem::take(&mut snapshot.failures);
        self.snapshot = Some(snapshot);
        self.dirty = true;
    }

    pub fn remove_owner(&mut self, pid: u32) {
        if let Some(snapshot) = &mut self.snapshot {
            snapshot.entries.retain(|c| c.pid != pid);
            self.dirty = true;
        }
    }

    pub fn filter_changed(&mut self) {
        self.dirty = true;
        self.selected = None;
    }

    pub fn sort_by(&mut self, column: Column) {
        self.descending = self.sort == column && !self.descending;
        self.sort = column;
        self.dirty = true;
    }

    // 只有打开网络页时才关联同一轮采样的进程表、筛选和排序。
    pub fn rebuild(&mut self, data: &[Process]) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        self.visible.clear();
        self.counts = [0; Category::ALL.len()];
        let query = Query::parse(self.scope, &self.query);
        self.invalid = query.as_ref().err().copied();
        self.owners = 0;
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let by_pid: HashMap<_, _> = data
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.key.pid != 0 && p.key.started.is_none_or(|at| at <= snapshot.started_at)
            })
            .map(|(i, p)| (p.key.pid, i))
            .collect();
        let mut unique = HashSet::new();
        for &socket in &snapshot.entries {
            for (i, category) in Category::ALL.iter().enumerate() {
                self.counts[i] += usize::from(category.matches(socket.state));
            }
            if !self.category.matches(socket.state) || !self.family.matches(socket.local) {
                continue;
            }
            let entry = Entry {
                socket,
                owner: by_pid.get(&socket.pid).copied(),
            };
            if query
                .as_ref()
                .is_ok_and(|q| q.matches(socket, entry.process(data)))
            {
                if entry.owner.is_some() {
                    unique.insert(socket.pid);
                }
                self.visible.push(entry);
            }
        }
        self.owners = unique.len();
        self.visible.sort_unstable_by(|a, b| {
            let order = a.compare(*b, self.sort, data);
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        if let Some(key) = self.selected
            && !self.visible.iter().any(|e| e.key(data) == key)
        {
            self.selected = None;
        }
    }

    pub fn focused(&self, data: &[Process]) -> Option<Entry> {
        if let Some(key) = self.selected {
            return self.visible.iter().find(|r| r.key(data) == key).copied();
        }
        (!self.query.trim().is_empty())
            .then(|| self.visible.first().copied())
            .flatten()
    }
}
