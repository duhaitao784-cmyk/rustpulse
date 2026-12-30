//! 每帧只保存可核实的进程实例和四项读数，时间与淘汰规则沿用所属的 Sample。
pub mod summary;

use super::{Process, ProcessKey, Sample};
use std::{
    collections::VecDeque,
    time::{Instant, SystemTime},
};

#[derive(Debug)]
pub struct SamplePoint {
    pub at: Instant,
    pub time: String,
    pub readings: Readings,
}

/// 只查找原实例。调用方可以从已检查的最后一帧继续，避免悬停期间反复扫描。
pub fn points(
    history: &VecDeque<Sample>,
    key: ProcessKey,
    after: Option<Instant>,
) -> impl Iterator<Item = SamplePoint> + '_ {
    let start = history.partition_point(|s| Some(s.at) <= after);
    history.range(start..).filter_map(move |sample| {
        Some(SamplePoint {
            readings: sample.process_history.get(key)?,
            at: sample.at,
            time: sample.local_time.clone(),
        })
    })
}

/// 追踪详情和只读曲线用同一份时间边界，定格之后到达的读数不进入这个快照。
pub fn snapshot(
    history: &VecDeque<Sample>,
    key: ProcessKey,
    until: Option<Instant>,
) -> Vec<SamplePoint> {
    points(history, key, None)
        .take_while(|s| until.is_none_or(|end| s.at <= end))
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Readings {
    pub cpu_percent: Option<f32>,
    pub memory_bytes: Option<u64>,
    pub read_bytes_sec: Option<f32>,
    pub write_bytes_sec: Option<f32>,
}

// 历史中每个进程最多保留约 600 份读数。用 NaN 在帧内标记缺测的浮点数，
// 查询时还原成 Option，既保留有效的零，也避免为每项额外存储标志位。
#[derive(Debug)]
struct Point {
    pid: u32,
    started: SystemTime,
    cpu_percent: f32,
    memory_bytes: Option<u64>,
    read_bytes_sec: f32,
    write_bytes_sec: f32,
}

#[derive(Debug, Default)]
pub struct Frame(Box<[Point]>);

impl Frame {
    pub fn capture(processes: &[Process]) -> Self {
        let mut points = Vec::with_capacity(processes.len());
        for p in processes {
            let Some(started) = p.key.started else {
                continue;
            };
            points.push(Point {
                pid: p.key.pid,
                started,
                cpu_percent: p.cpu_percent.unwrap_or(f32::NAN),
                memory_bytes: p.memory_bytes,
                read_bytes_sec: p.read_bytes_sec.unwrap_or(f32::NAN),
                write_bytes_sec: p.write_bytes_sec.unwrap_or(f32::NAN),
            });
        }
        points.sort_unstable_by_key(|p| (p.pid, p.started));
        Self(points.into_boxed_slice())
    }

    pub fn get(&self, key: ProcessKey) -> Option<Readings> {
        let i = self
            .0
            .binary_search_by_key(&(key.pid, key.started?), |p| (p.pid, p.started))
            .ok()?;
        let p = &self.0[i];
        let valid = |v: f32| (v.is_finite() && v >= 0.0).then_some(v);
        Some(Readings {
            cpu_percent: valid(p.cpu_percent),
            memory_bytes: p.memory_bytes,
            read_bytes_sec: valid(p.read_bytes_sec),
            write_bytes_sec: valid(p.write_bytes_sec),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProcessState, history::Rankings};
    use std::time::Duration;

    fn process(pid: u32) -> Process {
        Process {
            key: ProcessKey {
                pid,
                started: Some(SystemTime::UNIX_EPOCH),
            },
            name: "worker.exe".into(),
            parent_pid: None,
            run_seconds: 1,
            cpu_ms: 10,
            state: ProcessState::Running,
            cpu_percent: Some(pid as f32),
            memory_bytes: Some(u64::from(pid) << 20),
            read_bytes_sec: Some(128.5),
            write_bytes_sec: Some(0.0),
        }
    }

    #[test]
    fn captures_processes_outside_both_rankings_and_distinguishes_same_second_pid_reuse() {
        let mut data: Vec<_> = (1..=8).rev().map(process).collect();
        let ranks = Rankings::capture(&data);
        let original = data.last().unwrap().key;
        assert!(
            ranks
                .cpu
                .iter()
                .chain(&ranks.memory)
                .all(|p| p.key != original)
        );
        let frame = Frame::capture(&data);
        let replacement = data.last_mut().unwrap();
        replacement.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(100));
        replacement.cpu_percent = Some(70.0);
        let reused = replacement.key;
        let next = Frame::capture(&data);
        assert_eq!(frame.get(original).unwrap().cpu_percent, Some(1.0));
        assert_eq!(frame.get(reused), None);
        assert_eq!(next.get(original), None);
        assert_eq!(next.get(reused).unwrap().cpu_percent, Some(70.0));
    }

    #[test]
    fn rejects_unknown_identity_and_keeps_valid_zero_separate_from_missing_values() {
        let mut unknown = process(1);
        unknown.key.started = None;
        let mut partial = process(2);
        partial.cpu_percent = Some(f32::NAN);
        partial.memory_bytes = Some(0);
        partial.read_bytes_sec = Some(-1.0);
        partial.write_bytes_sec = Some(f32::INFINITY);
        let mut warmup = process(3);
        warmup.cpu_percent = Some(0.0);
        warmup.memory_bytes = None;
        warmup.read_bytes_sec = None;
        let data = [unknown, partial, warmup];
        let frame = Frame::capture(&data);
        assert_eq!(frame.0.len(), 2);
        assert_eq!(frame.get(data[0].key), None);
        assert_eq!(
            frame.get(data[1].key),
            Some(Readings {
                memory_bytes: Some(0),
                ..Default::default()
            })
        );
        assert_eq!(
            frame.get(data[2].key),
            Some(Readings {
                cpu_percent: Some(0.0),
                write_bytes_sec: Some(0.0),
                ..Default::default()
            })
        );
    }
}
