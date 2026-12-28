use crate::model::{Process, ProcessKey};
use std::cmp::Ordering;

#[derive(Default)]
pub(super) struct ProcessList {
    pub query: String,
    pub sort: Column,
    pub ascending: bool,
    pub selected: Option<ProcessKey>,
    pub visible: Vec<usize>,
    pub data: Vec<Process>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Column {
    Name,
    Pid,
    State,
    #[default]
    Cpu,
    Memory,
    Read,
    Write,
}

impl Column {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "进程名称",
            Self::Pid => "PID",
            Self::State => "状态",
            Self::Cpu => "CPU",
            Self::Memory => "内存",
            Self::Read => "读取 I/O",
            Self::Write => "写入 I/O",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Name => "进程名称",
            Self::Pid => "进程 ID",
            Self::State => "sysinfo 报告的进程状态，Windows 下可能无法区分挂起和运行",
            Self::Cpu => "占整机 CPU 的比例，按逻辑处理器数量折算",
            Self::Memory => "进程的物理内存工作集，1 MiB = 1,048,576 字节",
            Self::Read => "进程每秒读取的字节数，包括文件、网络及设备 I/O",
            Self::Write => "进程每秒写入的字节数，包括文件、网络及设备 I/O",
        }
    }

    fn compare(self, a: &Process, b: &Process, ascending: bool) -> Ordering {
        let direction = |order: Ordering| if ascending { order } else { order.reverse() };
        match self {
            Self::Name => direction(
                a.name
                    .chars()
                    .flat_map(char::to_lowercase)
                    .cmp(b.name.chars().flat_map(char::to_lowercase)),
            ),
            Self::Pid => direction(a.key.pid.cmp(&b.key.pid)),
            Self::State => direction(a.state.cmp(&b.state)),
            // 首轮还没有 CPU 差值，优先展示可读取内存的进程。
            Self::Cpu if a.cpu_percent.is_none() && b.cpu_percent.is_none() => {
                compare_metric(a.memory_bytes, b.memory_bytes, false)
            }
            Self::Cpu => compare_metric(a.cpu_percent, b.cpu_percent, ascending),
            Self::Memory => compare_metric(a.memory_bytes, b.memory_bytes, ascending),
            Self::Read => compare_metric(a.read_bytes_sec, b.read_bytes_sec, ascending),
            Self::Write => compare_metric(a.write_bytes_sec, b.write_bytes_sec, ascending),
        }
        .then_with(|| a.key.pid.cmp(&b.key.pid))
    }
}

// 缺失值在两种排序方向下都置底。
fn compare_metric<T: PartialOrd>(a: Option<T>, b: Option<T>, ascending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if ascending { order } else { order.reverse() }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

impl ProcessList {
    pub fn update(&mut self, data: Vec<Process>) {
        if let Some(key) = self.selected
            && !data.iter().any(|p| p.key == key)
        {
            self.selected = None;
        }
        self.data = data;
        self.rebuild();
    }

    pub fn sort_by(&mut self, column: Column) {
        self.ascending = if column == self.sort {
            !self.ascending
        } else {
            matches!(column, Column::Name | Column::Pid | Column::State)
        };
        self.sort = column;
        self.rebuild();
    }

    /// 只在收到新样本、搜索或排序变化时重建索引，不在鼠标移动时重复排序。
    pub fn rebuild(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.visible.clear();
        for (i, p) in self.data.iter().enumerate() {
            if query.is_empty()
                || p.name.to_lowercase().contains(&query)
                || p.key.pid.to_string().contains(&query)
            {
                self.visible.push(i);
            }
        }
        self.visible.sort_unstable_by(|&a, &b| {
            self.sort
                .compare(&self.data[a], &self.data[b], self.ascending)
        });
    }
}
