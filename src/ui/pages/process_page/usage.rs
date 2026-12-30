use crate::model::Process;

/// 每列独立计数，区分整组没有读数、只读到部分成员和有效的零。
#[derive(Clone, Copy)]
pub(super) struct Total<T> {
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

    pub fn format(self, members: usize, format: fn(Option<T>) -> String) -> String {
        let mut text = format(self.value());
        if self.known > 0 && self.known < members {
            text.push('*');
        }
        text
    }
}

/// 仅用于进程表的显示和排序。原始快照始终保留单进程读数。
#[derive(Clone, Copy)]
pub(super) struct Usage {
    pub members: usize,
    pub cpu: Total<f32>,
    pub memory: Total<u64>,
    pub read: Total<f32>,
    pub write: Total<f32>,
}

impl From<&Process> for Usage {
    fn from(process: &Process) -> Self {
        Self {
            members: 1,
            cpu: Total::new(process.cpu_percent),
            memory: Total::new(process.memory_bytes),
            read: Total::new(process.read_bytes_sec),
            write: Total::new(process.write_bytes_sec),
        }
    }
}

impl Usage {
    fn merge(&mut self, other: Self) {
        self.members += other.members;
        self.cpu.merge(other.cpu, std::ops::Add::add);
        self.memory.merge(other.memory, u64::saturating_add);
        self.read.merge(other.read, std::ops::Add::add);
        self.write.merge(other.write, std::ops::Add::add);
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
