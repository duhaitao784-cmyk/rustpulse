//! 每次采集立即检测，独立于界面刷新。只跟踪当前超标的进程与指标组合。
use super::Reading;
use crate::model::{
    MAX_SAMPLE_GAP, ProcessKey, Sample, Snapshot,
    alerts::{Alert, AlertSnapshot, Leader, Metric, Notice, Report, Rules, Scope, Status},
    process_history::Readings,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

mod groups;
#[cfg(test)]
mod tests;

const MAX_FINISHED: usize = 100;
type Track = (ProcessKey, Scope, Metric);

#[derive(Clone, Copy)]
struct Target<'a> {
    key: ProcessKey,
    name: &'a str,
    members: usize,
    readings: Readings,
    covered: [bool; 2],
}

struct Streak {
    since: Instant,
    start: chrono::DateTime<chrono::FixedOffset>,
    peak: Arc<AlertSnapshot>,
    alert: Option<Alert>,
}

#[derive(Default)]
pub(super) struct Detector {
    rules: Rules,
    streaks: HashMap<Track, Streak>,
    finished: VecDeque<Alert>,
    last_id: u64,
    at: Option<Instant>,
    time: Option<String>,
    error: Option<&'static str>,
    leaders: [Option<Leader>; 2],
    group_leaders: [Option<Leader>; 2],
    dirty: bool,
}

impl Detector {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            dirty: true,
            ..Self::default()
        }
    }

    pub fn configure(&mut self, rules: Rules) {
        // 每个范围的持续时间只影响本范围。后台通知开关不改变任何连续计时。
        for (scope, leaders) in [
            (Scope::Single, &mut self.leaders),
            (Scope::Group, &mut self.group_leaders),
        ] {
            let old = self.rules.limits(scope);
            let new = rules.limits(scope);
            for metric in Metric::ALL {
                if metric.limit(new) != metric.limit(old) || new.seconds != old.seconds {
                    self.streaks.retain(|&(_, range, kind), streak| {
                        if (range, kind) != (scope, metric) {
                            return true;
                        }
                        finish(&mut self.finished, streak, Status::RuleChanged);
                        false
                    });
                    leaders[metric as usize] = None;
                }
            }
        }
        self.rules = rules;
        self.dirty = true;
    }

    pub fn take_report(&mut self) -> Option<Report> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let mut events: Vec<_> = self
            .streaks
            .values()
            .filter_map(|s| s.alert.clone())
            .collect();
        events.extend(self.finished.iter().cloned());
        // 恢复或退出时只更新状态，不让点击中的行因重排变成另一个进程。
        events.sort_unstable_by_key(|e| std::cmp::Reverse(e.id));
        Some(Report {
            rules: self.rules,
            leaders: self.leaders.clone(),
            group_leaders: self.group_leaders.clone(),
            events,
            at: self.at,
            time: self.time.clone(),
            error: self.error,
            last_id: self.last_id,
        })
    }

    pub fn observe(&mut self, reading: &Reading) -> Option<Notice> {
        self.dirty = true;
        match reading {
            Err(message) => {
                self.interrupt();
                self.error = Some(message);
                self.leaders = [None, None];
                self.group_leaders = [None, None];
                self.time = None;
                self.at = None;
                None
            }
            Ok(snapshot) => self.sample(snapshot),
        }
    }

    fn interrupt(&mut self) {
        for (_, mut streak) in self.streaks.drain() {
            finish(&mut self.finished, &mut streak, Status::Interrupted);
        }
    }

    fn sample(&mut self, snapshot: &Snapshot) -> Option<Notice> {
        let sample = &snapshot.sample;
        let at = sample.at;
        if let Some(previous) = self.at
            && (at <= previous || at.duration_since(previous) > MAX_SAMPLE_GAP)
        {
            self.interrupt();
        }
        self.at = Some(at);
        self.time = Some(sample.local_time.clone());
        self.error = None;
        let mut notice: Option<Notice> = None;
        let mut previous = std::mem::take(&mut self.streaks);
        if self.rules.single.enabled() {
            let singles = snapshot
                .processes
                .iter()
                .filter(|p| p.key.started.is_some() && p.key.pid != 0)
                .map(|p| Target {
                    key: p.key,
                    name: &p.name,
                    members: 1,
                    readings: Readings {
                        cpu_percent: p.cpu_percent.filter(|n| (0.0..=100.0).contains(n)),
                        memory_bytes: p.memory_bytes.filter(|&n| n > 0),
                        read_bytes_sec: p.read_bytes_sec.filter(|n| n.is_finite() && *n >= 0.0),
                        write_bytes_sec: p.write_bytes_sec.filter(|n| n.is_finite() && *n >= 0.0),
                    },
                    covered: [false; 2],
                });
            self.leaders = self.scan(snapshot, Scope::Single, singles, &mut previous, &mut notice);
        }
        if self.rules.group.enabled() {
            let groups = groups::targets(sample, self.rules.group, &previous);
            self.group_leaders =
                self.scan(snapshot, Scope::Group, groups, &mut previous, &mut notice);
        }
        // 仅剩未匹配的实例。组根还在但失去最后一个子进程时，单进程规则照常运行。
        for ((key, scope, _), mut streak) in previous {
            if streak.alert.is_none() {
                continue;
            }
            let current = snapshot.processes.iter().find(|p| p.key.pid == key.pid);
            let status = match current {
                Some(p) if p.key.started.is_none() => Status::Interrupted,
                Some(p) if p.key == key && scope == Scope::Group => Status::GroupEnded,
                _ => Status::Exited,
            };
            finish(&mut self.finished, &mut streak, status);
        }
        notice
    }

    fn scan<'a>(
        &mut self,
        snapshot: &Snapshot,
        scope: Scope,
        targets: impl Iterator<Item = Target<'a>>,
        previous: &mut HashMap<Track, Streak>,
        notice: &mut Option<Notice>,
    ) -> [Option<Leader>; 2] {
        let limits = self.rules.limits(scope);
        let at = snapshot.sample.at;
        let wall_at = snapshot.wall_at;
        // 只在产生快照时计算本轮该指标的组内排行，每轮每个指标至多一次。
        let mut rankings = [None, None];
        let mut leaders: [Option<(Target, f64)>; 2] = [None, None];
        for target in targets {
            for metric in Metric::ALL {
                let Some(limit) = metric.limit(limits) else {
                    continue;
                };
                let index = metric as usize;
                let key = (target.key, scope, metric);
                let prior = previous.remove(&key);
                let Some(value) = metric.reading(target.readings) else {
                    if let Some(mut streak) = prior {
                        finish(&mut self.finished, &mut streak, Status::Interrupted);
                    }
                    continue;
                };
                let leader = &mut leaders[index];
                if leader.is_none_or(|(old, high)| {
                    value > high || (value == high && target.key.pid < old.key.pid)
                }) {
                    *leader = Some((target, value));
                }
                // 被同一分支的提醒覆盖期间不累计计时，避免负载移到另一子组后
                // 把上一子组的超标时长算给父组。
                if target.covered[index] {
                    continue;
                }
                if value < limit {
                    if let Some(mut streak) = prior {
                        finish(&mut self.finished, &mut streak, Status::Recovered);
                    }
                    continue;
                }
                let mut capture = || {
                    let top = match scope {
                        Scope::Single => Vec::new(),
                        Scope::Group => rankings[index]
                            .get_or_insert_with(|| {
                                snapshot
                                    .sample
                                    .process_history
                                    .top_members_by_group(|r| metric.reading(r))
                            })
                            .remove(&target.key)
                            .unwrap_or_default(),
                    };
                    Arc::new(AlertSnapshot {
                        at,
                        wall_at,
                        value,
                        readings: target.readings,
                        members: target.members,
                        top,
                    })
                };
                // 从第一帧超限开始留峰值，即使峰值出现在达到持续时间之前。
                let mut streak = prior.unwrap_or_else(|| Streak {
                    since: at,
                    start: wall_at,
                    peak: capture(),
                    alert: None,
                });
                if value > streak.peak.value {
                    streak.peak = capture();
                }
                let duration = at.duration_since(streak.since);
                if let Some(alert) = &mut streak.alert {
                    alert.duration = duration;
                    alert.last_high = wall_at;
                    alert.peak = streak.peak.clone();
                } else if duration >= Duration::from_secs(limits.seconds.into()) {
                    self.last_id += 1;
                    let event = Alert {
                        id: self.last_id,
                        key: target.key,
                        name: target.name.into(),
                        scope,
                        metric,
                        limit,
                        seconds: limits.seconds,
                        start: streak.start,
                        trigger: if streak.peak.at == at {
                            streak.peak.clone()
                        } else {
                            capture()
                        },
                        peak: streak.peak.clone(),
                        last_high: wall_at,
                        duration,
                        status: Status::Active,
                        notification: notice
                            .as_ref()
                            .map(|batch| batch.first.notification.clone())
                            .unwrap_or_default(),
                    };
                    if self.rules.desktop {
                        match notice {
                            Some(batch) => batch.count += 1,
                            None => {
                                *notice = Some(Notice {
                                    first: event.clone(),
                                    count: 1,
                                })
                            }
                        }
                    }
                    streak.alert = Some(event);
                }
                self.streaks.insert(key, streak);
            }
        }
        Metric::ALL.map(|metric| {
            let (p, value) = leaders[metric as usize]?;
            let duration = self
                .streaks
                .get(&(p.key, scope, metric))
                .map(|s| at.duration_since(s.since));
            Some(Leader {
                name: p.name.to_owned(),
                pid: p.key.pid,
                members: p.members,
                covered: p.covered[metric as usize],
                value,
                duration,
            })
        })
    }
}

fn finish(history: &mut VecDeque<Alert>, streak: &mut Streak, status: Status) {
    if let Some(mut alert) = streak.alert.take() {
        alert.status = status;
        history.push_front(alert);
        history.truncate(MAX_FINISHED);
    }
}
