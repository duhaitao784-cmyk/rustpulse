//! 排行按本地自然日累计，只保留汇总值。CPU 用微秒，工作集积分用字节·微秒。
use super::ProcessKey;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// 独立进程按每项指标保留前 100 名。同名汇总涵盖所有有效进程。
pub const LIMIT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Cpu,
    Memory,
    Peak,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    /// 同名合并行没有单一 PID。独立进程行始终使用 PID 和精确的创建时间。
    pub key: Option<ProcessKey>,
    pub cpu_us: Option<u64>,
    pub byte_us: u128,
    pub peak_bytes: u64,
    pub observed_us: u64,
}

impl Entry {
    pub fn score(&self, metric: Metric) -> u128 {
        match metric {
            Metric::Cpu => self.cpu_us.unwrap_or(0).into(),
            Metric::Memory => self.byte_us,
            Metric::Peak => self.peak_bytes.into(),
        }
    }

    pub fn average_cpu(&self, day: &Day) -> Option<f64> {
        let used = self.cpu_us?;
        (day.capacity_us > 0).then(|| used as f64 / day.capacity_us as f64 * 100.0)
    }

    pub fn average_memory(&self, day: &Day) -> Option<u64> {
        (day.covered_us > 0 && self.byte_us > 0)
            .then(|| (self.byte_us / u128::from(day.covered_us)).min(u128::from(u64::MAX)) as u64)
    }

    /// 保证同分时在两次刷新或从文件恢复后顺序一致。
    pub fn compare(&self, other: &Entry, metric: Metric) -> Ordering {
        let identity = |row: &Entry| row.key.map(|k| (k.pid, k.started));
        other
            .score(metric)
            .cmp(&self.score(metric))
            .then_with(|| self.name.cmp(&other.name))
            .then_with(|| identity(self).cmp(&identity(other)))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Day {
    pub date: NaiveDate,
    pub covered_us: u64,
    pub capacity_us: u64,
    pub rows: Vec<Entry>,
}

impl Day {
    pub fn ranked(&self, metric: Metric, individual: bool) -> Vec<usize> {
        let mut indices: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                (r.key.is_some() == individual && r.score(metric) > 0).then_some(i)
            })
            .collect();
        indices.sort_unstable_by(|&a, &b| self.rows[a].compare(&self.rows[b], metric));
        if individual {
            indices.truncate(LIMIT);
        }
        indices
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub today: Day,
    pub yesterday: Option<Day>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub data: Summary,
    pub saving: bool,
    pub error: Option<&'static str>,
    pub storage_error: Option<&'static str>,
}
