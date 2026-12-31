pub mod alerts;
pub mod daily;
pub mod history;
pub mod lifecycle;
pub mod network;
pub mod process_group;
pub mod process_history;
pub mod system;

use std::time::{Duration, Instant, SystemTime};

/// 曲线、持续占用检测和每日统计采用同一个漏采边界。
pub const MAX_SAMPLE_GAP: Duration = Duration::from_millis(1800);

/// PID 可能被系统重新分配。选中行与采样基线都要绑定到同一次启动。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ProcessKey {
    pub pid: u32,
    pub started: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProcessState {
    Running,
    Sleeping,
    Suspended,
    Stopped,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Process {
    pub key: ProcessKey,
    pub name: String,
    pub parent_pid: Option<u32>,
    pub run_seconds: u64,
    pub cpu_ms: u64,
    pub state: ProcessState,
    pub cpu_percent: Option<f32>,
    pub memory_bytes: Option<u64>,
    pub read_bytes_sec: Option<f32>,
    pub write_bytes_sec: Option<f32>,
}

#[derive(Debug, Default)]
pub struct Metrics {
    pub cpu_percent: Option<f32>,
    pub logical_cpus: Vec<Option<f32>>,
    pub cpu_model: String,
    pub physical_cores: Option<usize>,
    pub memory: Option<Memory>,
    pub disk_read_mb_sec: Option<f32>,
    pub disk_write_mb_sec: Option<f32>,
    pub download_mbps: Option<f32>,
    pub upload_mbps: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub details: Option<MemoryDetails>,
}

impl Memory {
    pub fn used_bytes(self) -> u64 {
        self.total_bytes.saturating_sub(self.available_bytes)
    }

    pub fn percent(self) -> f32 {
        self.used_bytes() as f32 / self.total_bytes as f32 * 100.0
    }
}

/// Windows 性能计数器返回页数，采集层统一换算成字节。
#[derive(Debug, Clone, Copy)]
pub struct MemoryDetails {
    pub committed: u64,
    pub commit_limit: u64,
    pub commit_peak: u64,
    pub system_cache: u64,
    pub paged_pool: u64,
    pub nonpaged_pool: u64,
}

#[derive(Debug)]
pub struct Sample {
    pub at: Instant,
    pub local_time: String,
    pub metrics: Metrics,
    pub rankings: history::Rankings,
    pub process_history: process_history::Frame,
}

#[derive(Debug)]
pub struct Snapshot {
    pub wall_at: chrono::DateTime<chrono::FixedOffset>,
    pub sample: Sample,
    pub processes: Vec<Process>,
    pub network: network::NetworkSnapshot,
}
