//! 每次采集立即检测，独立于界面刷新。只跟踪当前超标的进程与指标组合。
use super::Reading;
use crate::model::{
    MAX_SAMPLE_GAP, ProcessKey, Sample, Snapshot,
    alerts::{
        Alert, AlertSnapshot, Effective, Leader, Metric, Notice, Origin, Report, Rules, Scope,
        Status,
        quiet::{Suppression, cooling},
    },
    process_history::Readings,
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) mod archive;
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
    rule: Effective,
    covered: [bool; 2],
}

struct Streak {
    name: Arc<str>,
    since: Instant,
    start: chrono::DateTime<chrono::FixedOffset>,
    peak: Arc<AlertSnapshot>,
    alert: Option<Alert>,
}

impl Streak {
    fn matches_name(&self, name: &str) -> bool {
        self.name.as_ref() == name || self.name.to_lowercase() == name.to_lowercase()
    }
}

#[derive(Default)]
pub(super) struct Detector {
    rules: Rules,
    /// 只跟踪启用了冷却且已放行过的应用。不同 PID 共用窗口，指标与范围分别计时。
    notified: HashMap<(String, Scope, Metric), Instant>,
    streaks: HashMap<Track, Streak>,
    log: archive::Log,
    last_id: u64,
    muted_count: u64,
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
        // 逐条比较实际生效的阈值，静音、后台通知及其他应用的编辑都不打断计时。
        let changed = |name: &str, scope: Scope, metric: Metric| {
            let old = self.rules.effective(name, scope).limits;
            let new = rules.effective(name, scope).limits;
            metric.limit(old) != metric.limit(new) || old.seconds != new.seconds
        };
        self.streaks.retain(|&(_, scope, metric), streak| {
            if changed(&streak.name, scope, metric) {
                finish(&mut self.log, streak, Status::RuleChanged);
                return false;
            }
            true
        });
        for (scope, leaders) in [
            (Scope::Single, &mut self.leaders),
            (Scope::Group, &mut self.group_leaders),
        ] {
            for metric in Metric::ALL {
                let leader = &mut leaders[metric as usize];
                if leader
                    .as_ref()
                    .is_some_and(|l| changed(&l.name, scope, metric))
                {
                    *leader = None;
                }
            }
        }
        self.notified.retain(|(name, scope, metric), _| {
            let old = self.rules.effective(name, *scope).cooldown_minutes;
            let next = rules.effective(name, *scope);
            next.cooldown_minutes > 0
                && old == next.cooldown_minutes
                && !changed(name, *scope, *metric)
        });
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
        events.extend(self.log.recent.iter().cloned());
        // 恢复或退出时只更新状态，不让点击中的行因重排变成另一个进程。
        events.sort_unstable_by_key(|e| std::cmp::Reverse(e.id));
        Some(Report {
            rules: self.rules.clone(),
            leaders: self.leaders.clone(),
            group_leaders: self.group_leaders.clone(),
            events,
            at: self.at,
            time: self.time.clone(),
            error: self.error,
            last_id: self.last_id,
            muted_count: self.muted_count,
            archive: self.log.archive.clone(),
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
            finish(&mut self.log, &mut streak, Status::Interrupted);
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
        let rules = self.rules.clone();
        if rules.scope_enabled(Scope::Single) {
            let singles = snapshot
                .processes
                .iter()
                .filter(|p| p.key.started.is_some() && p.key.pid != 0)
                .map(|p| Target {
                    key: p.key,
                    name: &p.name,
                    rule: rules.effective(&p.name, Scope::Single),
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
        if rules.scope_enabled(Scope::Group) {
            let groups = groups::targets(sample, &rules, &previous);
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
            finish(&mut self.log, &mut streak, status);
        }
        notice
    }

    /// 只在新事件触发时决定一次。静音不占用冷却窗口，抑制也不改变起点。
    fn trigger_origin(
        &mut self,
        target: &Target<'_>,
        scope: Scope,
        metric: Metric,
        snapshot: &Snapshot,
    ) -> Origin {
        let mut origin = target.rule.origin;
        if origin.muted {
            return origin;
        }
        if let Some(snooze) = self
            .rules
            .snoozes
            .find(target.name, scope, snapshot.wall_at.to_utc())
        {
            origin.suppress(snooze.reason());
            return origin;
        }
        let minutes = target.rule.cooldown_minutes;
        if minutes > 0 {
            let key = (target.name.to_lowercase(), scope, metric);
            let at = snapshot.sample.at;
            let elapsed = self
                .notified
                .get(&key)
                .and_then(|last| at.checked_duration_since(*last));
            if elapsed.is_some_and(|time| cooling(minutes, time)) {
                origin.suppress(Suppression::Cooldown(minutes));
            } else {
                self.notified.insert(key, at);
            }
        }
        origin
    }

    fn scan<'a>(
        &mut self,
        snapshot: &Snapshot,
        scope: Scope,
        targets: impl Iterator<Item = Target<'a>>,
        previous: &mut HashMap<Track, Streak>,
        notice: &mut Option<Notice>,
    ) -> [Option<Leader>; 2] {
        let at = snapshot.sample.at;
        let wall_at = snapshot.wall_at;
        // 只在产生快照时计算本轮该指标的组内排行，每轮每个指标至多一次。
        let mut rankings = [None, None];
        let mut leaders: [Option<(Target, f64)>; 2] = [None, None];
        for target in targets {
            let limits = target.rule.limits;
            for metric in Metric::ALL {
                let index = metric as usize;
                let key = (target.key, scope, metric);
                // 即使实例标识没变，名称变化后也不能沿用另一应用的计时和快照。
                let mut prior = previous.remove(&key);
                if let Some(streak) = &mut prior
                    && !streak.matches_name(target.name)
                {
                    finish(&mut self.log, streak, Status::Interrupted);
                    prior = None;
                }
                let Some(limit) = metric.limit(limits) else {
                    continue;
                };
                let Some(value) = metric.reading(target.readings) else {
                    if let Some(mut streak) = prior {
                        finish(&mut self.log, &mut streak, Status::Interrupted);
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
                        finish(&mut self.log, &mut streak, Status::Recovered);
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
                        at: Some(at),
                        wall_at,
                        value,
                        readings: target.readings,
                        members: target.members,
                        top,
                    })
                };
                // 从第一帧超限开始留峰值，即使峰值出现在达到持续时间之前。
                let mut streak = prior.unwrap_or_else(|| Streak {
                    name: target.name.into(),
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
                    self.log.changed = true;
                    let origin = self.trigger_origin(&target, scope, metric, snapshot);
                    let notify = self.rules.desktop && !origin.muted;
                    self.muted_count += u64::from(origin.muted);
                    let event = Alert {
                        id: self.last_id,
                        key: target.key,
                        name: streak.name.clone(),
                        scope,
                        origin,
                        metric,
                        limit,
                        seconds: limits.seconds,
                        start: streak.start,
                        trigger: if streak.peak.at == Some(at) {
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
                            .filter(|_| notify)
                            .map(|batch| batch.first.notification.clone())
                            .unwrap_or_default(),
                    };
                    if notify {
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

fn finish(history: &mut archive::Log, streak: &mut Streak, status: Status) {
    if let Some(mut alert) = streak.alert.take() {
        alert.status = status;
        history.push(alert);
    }
}
