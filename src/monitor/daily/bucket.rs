use crate::model::{
    Process, ProcessKey, Snapshot,
    daily::{Day, Entry, LIMIT, Metric},
};
use std::{
    collections::{HashMap, HashSet},
    time::SystemTime,
};

/// 每帧先把重名进程的并发工作集相加，之后再更新峰值，避免把不同时刻的峰值相加。
#[derive(Default)]
struct Increment {
    cpu: Option<u64>,
    bytes: u64,
    byte_us: u128,
    duration: u64,
}

impl Increment {
    fn merge(&mut self, other: &Self) {
        if let Some(cpu) = other.cpu {
            self.cpu = Some(self.cpu.unwrap_or(0).saturating_add(cpu));
        }
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.byte_us = self.byte_us.saturating_add(other.byte_us);
        self.duration = self.duration.max(other.duration);
    }

    fn apply(&self, entry: &mut Entry) {
        if let Some(cpu) = self.cpu {
            entry.cpu_us = Some(entry.cpu_us.unwrap_or(0).saturating_add(cpu));
        }
        entry.peak_bytes = entry.peak_bytes.max(self.bytes);
        entry.byte_us = entry.byte_us.saturating_add(self.byte_us);
        entry.observed_us = entry.observed_us.saturating_add(self.duration);
    }
}

pub(super) struct Interval<'a> {
    pub previous: &'a HashMap<ProcessKey, u64>,
    pub begin: SystemTime,
    pub end: SystemTime,
    pub elapsed: u64,
}

impl Interval<'_> {
    fn contribution(&self, p: &Process, from: u64, to: u64) -> Option<Increment> {
        let previous = self.previous.get(&p.key).copied();
        // 首次发现时只计入能确认在这两个采样点之间启动的实例，不回填过去的 CPU 时间。
        let birth = p
            .key
            .started
            .filter(|&s| previous.is_none() && s >= self.begin && s <= self.end);
        let start = birth.map_or(0, |s| {
            let age = self.end.duration_since(s).unwrap_or_default().as_micros();
            self.elapsed
                .saturating_sub(age.min(u128::from(self.elapsed)) as u64)
        });
        let span = self.elapsed - start;
        let duration = to.saturating_sub(start.max(from));
        if duration == 0 {
            return None;
        }
        // 跨午夜时对同一增量按有效时长拆分，首尾分别取整后相减，保证总数不丢失。
        let cpu = previous
            .or(birth.map(|_| 0))
            .and_then(|old| p.cpu_ms.checked_sub(old))
            .map(|ms| {
                let total = u128::from(ms) * 1000;
                let partial =
                    |v: u64| total * u128::from(v.saturating_sub(start)) / u128::from(span);
                (partial(to) - partial(from)).min(u128::from(u64::MAX)) as u64
            });
        // 用区间末端读到的工作集估算这一段的内存占用，不延续失效或离线期间的读数。
        let bytes = p.memory_bytes.unwrap_or(0);
        if bytes == 0 && cpu.is_none() {
            return None;
        }
        Some(Increment {
            cpu,
            bytes,
            byte_us: u128::from(bytes) * u128::from(duration),
            duration,
        })
    }
}

#[derive(Default)]
pub(super) struct Bucket {
    covered_us: u64,
    capacity_us: u64,
    programs: HashMap<String, Entry>,
    instances: HashMap<ProcessKey, Entry>,
}

impl Bucket {
    pub fn restore(day: Day) -> Self {
        let mut bucket = Self {
            covered_us: day.covered_us,
            capacity_us: day.capacity_us,
            ..Default::default()
        };
        for entry in day.rows {
            if let Some(key) = entry.key {
                bucket.instances.insert(key, entry);
            } else {
                bucket.programs.insert(entry.name.to_lowercase(), entry);
            }
        }
        bucket
    }

    pub fn summary(&self, date: chrono::NaiveDate) -> Day {
        Day {
            date,
            covered_us: self.covered_us,
            capacity_us: self.capacity_us,
            rows: self
                .programs
                .values()
                .chain(self.instances.values())
                .cloned()
                .collect(),
        }
    }

    pub fn apply(&mut self, snap: &Snapshot, interval: &Interval<'_>, from: u64, to: u64) {
        if from >= to {
            return;
        }
        self.covered_us = self.covered_us.saturating_add(to - from);
        let cores = snap.sample.metrics.logical_cpus.len() as u64;
        self.capacity_us = self
            .capacity_us
            .saturating_add((to - from).saturating_mul(cores));
        let mut groups: HashMap<String, (&str, Increment)> = HashMap::new();
        for process in &snap.processes {
            if process.key.pid == 0 || process.name.is_empty() {
                continue;
            }
            let Some(inc) = interval.contribution(process, from, to) else {
                continue;
            };
            groups
                .entry(process.name.to_lowercase())
                .or_insert_with(|| (&process.name, Increment::default()))
                .1
                .merge(&inc);
            // 受限进程的工作集仍可计入同名合计。没有创建时间时不能跨帧认定 PID 身份。
            if process.key.started.is_some() {
                let entry = self.instances.entry(process.key).or_insert_with(|| Entry {
                    name: process.name.clone(),
                    key: Some(process.key),
                    ..Default::default()
                });
                inc.apply(entry);
            }
        }
        for (key, (name, inc)) in groups {
            let entry = self.programs.entry(key).or_insert_with(|| Entry {
                name: name.to_owned(),
                ..Default::default()
            });
            inc.apply(entry);
        }
        self.prune(&snap.processes);
    }

    fn prune(&mut self, live: &[Process]) {
        // 短命进程一天内可能数以万计。运行中的实例始终保留；已退出实例不会再增长，
        // 因此只有各指标前 LIMIT 名有可能继续入榜。合并榜不依赖这份裁剪过的列表。
        if self.instances.len() <= live.len() + LIMIT * 4 {
            return;
        }
        let mut keep: HashSet<_> = live.iter().map(|p| p.key).collect();
        let mut ended: Vec<_> = self
            .instances
            .iter()
            .filter(|(k, _)| !keep.contains(k))
            .collect();
        for metric in [Metric::Cpu, Metric::Memory, Metric::Peak] {
            ended.sort_unstable_by(|(_, a), (_, b)| a.compare(b, metric));
            keep.extend(ended.iter().take(LIMIT).map(|(k, _)| **k));
        }
        self.instances.retain(|key, _| keep.contains(key));
    }
}
