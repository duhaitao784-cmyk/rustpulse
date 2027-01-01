//! 只汇总经过历史筛选的提醒。触发日决定归属，时长采用检测器记录的实际超限时长。
#[cfg(test)]
mod tests;

use super::{Alert, Metric, RETENTION_DAYS, Scope, quiet::Category};
use chrono::{Days, NaiveDate};
use std::{collections::HashMap, sync::Arc, time::Duration};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Period {
    Today,
    Yesterday,
    Week,
    #[default]
    Month,
}

impl Period {
    pub fn dates(self, today: NaiveDate) -> (NaiveDate, NaiveDate) {
        let (first, last) = match self {
            Self::Today => (0, 0),
            Self::Yesterday => (1, 1),
            Self::Week => (6, 0),
            Self::Month => (RETENTION_DAYS as u64 - 1, 0),
        };
        (today - Days::new(first), today - Days::new(last))
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Count,
    Total,
    Longest,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Counts {
    pub cpu: usize,
    pub memory: usize,
}

impl Counts {
    pub fn total(self) -> usize {
        self.cpu + self.memory
    }

    fn add(&mut self, metric: Metric) {
        match metric {
            Metric::Cpu => self.cpu += 1,
            Metric::Memory => self.memory += 1,
        }
    }
}

pub struct Day {
    pub date: NaiveDate,
    pub counts: Counts,
}

pub struct Application {
    pub name: Arc<str>,
    pub scope: Scope,
    pub counts: Counts,
    pub muted: usize,
    pub categories: [usize; Category::ALL.len()],
    pub total: Duration,
    pub longest: Duration,
    /// 每项指标只引用峰值最高的原始提醒，点击即可打开对应的快照。
    pub peaks: [Option<Arc<Alert>>; 2],
}

impl Application {
    pub fn score(&self, sort: Sort) -> u128 {
        match sort {
            Sort::Count => self.counts.total() as u128,
            Sort::Total => self.total.as_nanos(),
            Sort::Longest => self.longest.as_nanos(),
        }
    }

    fn add(&mut self, event: &Arc<Alert>) {
        self.counts.add(event.metric);
        self.muted += usize::from(event.origin.muted);
        self.categories[event.origin.category() as usize] += 1;
        // 各次提醒可并行，累计值表示事件时长之和，不推算整机忙碌时间。
        self.total = self.total.saturating_add(event.duration);
        self.longest = self.longest.max(event.duration);
        let peak = &mut self.peaks[event.metric as usize];
        // 历史已按触发时间倒序排列，峰值相同保留最新一条。
        if peak
            .as_ref()
            .is_none_or(|old| event.peak.value > old.peak.value)
        {
            *peak = Some(event.clone());
        }
    }
}

#[derive(Default)]
pub struct Statistics {
    pub counts: Counts,
    pub apps: usize,
    pub muted: usize,
    pub categories: [usize; Category::ALL.len()],
    pub longest: Duration,
    pub days: Vec<Day>,
    pub ranking: Vec<Application>,
}

impl Statistics {
    /// 与应用规则共用完整名称和大小写处理方式。单进程、进程组分别留一行。
    pub fn build(rows: &[Arc<Alert>], period: Period, today: NaiveDate, sort: Sort) -> Self {
        let (first, last) = period.dates(today);
        let mut result = Self {
            days: first
                .iter_days()
                .take_while(|date| *date <= last)
                .map(|date| Day {
                    date,
                    counts: Counts::default(),
                })
                .collect(),
            ..Self::default()
        };
        let mut by_name: HashMap<String, [Option<Application>; 2]> = HashMap::new();
        for event in rows {
            let index = (event.trigger.wall_at.date_naive() - first).num_days();
            let Some(day) = result.days.get_mut(index as usize) else {
                continue;
            };
            day.counts.add(event.metric);
            result.counts.add(event.metric);
            result.longest = result.longest.max(event.duration);
            result.muted += usize::from(event.origin.muted);
            result.categories[event.origin.category() as usize] += 1;
            let pair = by_name.entry(event.name.to_lowercase()).or_default();
            let app = pair[event.scope as usize].get_or_insert_with(|| Application {
                name: event.name.clone(),
                scope: event.scope,
                counts: Counts::default(),
                muted: 0,
                categories: Default::default(),
                total: Duration::ZERO,
                longest: Duration::ZERO,
                peaks: Default::default(),
            });
            app.add(event);
        }
        result.apps = by_name.len();
        result.ranking = by_name.into_values().flatten().flatten().collect();
        result.sort(sort);
        result
    }

    pub fn sort(&mut self, sort: Sort) {
        // 确定性的次级顺序避免同分行在采样刷新、重启后随哈希表变化。
        self.ranking.sort_unstable_by(|a, b| {
            b.score(sort)
                .cmp(&a.score(sort))
                .then_with(|| b.counts.total().cmp(&a.counts.total()))
                .then_with(|| b.total.cmp(&a.total))
                .then_with(|| b.longest.cmp(&a.longest))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| (a.scope as u8).cmp(&(b.scope as u8)))
        });
    }
}
