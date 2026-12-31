//! 进程树和每帧性能历史共用父链与汇总规则，不依赖 UI 的筛选、排序或折叠状态。
use super::Process;
use std::collections::HashMap;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Single,
    Group,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "单进程",
            Self::Group => "进程组",
        }
    }
}

/// 进程树还会用 PID 索引核对折叠状态。
pub fn prepare(data: &[Process]) -> (HashMap<u32, usize>, Vec<Option<usize>>) {
    let by_pid: HashMap<_, _> = data
        .iter()
        .enumerate()
        .map(|(i, p)| (p.key.pid, i))
        .collect();
    let parents = parents(data, &by_pid);
    (by_pid, parents)
}

fn parents(data: &[Process], by_pid: &HashMap<u32, usize>) -> Vec<Option<usize>> {
    let mut parent: Vec<_> = data
        .iter()
        .map(|p| {
            let pid = p.parent_pid?;
            if pid == 0 || pid == p.key.pid {
                return None;
            }
            let &i = by_pid.get(&pid)?;
            // 父进程可能已经退出，原 PID 被更晚启动的进程占用。
            if let (Some(start), Some(child)) = (data[i].key.started, p.key.started)
                && start > child
            {
                return None;
            }
            Some(i)
        })
        .collect();

    // 启动时间缺失时，异常的父链可能成环。固定断开环中最小 PID 的父边，
    // 保证刷新或排序后根节点不变，每个进程都能从某个根到达。
    let mut seen = vec![false; data.len()];
    let mut path: Vec<usize> = Vec::new();
    for start in 0..data.len() {
        path.clear();
        let mut next = Some(start);
        while let Some(i) = next {
            if seen[i] {
                if let Some(pos) = path.iter().position(|&node| node == i)
                    && let Some(&root) = path[pos..].iter().min_by_key(|&&node| data[node].key.pid)
                {
                    parent[root] = None;
                }
                break;
            }
            seen[i] = true;
            path.push(i);
            next = parent[i];
        }
    }
    parent
}

/// 每列独立计数，区分整组没有读数、只读到部分成员和有效的零。
#[derive(Debug, Clone, Copy)]
pub struct Total<T> {
    sum: T,
    pub known: usize,
}

impl<T: Copy + Default> Total<T> {
    fn new(value: Option<T>) -> Self {
        Self {
            sum: value.unwrap_or_default(),
            known: usize::from(value.is_some()),
        }
    }

    fn merge(&mut self, other: Self, add: impl FnOnce(T, T) -> T) {
        self.sum = add(self.sum, other.sum);
        self.known += other.known;
    }

    pub fn value(self) -> Option<T> {
        (self.known > 0).then_some(self.sum)
    }
}

/// 一个进程或其整棵子树的资源占用，原始进程读数不变。
#[derive(Debug, Clone, Copy)]
pub struct Usage {
    pub members: usize,
    pub cpu: Total<f32>,
    pub memory: Total<u64>,
    pub read: Total<f32>,
    pub write: Total<f32>,
}

impl From<&Process> for Usage {
    fn from(process: &Process) -> Self {
        let valid = |v: &f32| v.is_finite() && *v >= 0.0;
        Self {
            members: 1,
            cpu: Total::new(process.cpu_percent.filter(valid)),
            memory: Total::new(process.memory_bytes),
            read: Total::new(process.read_bytes_sec.filter(valid)),
            write: Total::new(process.write_bytes_sec.filter(valid)),
        }
    }
}

impl Usage {
    fn merge(&mut self, other: Self) {
        let add = |a: f32, b: f32| (a + b).min(f32::MAX);
        self.members += other.members;
        self.cpu.merge(other.cpu, add);
        self.memory.merge(other.memory, u64::saturating_add);
        self.read.merge(other.read, add);
        self.write.merge(other.write, add);
    }

    /// 使用已断环的父链，从叶子向上累加。每条边只合并一次，深链也不需要递归。
    pub fn aggregate(rows: &mut [Self], parents: &[Option<usize>]) {
        let mut pending = vec![0usize; rows.len()];
        for &parent in parents.iter().flatten() {
            pending[parent] += 1;
        }
        let mut ready: Vec<_> = (0..rows.len()).filter(|&i| pending[i] == 0).collect();
        while let Some(i) = ready.pop() {
            if let Some(parent) = parents[i] {
                rows[parent].merge(rows[i]);
                pending[parent] -= 1;
                if pending[parent] == 0 {
                    ready.push(parent);
                }
            }
        }
    }
}
