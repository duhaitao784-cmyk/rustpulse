use super::{
    Usage,
    tree::{Row, Tree},
    usage::Scale,
};
use crate::model::{Process, ProcessKey};
use std::cmp::Ordering;

#[cfg(test)]
mod tests;

pub(super) struct ProcessList {
    pub query: String,
    pub tree_mode: bool,
    pub grouped: bool,
    list_order: (Column, bool),
    tree_order: (Column, bool),
    tree: Tree,
    pub selected: Option<ProcessKey>,
    pub matched: usize,
    pub visible: Vec<Row>,
    pub usage: Vec<Usage>,
    pub scale: Scale,
    pub data: Vec<Process>,
}

impl Default for ProcessList {
    fn default() -> Self {
        Self {
            query: String::new(),
            tree_mode: false,
            grouped: true,
            list_order: (Column::Cpu, false),
            tree_order: (Column::Name, true),
            tree: Tree::default(),
            selected: None,
            matched: 0,
            visible: Vec::new(),
            usage: Vec::new(),
            scale: Scale::default(),
            data: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Column {
    Name,
    Pid,
    State,
    Cpu,
    Memory,
    Read,
    Write,
}

impl Column {
    pub fn is_metric(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory | Self::Read | Self::Write)
    }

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
            Self::Cpu => {
                "占整机 CPU 的比例，按逻辑处理器数量折算\n色条与本次采样中该列最高的完整读数比较，筛选不改变比例"
            }
            Self::Memory => {
                "进程的物理内存工作集，1 MiB = 1,048,576 字节\n色条与本次采样中该列最高的完整读数比较，筛选不改变比例"
            }
            Self::Read => "进程每秒读取的字节数，包括文件、网络及设备 I/O",
            Self::Write => "进程每秒写入的字节数，包括文件、网络及设备 I/O",
        }
    }

    fn compare(self, list: &ProcessList, i: usize, j: usize, ascending: bool) -> Ordering {
        let (a, b) = (&list.data[i], &list.data[j]);
        let (left, right) = (&list.usage[i], &list.usage[j]);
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
            Self::Cpu if left.cpu.known == 0 && right.cpu.known == 0 => {
                compare_metric(left.memory.value(), right.memory.value(), false)
            }
            Self::Cpu => compare_metric(left.cpu.value(), right.cpu.value(), ascending),
            Self::Memory => compare_metric(left.memory.value(), right.memory.value(), ascending),
            Self::Read => compare_metric(left.read.value(), right.read.value(), ascending),
            Self::Write => compare_metric(left.write.value(), right.write.value(), ascending),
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

    pub fn order(&self) -> (Column, bool) {
        if self.tree_mode {
            self.tree_order
        } else {
            self.list_order
        }
    }

    pub fn selected_row(&self) -> Option<Row> {
        let key = self.selected?;
        self.visible
            .iter()
            .find(|row| self.data[row.index].key == key)
            .copied()
    }

    pub fn sort_by(&mut self, column: Column) {
        let order = if self.tree_mode {
            &mut self.tree_order
        } else {
            &mut self.list_order
        };
        let ascending = if column == order.0 {
            !order.1
        } else {
            matches!(column, Column::Name | Column::Pid | Column::State)
        };
        *order = (column, ascending);
        self.rebuild();
    }

    pub fn search_changed(&mut self) {
        self.tree.search_changed(!self.query.trim().is_empty());
        self.rebuild();
    }

    pub fn toggle(&mut self, key: ProcessKey) {
        self.tree.toggle(key);
        self.rebuild();
    }

    pub fn fold_all(&mut self, collapsed: bool) {
        self.tree.set_all(collapsed);
        self.rebuild();
    }

    /// 只在收到新样本或视图变化时重建索引，不在鼠标移动时重复排序。
    pub fn rebuild(&mut self) {
        self.usage.clear();
        if self.data.is_empty() {
            // 采集暂时失败时不丢弃折叠状态，恢复后再核对进程实例。
            self.visible.clear();
            self.scale = Scale::default();
            self.matched = 0;
            return;
        }
        self.usage.extend(self.data.iter().map(Usage::from));
        let parents = self.tree_mode.then(|| self.tree.prepare(&self.data));
        if self.grouped
            && let Some(parents) = &parents
        {
            Usage::aggregate(&mut self.usage, parents);
        }
        self.scale = Scale::new(&self.usage);
        let query = self.query.trim().to_lowercase();
        let matches: Vec<_> = self
            .data
            .iter()
            .map(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.key.pid.to_string().contains(&query)
            })
            .collect();
        self.matched = matches.iter().filter(|&&hit| hit).count();
        let (sort, ascending) = self.order();
        let mut order: Vec<_> = (0..self.data.len())
            .filter(|&i| self.tree_mode || matches[i])
            .collect();
        order.sort_unstable_by(|&a, &b| sort.compare(self, a, b, ascending));
        self.visible = if let Some(parents) = parents {
            self.tree.rows(&self.data, &parents, order, &matches)
        } else {
            order
                .into_iter()
                .map(|index| Row {
                    index,
                    ..Default::default()
                })
                .collect()
        };
    }
}
