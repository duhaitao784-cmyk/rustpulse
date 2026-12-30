//! 每次采集立即检测，独立于界面刷新。只跟踪当前超标的进程与指标组合。
use super::Reading;
use crate::model::{
    MAX_SAMPLE_GAP, Process, ProcessKey, Snapshot,
    alerts::{Alert, Leader, Metric, Notice, Report, Rules, Status},
};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

const MAX_FINISHED: usize = 100;
type Track = (ProcessKey, Metric);

struct Streak {
    since: Instant,
    peak: f64,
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
        // 单独修改一条规则或开关桌面通知，不打断另一条规则的连续计时。
        for metric in Metric::ALL {
            if metric.limit(rules) != metric.limit(self.rules)
                || rules.seconds != self.rules.seconds
            {
                self.streaks.retain(|&(_, kind), streak| {
                    if kind != metric {
                        return true;
                    }
                    finish(&mut self.finished, streak, Status::RuleChanged);
                    false
                });
                self.leaders[metric as usize] = None;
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
        let mut leaders: [Option<(&Process, f64)>; 2] = [None, None];
        for p in &snapshot.processes {
            if p.key.started.is_none() || p.key.pid == 0 {
                continue;
            }
            for metric in Metric::ALL {
                let Some(limit) = metric.limit(self.rules) else {
                    continue;
                };
                let key = (p.key, metric);
                let prior = previous.remove(&key);
                let Some(value) = reading(p, metric) else {
                    if let Some(mut streak) = prior {
                        finish(&mut self.finished, &mut streak, Status::Interrupted);
                    }
                    continue;
                };
                let leader = &mut leaders[metric as usize];
                if leader.is_none_or(|(old, high)| {
                    value > high || (value == high && p.key.pid < old.key.pid)
                }) {
                    *leader = Some((p, value));
                }
                if value < limit {
                    if let Some(mut streak) = prior {
                        finish(&mut self.finished, &mut streak, Status::Recovered);
                    }
                    continue;
                }
                let mut streak = prior.unwrap_or(Streak {
                    since: at,
                    peak: value,
                    alert: None,
                });
                streak.peak = streak.peak.max(value);
                let duration = at.duration_since(streak.since);
                if let Some(alert) = &mut streak.alert {
                    alert.duration = duration;
                    alert.peak = streak.peak;
                } else if duration >= Duration::from_secs(self.rules.seconds.into()) {
                    self.last_id += 1;
                    let event = Alert {
                        id: self.last_id,
                        key: p.key,
                        name: p.name.as_str().into(),
                        metric,
                        limit,
                        time: sample.local_time.clone(),
                        triggered: at,
                        value,
                        peak: streak.peak,
                        duration,
                        status: Status::Active,
                        notification: notice
                            .as_ref()
                            .map(|batch| batch.first.notification.clone())
                            .unwrap_or_default(),
                    };
                    if self.rules.desktop {
                        match &mut notice {
                            Some(batch) => batch.count += 1,
                            None => {
                                notice = Some(Notice {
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
        // 整个进程消失和 PID 已复用都结束原实例，不能把持续时间转给新进程。
        for ((key, _), mut streak) in previous {
            let unknown = snapshot
                .processes
                .iter()
                .any(|p| p.key.pid == key.pid && p.key.started.is_none());
            finish(
                &mut self.finished,
                &mut streak,
                if unknown {
                    Status::Interrupted
                } else {
                    Status::Exited
                },
            );
        }
        self.leaders = Metric::ALL.map(|metric| {
            let (p, value) = leaders[metric as usize]?;
            let duration = self
                .streaks
                .get(&(p.key, metric))
                .map(|s| at.duration_since(s.since));
            Some(Leader {
                name: p.name.clone(),
                pid: p.key.pid,
                value,
                duration,
            })
        });
        notice
    }
}

fn reading(p: &Process, metric: Metric) -> Option<f64> {
    match metric {
        Metric::Cpu => p
            .cpu_percent
            .filter(|n| (0.0..=100.0).contains(n))
            .map(f64::from),
        Metric::Memory => p
            .memory_bytes
            .filter(|&n| n > 0)
            .map(|n| n as f64 / 1_048_576.0),
    }
}

fn finish(history: &mut VecDeque<Alert>, streak: &mut Streak, status: Status) {
    if let Some(mut alert) = streak.alert.take() {
        alert.status = status;
        history.push_front(alert);
        history.truncate(MAX_FINISHED);
    }
}
