use super::{Clock, Observation};
use crate::model::lifecycle::{Exit, Parent, RETAIN_EXITED, Record, Report};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, SystemTime},
};

struct Active {
    record: Arc<Record>,
    sequence: Option<u64>,
    clock: Option<Clock>,
    round: u64,
}

impl Active {
    fn matches(&self, entry: &Observation) -> bool {
        if let (Some(old), Some(new)) = (self.sequence, entry.sequence) {
            return old == new;
        }
        if let (Some(old), Some(new)) = (self.record.started, entry.started) {
            return old == new;
        }
        self.record.name.as_ref() == entry.name
            && self.record.parent.as_ref().map(|p| p.pid) == entry.parent_pid()
    }
}

#[derive(Default)]
pub(super) struct Ledger {
    active: HashMap<u32, Active>,
    finished: VecDeque<Arc<Record>>,
    since: Option<SystemTime>,
    next_id: u64,
    round: u64,
    discarded: u64,
    error: Option<&'static str>,
    dirty: bool,
    #[cfg(windows)]
    pub(super) missing_start: bool,
}

impl Ledger {
    pub fn fail(&mut self, message: &'static str) {
        // 漏采不是全机进程同时退出。保留原句柄和上一轮完整数据，等下一次成功对账。
        self.dirty |= self.error != Some(message);
        self.error = Some(message);
    }

    pub fn reconcile(
        &mut self,
        processes: Vec<Observation>,
        now: SystemTime,
        capture: impl Fn(u32) -> Option<Clock>,
    ) {
        if processes.iter().all(|p| p.pid == 0) {
            self.fail("进程快照为空，正在重试");
            return;
        }
        self.round += 1;
        self.dirty |= self.error.take().is_some();
        let initial = self.since.is_none();
        self.since.get_or_insert(now);
        let mut added = Vec::new();
        for entry in processes {
            let pid = entry.pid;
            if pid == 0 {
                continue;
            }
            // 枚举和打开句柄之间可能发生 PID 复用。拒绝快照之后启动的实例。
            let current = || capture(pid).filter(|c| c.created <= now);
            let clock = if let Some(previous) = self.active.get_mut(&pid)
                && previous.matches(&entry)
            {
                if entry.sequence.is_some() || !previous.clock.as_ref().is_some_and(Clock::finished)
                {
                    previous.round = self.round;
                    continue;
                }
                // Tool Help 快照可能仍包含刚退出的进程。只有查到不同的创建时间
                // 才将同名、同父、同 PID 的条目视为新实例，避免重复记录这次退出。
                let replacement = current().filter(|c| Some(c.created) != previous.record.started);
                if replacement.is_none() {
                    self.finish(pid, now);
                    continue;
                }
                replacement
            } else {
                current()
            };
            self.finish(pid, now);
            self.next_id += 1;
            let started = clock.as_ref().map(|c| c.created).or(entry.started);
            #[cfg(windows)]
            if started.is_none() {
                self.missing_start = true;
            }
            let parent = entry.parent_pid().map(|pid| Parent {
                pid,
                instance: None,
            });
            let record = Arc::new(Record {
                id: self.next_id,
                pid,
                name: entry.name.into(),
                parent,
                started,
                first_seen: now,
                exited: None,
                initial,
            });
            self.active.insert(
                pid,
                Active {
                    record,
                    sequence: entry.sequence,
                    clock,
                    round: self.round,
                },
            );
            added.push(pid);
            self.dirty = true;
        }

        let missing: Vec<_> = self
            .active
            .iter()
            .filter_map(|(&pid, item)| (item.round != self.round).then_some(pid))
            .collect();
        for pid in missing {
            self.finish(pid, now);
        }
        // 必须先完成整批插入和退出，父子进程在系统快照中的先后顺序没有保证。
        for pid in added {
            if let Some(parent) = self.find_parent(&self.active[&pid].record) {
                let current = self.active.get_mut(&pid).unwrap();
                Arc::make_mut(&mut current.record).parent = Some(parent);
            }
        }
    }

    #[cfg(windows)]
    pub fn unresolved(&self) -> HashMap<u32, u64> {
        self.active
            .iter()
            .filter_map(|(&pid, a)| a.record.started.is_none().then_some((pid, a.record.id)))
            .collect()
    }

    #[cfg(windows)]
    pub fn resolve(&mut self, births: HashMap<u64, SystemTime>) {
        // 只给发起查询时的原实例补充数据。新进程不可能早于旧实例的首次观测时间创建。
        let mut changed = false;
        for record in self
            .active
            .values_mut()
            .map(|a| &mut a.record)
            .chain(&mut self.finished)
        {
            if let Some(&birth) = births.get(&record.id)
                && record.started.is_none()
                && birth <= record.first_seen
            {
                Arc::make_mut(record).started = Some(birth);
                changed = true;
            }
        }
        if !changed {
            return;
        }
        self.dirty = true;
        // 子进程也可能在补查完成前已经退出。已确认的亲缘关系不会被改写。
        let mut parents: HashMap<_, _> = self
            .active
            .values()
            .map(|a| &a.record)
            .chain(&self.finished)
            .filter(|r| r.parent.as_ref().is_some_and(|p| p.instance.is_none()))
            .filter_map(|r| Some((r.id, self.find_parent(r)?)))
            .collect();
        for record in self
            .active
            .values_mut()
            .map(|a| &mut a.record)
            .chain(&mut self.finished)
        {
            if let Some(parent) = parents.remove(&record.id) {
                Arc::make_mut(record).parent = Some(parent);
            }
        }
    }

    fn find_parent(&self, child: &Record) -> Option<Parent> {
        let pid = child.parent.as_ref()?.pid;
        let birth = child.started?;
        // 当前同号进程启动太晚时，尝试本轮已经退出且生命周期覆盖子进程诞生时刻的实例。
        let running = self
            .active
            .get(&pid)
            .map(|a| &a.record)
            .filter(|p| p.started.unwrap_or(p.first_seen) <= birth);
        let parent = running.or_else(|| {
            self.finished.iter().find(|p| {
                p.pid == pid
                    && p.started.unwrap_or(p.first_seen) <= birth
                    && p.exited.is_some_and(|e| e.exact && birth <= e.at)
            })
        })?;
        Some(Parent {
            pid,
            instance: Some((parent.id, parent.name.clone())),
        })
    }

    fn finish(&mut self, pid: u32, now: SystemTime) {
        let Some(mut old) = self.active.remove(&pid) else {
            return;
        };
        let exit = old.clock.as_ref().and_then(Clock::exited);
        Arc::make_mut(&mut old.record).exited = Some(Exit {
            at: exit.unwrap_or(now),
            exact: exit.is_some(),
        });
        self.finished.push_front(old.record);
        if self.finished.len() > RETAIN_EXITED {
            self.finished.pop_back();
            self.discarded += 1;
        }
        self.dirty = true;
    }

    pub fn take_report(&mut self, interval: Duration) -> Option<Report> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let rows = self
            .active
            .values()
            .map(|i| i.record.clone())
            .chain(self.finished.iter().cloned())
            .collect();
        Some(Report {
            rows,
            since: self.since,
            interval,
            error: self.error,
            discarded: self.discarded,
        })
    }
}
