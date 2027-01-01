//! 规则和事件只保存检测所需的读数，不依赖进程列表的排序和筛选。
mod applications;
mod archive;
pub mod quiet;
pub mod statistics;
pub use super::process_group::Scope;
use super::{
    ProcessKey,
    process_history::{Member, Readings},
};
pub use applications::{AppRule, AppRules, Effective, Origin};
pub use archive::{Archive, ArchiveAction, MAX_ARCHIVED, RETENTION_DAYS};
use chrono::{DateTime, FixedOffset};
use std::{
    ops::RangeInclusive,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub single: Limits,
    pub group: Limits,
    pub desktop: bool,
    pub apps: Arc<AppRules>,
    pub snoozes: Arc<quiet::Snoozes>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub cpu_enabled: bool,
    pub cpu_percent: u8,
    pub memory_enabled: bool,
    pub memory_mib: u32,
    pub seconds: u16,
}

impl Default for Rules {
    fn default() -> Self {
        let single = Limits {
            cpu_enabled: true,
            cpu_percent: 50,
            memory_enabled: true,
            memory_mib: 2048,
            seconds: 15,
        };
        Self {
            single,
            group: Limits {
                cpu_enabled: false,
                memory_enabled: false,
                memory_mib: 4096,
                ..single
            },
            desktop: true,
            apps: Default::default(),
            snoozes: Default::default(),
        }
    }
}

impl Rules {
    pub fn limits(&self, scope: Scope) -> Limits {
        match scope {
            Scope::Single => self.single,
            Scope::Group => self.group,
        }
    }

    pub fn valid(&self) -> bool {
        self.single.valid() && self.group.valid()
    }

    pub fn enabled(&self) -> bool {
        self.scope_enabled(Scope::Single) || self.scope_enabled(Scope::Group)
    }
}

impl Limits {
    pub const CPU_RANGE: RangeInclusive<u8> = 1..=100;
    pub const MEMORY_RANGE: RangeInclusive<u32> = 1..=1_048_576;
    pub const SECONDS_RANGE: RangeInclusive<u16> = 3..=600;

    pub fn enabled(self) -> bool {
        self.cpu_enabled || self.memory_enabled
    }

    fn valid(self) -> bool {
        Self::CPU_RANGE.contains(&self.cpu_percent)
            && Self::MEMORY_RANGE.contains(&self.memory_mib)
            && Self::SECONDS_RANGE.contains(&self.seconds)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Cpu,
    Memory,
}

impl Metric {
    pub const ALL: [Self; 2] = [Self::Cpu, Self::Memory];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "内存",
        }
    }

    pub fn reading(self, data: Readings) -> Option<f64> {
        match self {
            Self::Cpu => data.cpu_percent.map(f64::from),
            Self::Memory => data.memory_bytes.map(|n| n as f64 / 1_048_576.0),
        }
    }

    /// CPU 采用整机百分比，内存采用 MiB。比较时不使用显示层的四舍五入值。
    pub fn limit(self, rules: Limits) -> Option<f64> {
        match self {
            Self::Cpu => rules.cpu_enabled.then_some(f64::from(rules.cpu_percent)),
            Self::Memory => rules.memory_enabled.then_some(f64::from(rules.memory_mib)),
        }
    }

    pub fn display(self, value: f64) -> String {
        match self {
            Self::Cpu if value > 0.0 && value < 0.1 => "<0.1%".into(),
            Self::Cpu => format!("{value:.1}%"),
            Self::Memory if value >= 1024.0 => format!("{:.2} GiB", value / 1024.0),
            Self::Memory => format!("{value:.1} MiB"),
        }
    }

    pub fn threshold(self, value: f64) -> String {
        match self {
            Self::Cpu => format!("{value:.0}%"),
            Self::Memory if value % 1024.0 == 0.0 => format!("{:.0} GiB", value / 1024.0),
            Self::Memory => format!("{value:.0} MiB"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Active,
    Recovered,
    Exited,
    GroupEnded,
    Interrupted,
    RuleChanged,
    /// 恢复上次保存时尚未结束的记录，离线期间的状态未知。
    Stopped,
}

/// Windows 接受请求不代表用户看到了横幅。前台和关闭后台提醒时没有此回执。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationResult {
    Submitted,
    Failed,
}

/// 只保存本次采样的读数和最多五个成员，不引用整帧或历史队列。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlertSnapshot {
    /// 只有本次采集的快照能定位到内存中的采样帧。
    #[serde(skip)]
    pub at: Option<Instant>,
    pub wall_at: DateTime<FixedOffset>,
    pub value: f64,
    pub readings: Readings,
    pub members: usize,
    pub top: Vec<Member>,
}

impl AlertSnapshot {
    pub fn time(&self) -> String {
        self.wall_at.format("%T").to_string()
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alert {
    #[serde(skip)]
    pub id: u64,
    pub key: ProcessKey,
    pub name: Arc<str>,
    pub scope: Scope,
    /// 记录触发当时的规则来源和静音状态，之后修改规则不改写历史。
    pub origin: Origin,
    pub metric: Metric,
    pub limit: f64,
    pub seconds: u16,
    pub start: DateTime<FixedOffset>,
    pub trigger: Arc<AlertSnapshot>,
    pub peak: Arc<AlertSnapshot>,
    /// 结束时取最后一次确认超限的采样，不把断采、休眠或等待下一轮的间隔算入。
    pub last_high: DateTime<FixedOffset>,
    pub duration: Duration,
    pub status: Status,
    // 同批提醒及其界面快照共享一份异步结果，避免通知线程持有检测器的锁。
    #[serde(skip)]
    pub notification: Arc<OnceLock<NotificationResult>>,
}

impl Alert {
    pub fn title(&self) -> String {
        let prefix = if self.scope == Scope::Group {
            "进程组 "
        } else {
            ""
        };
        format!("{prefix}{} 持续高占用", self.metric.label())
    }

    pub fn origin_details(&self) -> String {
        let label = self.origin.label();
        match self.origin.quiet {
            Some(reason) => format!(
                "{label}  ·  {}",
                reason.description(self.trigger.wall_at.offset())
            ),
            None => label.to_owned(),
        }
    }

    pub fn identity(&self) -> String {
        match self.scope {
            Scope::Single => format!("PID {}", self.key.pid),
            Scope::Group => format!(
                "PID {}  ·  触发时 {} 个进程",
                self.key.pid, self.trigger.members
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Leader {
    pub name: String,
    pub pid: u32,
    pub members: usize,
    /// 有嵌套组已在提醒，仍展示真实最高读数。
    pub covered: bool,
    pub value: f64,
    pub duration: Option<Duration>,
}

#[derive(Default, Debug)]
pub struct Report {
    pub rules: Rules,
    pub leaders: [Option<Leader>; 2],
    pub group_leaders: [Option<Leader>; 2],
    pub events: Vec<Alert>,
    pub at: Option<Instant>,
    pub time: Option<String>,
    pub error: Option<&'static str>,
    pub last_id: u64,
    /// 与编号分别累计，已被淘汰的静音记录也不会变成未读提醒。
    pub muted_count: u64,
    pub archive: Archive,
}

/// 同一轮超标的多个进程合并通知。每一条完整记录仍然保留在提醒页。
pub struct Notice {
    pub first: Alert,
    pub count: usize,
}

impl Notice {
    pub fn complete(&self, submitted: bool) {
        let _ = self.first.notification.set(if submitted {
            NotificationResult::Submitted
        } else {
            NotificationResult::Failed
        });
    }
}
