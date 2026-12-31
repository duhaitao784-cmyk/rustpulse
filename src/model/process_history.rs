//! 每帧保存进程实例、自身读数、当时的子树范围及合计。只有身份可核实的实例能跨帧查询。
pub mod summary;

use super::{
    Process, ProcessKey, Sample,
    process_group::{self, Usage},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::Instant,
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

/// 同一帧中 [start, start + usage.members) 即为该组的范围，可用于判断组间嵌套。
pub struct GroupSample<'a> {
    pub key: ProcessKey,
    pub name: &'a str,
    pub start: usize,
    pub usage: Group,
}

/// 只查找原实例。调用方可以从已检查的最后一帧继续，避免悬停期间反复扫描。
pub fn points(
    history: &VecDeque<Sample>,
    key: ProcessKey,
    after: Option<Instant>,
) -> impl Iterator<Item = SamplePoint> + '_ {
    let start = history.partition_point(|s| Some(s.at) <= after);
    history.range(start..).filter_map(move |sample| {
        sample
            .process_history
            .sample_point(key, sample.at, &sample.local_time)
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

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Readings {
    pub cpu_percent: Option<f32>,
    pub memory_bytes: Option<u64>,
    pub read_bytes_sec: Option<f32>,
    pub write_bytes_sec: Option<f32>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub key: ProcessKey,
    pub name: Arc<str>,
    pub readings: Readings,
}

#[derive(Debug)]
struct Identity {
    key: ProcessKey,
    name: Arc<str>,
}

// 历史中每个进程最多保留约 600 份读数。用 NaN 在帧内标记缺测的浮点数，
// 查询时还原成 Option，既保留有效的零，也避免为每项额外存储标志位。
#[derive(Debug)]
struct Point {
    identity: Arc<Identity>,
    preorder: u32,
    cpu_percent: f32,
    memory_bytes: Option<u64>,
    read_bytes_sec: f32,
    write_bytes_sec: f32,
}

impl Point {
    fn member(&self) -> Member {
        Member {
            key: self.identity.key,
            name: self.identity.name.clone(),
            readings: self.readings(),
        }
    }

    fn readings(&self) -> Readings {
        let valid = |v: f32| (v.is_finite() && v >= 0.0).then_some(v);
        Readings {
            cpu_percent: valid(self.cpu_percent),
            memory_bytes: self.memory_bytes,
            read_bytes_sec: valid(self.read_bytes_sec),
            write_bytes_sec: valid(self.write_bytes_sec),
        }
    }
}

// 规范化后的父链已断环。深度优先编号让任意子树占用连续的区间，
// 无需为每层祖先保存一份成员列表，也不必在查询时重建进程树。
fn preorder(parents: &[Option<usize>]) -> Vec<u32> {
    let mut children = vec![Vec::new(); parents.len()];
    let mut stack = Vec::new();
    for (i, &parent) in parents.iter().enumerate() {
        if let Some(parent) = parent {
            children[parent].push(i);
        } else {
            stack.push(i);
        }
    }
    let mut positions = vec![0; parents.len()];
    let mut next = 0;
    while let Some(i) = stack.pop() {
        positions[i] = next;
        next += 1;
        stack.append(&mut children[i]);
    }
    positions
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

#[derive(Debug, Default, Clone)]
pub struct Frame {
    points: Arc<[Point]>,
    groups: Arc<[GroupPoint]>,
}

impl Frame {
    pub fn capture(processes: &[Process]) -> Self {
        Self::default().capture_next(processes)
    }

    /// 只从前一帧复用未变的名称与身份。新帧不引用旧帧，记录过期后可独立释放。
    pub fn capture_next(&self, processes: &[Process]) -> Self {
        // 与实时进程树一致，未核实身份的后代仍参与本帧合计，但不能单独查询。
        let (_, parents) = process_group::prepare(processes);
        let mut usage: Vec<_> = processes.iter().map(Usage::from).collect();
        Usage::aggregate(&mut usage, &parents);
        let positions = preorder(&parents);
        let mut order: Vec<_> = (0..processes.len()).collect();
        order.sort_unstable_by_key(|&i| processes[i].key.pid);
        let mut points = Vec::with_capacity(order.len());
        let mut groups = Vec::new();
        for i in order {
            let p = &processes[i];
            if p.key.started.is_some() && usage[i].members > 1 {
                groups.push(GroupPoint::new(points.len(), usage[i]));
            }
            let identity = match self.find(p.key) {
                Some(old) if old.identity.name.as_ref() == p.name => old.identity.clone(),
                _ => Arc::new(Identity {
                    key: p.key,
                    name: Arc::from(p.name.as_str()),
                }),
            };
            points.push(Point {
                identity,
                preorder: positions[i],
                cpu_percent: p.cpu_percent.unwrap_or(f32::NAN),
                memory_bytes: p.memory_bytes,
                read_bytes_sec: p.read_bytes_sec.unwrap_or(f32::NAN),
                write_bytes_sec: p.write_bytes_sec.unwrap_or(f32::NAN),
            });
        }
        Self {
            points: points.into(),
            groups: groups.into(),
        }
    }

    /// 沿用捕获时的读数，后台提醒不需要再遍历每个组的全部成员。
    pub fn groups(&self) -> impl Iterator<Item = GroupSample<'_>> {
        self.groups.iter().map(|group| {
            let root = &self.points[group.index];
            GroupSample {
                key: root.identity.key,
                name: &root.identity.name,
                start: root.preorder as usize,
                usage: group.expand(),
            }
        })
    }

    fn group(&self, key: ProcessKey) -> Option<Group> {
        key.started?;
        let i = self
            .groups
            .binary_search_by_key(&key.pid, |group| self.points[group.index].identity.key.pid)
            .ok()?;
        let group = &self.groups[i];
        (self.points[group.index].identity.key == key).then(|| group.expand())
    }

    fn find(&self, key: ProcessKey) -> Option<&Point> {
        let i = self
            .points
            .binary_search_by_key(&key.pid, |p| p.identity.key.pid)
            .ok()?;
        let point = &self.points[i];
        (point.identity.key == key).then_some(point)
    }

    pub fn get(&self, key: ProcessKey) -> Option<Readings> {
        key.started?;
        Some(self.find(key)?.readings())
    }

    pub fn sample_point(&self, key: ProcessKey, at: Instant, time: &str) -> Option<SamplePoint> {
        Some(SamplePoint {
            readings: self.get(key)?,
            group: self.group(key),
            at,
            time: time.to_owned(),
        })
    }

    /// 按当帧的父子关系提取本进程和全部后代，每项只取成员自身的读数。
    pub fn members(&self, root: ProcessKey) -> Vec<Member> {
        let Some(point) = self.find(root).filter(|_| root.started.is_some()) else {
            return Vec::new();
        };
        let count = self.group(root).map_or(1, |g| g.members);
        let start = point.preorder as usize;
        let range = start..start + count;
        let mut members = Vec::with_capacity(count);
        for p in self
            .points
            .iter()
            .filter(|p| range.contains(&(p.preorder as usize)))
        {
            members.push(p.member());
        }
        members
    }

    /// 同一采样中多层组可能同时刷新峰值。按子树自底向上合并前五名，
    /// 子组中未入榜的成员也不可能进入父组前五，深链无需反复展开整棵子树。
    pub fn top_members_by_group(
        &self,
        score: impl Fn(Readings) -> Option<f64>,
    ) -> HashMap<ProcessKey, Vec<Member>> {
        let mut order = vec![(0, 1); self.points.len()];
        for (i, point) in self.points.iter().enumerate() {
            order[point.preorder as usize].0 = i;
        }
        for group in self.groups.iter() {
            order[self.points[group.index].preorder as usize].1 = group.members as usize;
        }
        let mut result = HashMap::with_capacity(self.groups.len());
        let mut candidates = Vec::new();
        for (start, (index, count)) in order.into_iter().enumerate().rev() {
            let point = &self.points[index];
            if let Some(value) = score(point.readings()) {
                candidates.push((start, value, point));
            }
            if count == 1 {
                continue;
            }
            // 每个已合并的分支都使用自己的起点作标记，栈尾恰好是当前子树。
            let first = candidates.partition_point(|(pos, _, _)| *pos >= start + count);
            candidates[first..].sort_unstable_by(|a, b| {
                b.1.total_cmp(&a.1)
                    .then(a.2.identity.key.pid.cmp(&b.2.identity.key.pid))
            });
            candidates.truncate(first + super::history::LIMIT);
            let top = candidates[first..]
                .iter_mut()
                .map(|(pos, _, p)| {
                    *pos = start;
                    p.member()
                })
                .collect();
            result.insert(point.identity.key, top);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProcessState, history::Rankings};
    use std::time::{Duration, SystemTime};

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
    fn members_use_the_original_subtree_and_individual_values_even_across_pid_reuse() {
        let root = process(8);
        let mut middle = child(2, 8);
        middle.name = "old.exe".into();
        let leaf = child(3, 2);
        let sibling = child(1, 8);
        let frame = Frame::capture(&[
            leaf.clone(),
            root.clone(),
            process(5),
            child(6, 5),
            middle.clone(),
            sibling,
        ]);
        let copy = frame.clone();
        assert!(Arc::ptr_eq(&frame.points, &copy.points));
        assert!(Arc::ptr_eq(&frame.groups, &copy.groups));
        let mut reused = middle.clone();
        reused.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(100));
        reused.name = "new.exe".into();
        reused.cpu_percent = Some(88.0);
        let later = frame.capture_next(&[reused.clone(), root.clone(), leaf.clone()]);
        let current = later.members(root.key);
        // 更早启动的 PID 3 不属于复用 PID 的新进程。
        assert_eq!(current.len(), 2);
        assert_eq!(current[0].name.as_ref(), "new.exe");
        assert_eq!(current[0].readings.cpu_percent, Some(88.0));
        assert!(later.members(middle.key).is_empty());
        assert!(frame.members(reused.key).is_empty());

        drop(frame);
        let rows = copy.members(root.key);
        assert_eq!(
            rows.iter().map(|m| m.key.pid).collect::<Vec<_>>(),
            [1, 2, 3, 8]
        );
        assert_eq!(rows[1].name.as_ref(), "old.exe");
        assert_eq!(rows[1].readings.cpu_percent, Some(2.0));
        assert_eq!(rows[3].readings.cpu_percent, Some(8.0));
        assert_eq!(copy.members(middle.key).len(), 2);
        assert_eq!(copy.members(leaf.key).len(), 1);
        assert_eq!(copy.members(process(5).key).len(), 2);
        assert!(Arc::ptr_eq(&rows[3].name, &current[1].name));
    }

    #[test]
    fn identity_reuse_does_not_pin_previous_frames_or_replace_older_names() {
        let mut p = process(1);
        let first = Frame::capture(std::slice::from_ref(&p));
        let second = first.capture_next(std::slice::from_ref(&p));
        assert_eq!(Arc::strong_count(&first.points), 1);
        assert!(Arc::ptr_eq(
            &first.points[0].identity,
            &second.points[0].identity
        ));
        p.name = "renamed.exe".into();
        let third = second.capture_next(std::slice::from_ref(&p));
        assert_eq!(third.members(p.key)[0].name.as_ref(), "renamed.exe");
        assert_eq!(second.members(p.key)[0].name.as_ref(), "worker.exe");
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
        let rows = frame.members(root.key);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].key, unknown.key);
        assert_eq!(rows[0].readings.cpu_percent, None);
        assert_eq!(rows[0].readings.write_bytes_sec, Some(0.0));
        assert_eq!(rows[1].readings.read_bytes_sec, None);
        assert!(frame.members(unknown.key).is_empty());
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
            assert_eq!(frame.members(process(2).key).len(), 2);
            assert_eq!(frame.members(process(3).key).len(), 1);
            data.reverse();
        }
    }

    #[test]
    fn bounded_rankings_match_full_subtree_sort_even_with_ties_and_unverified_parents() {
        let mut rows: Vec<_> = (1..=360)
            .rev()
            .map(|pid| {
                let mut p = child(pid, pid / 3);
                p.cpu_percent = (pid % 7 != 0).then_some((pid % 11) as f32);
                if pid % 13 == 0 {
                    p.key.started = None;
                }
                p
            })
            .collect();
        for _ in 0..3 {
            rows.rotate_left(29);
            let frame = Frame::capture(&rows);
            let score = |r: Readings| r.cpu_percent.map(f64::from);
            let tops = frame.top_members_by_group(score);
            assert_eq!(tops.len(), frame.groups.len());
            for group in frame.groups() {
                let mut all = frame.members(group.key);
                all.retain(|m| score(m.readings).is_some());
                all.sort_by(|a, b| {
                    score(b.readings)
                        .partial_cmp(&score(a.readings))
                        .unwrap()
                        .then(a.key.pid.cmp(&b.key.pid))
                });
                let keys = |rows: &[Member]| rows.iter().map(|m| m.key).collect::<Vec<_>>();
                assert_eq!(keys(&tops[&group.key]), keys(&all[..5.min(all.len())]));
            }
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
        assert_eq!(frame.members(process(2).key).len(), 9_999);
        let top = frame.top_members_by_group(|r| r.memory_bytes.map(|n| n as f64));
        assert_eq!(top.len(), 9999);
        assert_eq!(top[&process(1).key][4].key.pid, 9996);
        assert_eq!(top[&process(9999).key].len(), 2);
        assert!(std::mem::size_of::<Point>() <= 40);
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
        assert!(frame.members(data[0].key).is_empty());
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
