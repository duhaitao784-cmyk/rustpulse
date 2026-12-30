//! 生命周期记录是只读的历史快照。记录编号在一次运行中唯一，不依赖可复用的 PID。
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

pub const RETAIN_EXITED: usize = 5_000;

#[derive(Clone, Debug)]
pub struct Parent {
    pub pid: u32,
    /// 只有时间关系能证实是同一实例时，才保存进程名和可跳转的记录编号。
    pub instance: Option<(u64, Arc<str>)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Exit {
    pub at: SystemTime,
    /// 无法从系统取得退出时间时，用发现它消失的时刻并在界面标注为估计值。
    pub exact: bool,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub id: u64,
    pub pid: u32,
    pub name: Arc<str>,
    pub parent: Option<Parent>,
    pub started: Option<SystemTime>,
    pub first_seen: SystemTime,
    pub exited: Option<Exit>,
    pub initial: bool,
}

impl Record {
    pub fn key(&self) -> super::ProcessKey {
        super::ProcessKey {
            pid: self.pid,
            started: self.started,
        }
    }

    pub fn activity(&self) -> SystemTime {
        self.exited
            .map(|e| e.at)
            .or(self.started)
            .unwrap_or(self.first_seen)
    }

    pub fn lifetime(&self, now: SystemTime) -> Option<Duration> {
        self.exited
            .map_or(now, |e| e.at)
            .duration_since(self.started?)
            .ok()
    }
}

#[derive(Default)]
pub struct Report {
    pub rows: Vec<Arc<Record>>,
    pub since: Option<SystemTime>,
    pub interval: Duration,
    pub error: Option<&'static str>,
    pub discarded: u64,
}
