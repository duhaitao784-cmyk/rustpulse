use crate::model::{Process, ProcessKey};
use std::collections::{HashMap, HashSet};

/// 指向当前快照的行。连接线只需记录屏幕能画下的层级，遍历本身不限制深度。
#[derive(Clone, Copy, Default)]
pub(super) struct Row {
    pub index: usize,
    pub depth: usize,
    pub guides: u32,
    pub children: usize,
    pub expanded: bool,
    pub context: bool,
}

#[derive(Default)]
pub(super) struct Tree {
    normal: Folds,
    search: Option<Folds>,
}

impl Tree {
    fn active(&mut self) -> &mut Folds {
        self.search.as_mut().unwrap_or(&mut self.normal)
    }

    pub fn search_changed(&mut self, searching: bool) {
        self.search = searching.then(Folds::default);
    }

    pub fn set_all(&mut self, collapsed: bool) {
        let folds = self.active();
        folds.collapsed = collapsed;
        folds.exceptions.clear();
    }

    pub fn toggle(&mut self, key: ProcessKey) {
        let exceptions = &mut self.active().exceptions;
        if !exceptions.remove(&key) {
            exceptions.insert(key);
        }
    }
}

// “全部折叠”也适用于下一次采样出现的分支，只有手动切换的实例需要单独保存。
#[derive(Default)]
struct Folds {
    collapsed: bool,
    exceptions: HashSet<ProcessKey>,
}

impl Folds {
    fn is_collapsed(&self, key: ProcessKey) -> bool {
        self.collapsed ^ self.exceptions.contains(&key)
    }

    fn retain_live(&mut self, by_pid: &HashMap<u32, usize>, data: &[Process]) {
        self.exceptions
            .retain(|key| by_pid.get(&key.pid).is_some_and(|&i| data[i].key == *key));
    }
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

impl Tree {
    /// 汇总与显示共用同一份父子关系，避免 PID 复用或断环后两者归属不一致。
    pub fn prepare(&mut self, data: &[Process]) -> Vec<Option<usize>> {
        let by_pid: HashMap<_, _> = data
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.pid, i))
            .collect();
        self.normal.retain_live(&by_pid, data);
        if let Some(search) = &mut self.search {
            search.retain_live(&by_pid, data);
        }
        parents(data, &by_pid)
    }

    /// 先按表头顺序分配到各自的兄弟列表，再以深度优先顺序生成虚拟滚动行。
    /// 搜索时只保留命中项和到达它的路径，公共祖先只标记一次。
    pub fn rows(
        &mut self,
        data: &[Process],
        parent: &[Option<usize>],
        order: Vec<usize>,
        matches: &[bool],
    ) -> Vec<Row> {
        let active = self.active();
        let mut included = vec![false; data.len()];
        for (i, &matched) in matches.iter().enumerate() {
            if matched {
                let mut next = Some(i);
                while let Some(node) = next {
                    if included[node] {
                        break;
                    }
                    included[node] = true;
                    next = parent[node];
                }
            }
        }
        let mut children = vec![Vec::new(); data.len()];
        let mut stack = Vec::new();
        for i in order {
            if included[i] {
                if let Some(p) = parent[i] {
                    children[p].push(i);
                } else {
                    stack.push((i, 0, 0u32));
                }
            }
        }
        stack.reverse();
        let mut visible = Vec::with_capacity(data.len());
        while let Some((index, depth, guides)) = stack.pop() {
            let group = &children[index];
            let expanded = !group.is_empty() && !active.is_collapsed(data[index].key);
            visible.push(Row {
                index,
                depth,
                guides,
                expanded,
                children: group.len(),
                context: !matches[index],
            });
            if expanded {
                for (pos, &child) in group.iter().enumerate().rev() {
                    // 最低位始终指向直接父节点，过深时仅保留最近几级连接线。
                    let lines = (guides << 1) | u32::from(pos + 1 < group.len());
                    stack.push((child, depth + 1, lines));
                }
            }
        }
        visible
    }
}
