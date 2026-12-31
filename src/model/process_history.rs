//! 每帧保存可核实的进程实例、自身读数及当时的子树合计，随所属的 Sample 一起淘汰。
pub mod summary;

use super::{
    Process, ProcessKey, Sample,
    process_group::{self, Usage},
};
use std::{
    collections::VecDeque,
    time::{Instant, SystemTime},
};

#[derive(Debug)]
pub struct SamplePoint {
    pub at: Instant,
    pub time: String,
    pub readings: Readings,
    /// 本帧没有后代时复用自身读数，成员数为 1。
    pub group: Option<Group>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Group {
    pub readings: Readings,
    pub members: usize,
    /// 分别对应 CPU、内存、读取和写入的有效成员数，零读数也算有效。
    pub known: [usize; 4],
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
            group: sample.process_history.group(key),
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

// 只为非叶节点额外存储合计。索引指向同帧的原始进程，既不重复保存完整
// 启动时间，也不靠 PID 跨帧关联。成员数不超过系统可分配的非零 u32 PID 数。
#[derive(Debug)]
struct GroupPoint {
    index: usize,
    members: u32,
    known: [u32; 4],
    cpu: f32,
    memory: u64,
    read: f32,
    write: f32,
}

impl GroupPoint {
    fn new(index: usize, usage: Usage) -> Self {
        Self {
            index,
            members: usage.members as u32,
            known: [
                usage.cpu.known,
                usage.memory.known,
                usage.read.known,
                usage.write.known,
            ]
            .map(|n| n as u32),
            cpu: usage.cpu.value().unwrap_or_default(),
            memory: usage.memory.value().unwrap_or_default(),
            read: usage.read.value().unwrap_or_default(),
            write: usage.write.value().unwrap_or_default(),
        }
    }

    fn expand(&self) -> Group {
        let known = self.known.map(|n| n as usize);
        Group {
            readings: Readings {
                cpu_percent: (known[0] > 0).then_some(self.cpu),
                memory_bytes: (known[1] > 0).then_some(self.memory),
                read_bytes_sec: (known[2] > 0).then_some(self.read),
                write_bytes_sec: (known[3] > 0).then_some(self.write),
            },
            members: self.members as usize,
            known,
        }
    }
}

#[derive(Debug, Default)]
pub struct Frame {
    points: Box<[Point]>,
    groups: Box<[GroupPoint]>,
}

impl Frame {
    pub fn capture(processes: &[Process]) -> Self {
        // 与实时进程树一致，未核实身份的后代仍参与本帧合计，但不能单独查询。
        let (_, parents) = process_group::prepare(processes);
        let mut usage: Vec<_> = processes.iter().map(Usage::from).collect();
        Usage::aggregate(&mut usage, &parents);
        let mut order: Vec<_> = processes
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((p.key.pid, p.key.started?, i)))
            .collect();
        order.sort_unstable();
        let mut points = Vec::with_capacity(order.len());
        let mut groups = Vec::new();
        for (pid, started, i) in order {
            let p = &processes[i];
            if usage[i].members > 1 {
                groups.push(GroupPoint::new(points.len(), usage[i]));
            }
            points.push(Point {
                pid,
                started,
                cpu_percent: p.cpu_percent.unwrap_or(f32::NAN),
                memory_bytes: p.memory_bytes,
                read_bytes_sec: p.read_bytes_sec.unwrap_or(f32::NAN),
                write_bytes_sec: p.write_bytes_sec.unwrap_or(f32::NAN),
            });
        }
        Self {
            points: points.into_boxed_slice(),
            groups: groups.into_boxed_slice(),
        }
    }

    fn group(&self, key: ProcessKey) -> Option<Group> {
        let i = self
            .groups
            .binary_search_by_key(&(key.pid, key.started?), |group| {
                let p = &self.points[group.index];
                (p.pid, p.started)
            })
            .ok()?;
        Some(self.groups[i].expand())
    }

    pub fn get(&self, key: ProcessKey) -> Option<Readings> {
        let i = self
            .points
            .binary_search_by_key(&(key.pid, key.started?), |p| (p.pid, p.started))
            .ok()?;
        let p = &self.points[i];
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

    fn child(pid: u32, parent: u32) -> Process {
        Process {
            parent_pid: Some(parent),
            ..process(pid)
        }
    }

    #[test]
    fn group_membership_belongs_to_each_sample_even_after_exit_and_pid_reuse() {
        let start = Instant::now();
        let original = process(1).key;
        let mut replacement = process(1);
        replacement.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(100));
        let reused = replacement.key;
        let mut newcomer = child(4, 1);
        newcomer.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(200));
        let mut history = VecDeque::new();
        let mut capture = |second, data: &[Process]| {
            history.push_back(Sample {
                at: start + Duration::from_secs(second),
                local_time: second.to_string(),
                process_history: Frame::capture(data),
                rankings: Default::default(),
                metrics: Default::default(),
            });
        };
        capture(0, &[process(1)]);
        capture(1, &[child(3, 2), process(1), child(2, 1)]);
        capture(2, &[process(1), child(3, 2)]);
        capture(3, &[child(2, 1)]);
        capture(4, &[newcomer, child(2, 1), replacement]);
        let points = snapshot(&history, original, None);
        assert_eq!(points.len(), 3);
        assert!(points.iter().all(|s| s.readings.cpu_percent == Some(1.0)));
        assert!(points[0].group.is_none() && points[2].group.is_none());
        let peak = points[1].group.unwrap();
        assert_eq!(peak.members, 3);
        assert_eq!(peak.known, [3; 4]);
        assert_eq!(peak.readings.cpu_percent, Some(6.0));
        assert_eq!(peak.readings.memory_bytes, Some(6 << 20));
        assert_eq!(peak.readings.read_bytes_sec, Some(385.5));
        assert_eq!(peak.readings.write_bytes_sec, Some(0.0));
        // PID 2 比新 PID 1 更早启动，只应把 PID 4 算入新实例。
        let next = snapshot(&history, reused, None);
        assert_eq!(next.len(), 1);
        let group = next[0].group.unwrap();
        assert_eq!(group.members, 2);
        assert_eq!(group.readings.cpu_percent, Some(5.0));
        let branch = snapshot(&history, process(2).key, Some(points[1].at));
        assert_eq!(branch.len(), 1);
        assert_eq!(branch[0].group.unwrap().members, 2);
    }

    #[test]
    fn missing_or_invalid_members_affect_only_their_own_metric_and_frame() {
        let mut root = process(5);
        root.memory_bytes = None;
        root.read_bytes_sec = None;
        root.write_bytes_sec = None;
        let mut unknown = child(3, 5);
        unknown.key.started = None;
        unknown.cpu_percent = Some(f32::INFINITY);
        unknown.read_bytes_sec = Some(-1.0);
        let mut leaf = child(4, 3);
        leaf.cpu_percent = Some(f32::NAN);
        leaf.read_bytes_sec = None;
        let frame = Frame::capture(&[root.clone(), unknown.clone(), leaf]);
        assert_eq!(frame.points.len(), 2);
        assert_eq!(frame.groups.len(), 1);
        assert_eq!(frame.get(unknown.key), None);
        assert_eq!(frame.group(unknown.key), None);
        let group = frame.group(root.key).unwrap();
        assert_eq!(group.members, 3);
        assert_eq!(group.known, [1, 2, 0, 2]);
        assert_eq!(group.readings.cpu_percent, Some(5.0));
        assert_eq!(group.readings.memory_bytes, Some(7 << 20));
        assert_eq!(group.readings.read_bytes_sec, None);
        assert_eq!(group.readings.write_bytes_sec, Some(0.0));
        assert_eq!(frame.get(root.key).unwrap().memory_bytes, None);
    }

    #[test]
    fn cycle_breaks_at_smallest_pid_and_totals_do_not_wrap() {
        let mut data = [child(5, 5), child(2, 3), child(9, 8), child(3, 2)];
        data[3].memory_bytes = Some(u64::MAX);
        data[1].write_bytes_sec = Some(f32::MAX);
        data[3].write_bytes_sec = Some(f32::MAX);
        for _ in 0..2 {
            let frame = Frame::capture(&data);
            assert_eq!(frame.groups.len(), 1);
            let group = frame.group(process(2).key).unwrap();
            assert_eq!(group.members, 2);
            assert_eq!(group.readings.memory_bytes, Some(u64::MAX));
            assert_eq!(group.readings.write_bytes_sec, Some(f32::MAX));
            data.reverse();
        }
    }

    #[test]
    fn leaf_frames_do_not_store_duplicate_totals_and_deep_chains_are_iterative() {
        let mut all: Vec<_> = (1..=10_000).rev().map(process).collect();
        assert!(Frame::capture(&all).groups.is_empty());
        for p in &mut all {
            p.parent_pid = Some(p.key.pid - 1);
        }
        let frame = Frame::capture(&all);
        assert_eq!(frame.groups.len(), 9999);
        assert_eq!(frame.group(process(1).key).unwrap().members, 10_000);
        assert_eq!(frame.group(process(10_000).key), None);
        assert!(std::mem::size_of::<GroupPoint>() <= 48);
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
        assert_eq!(frame.points.len(), 2);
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
