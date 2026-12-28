use std::time::Instant;

/// PID 可能被系统重新分配。选中行与采样基线都要绑定到同一次启动。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessKey {
    pub pid: u32,
    pub started: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProcessState {
    Running,
    Sleeping,
    Suspended,
    Stopped,
    Unknown,
}

#[derive(Debug)]
pub struct Process {
    pub key: ProcessKey,
    pub name: String,
    pub state: ProcessState,
    pub cpu_percent: Option<f32>,
    pub memory_bytes: Option<u64>,
    pub read_bytes_sec: Option<f32>,
    pub write_bytes_sec: Option<f32>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Metrics {
    pub cpu_percent: Option<f32>,
    pub memory_percent: Option<f32>,
    pub disk_mb_sec: Option<f32>,
    pub network_mbps: Option<f32>,
}

#[derive(Debug)]
pub struct Sample {
    pub at: Instant,
    pub local_time: String,
    pub metrics: Metrics,
}

#[derive(Debug)]
pub struct Snapshot {
    pub sample: Sample,
    pub processes: Vec<Process>,
}
