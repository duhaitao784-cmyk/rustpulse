//! 在原始进程采样合并前累计日报，和界面刷新、性能曲线的十分钟窗口相互独立。
mod bucket;
mod store;
#[cfg(test)]
mod tests;

use super::Reading;
use crate::model::{
    MAX_SAMPLE_GAP, ProcessKey, Snapshot,
    daily::{Day, Report, Summary},
};
use bucket::{Bucket, Interval};
use chrono::{DateTime, FixedOffset, Local, NaiveDate, Timelike};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
    time::{Duration, Instant},
};
use store::Store;

#[derive(Default)]
pub(super) struct Slot {
    pub report: Option<Report>,
    pub save: Option<bool>,
}

struct Baseline {
    at: Instant,
    wall: DateTime<FixedOffset>,
    cpu: HashMap<ProcessKey, u64>,
}

#[derive(Default)]
struct Book {
    days: BTreeMap<NaiveDate, Bucket>,
    baseline: Option<Baseline>,
}

impl Book {
    fn restore(data: Summary) -> Self {
        let mut book = Self::default();
        for day in [Some(data.today), data.yesterday].into_iter().flatten() {
            book.days.insert(day.date, Bucket::restore(day));
        }
        book
    }

    fn shift(&mut self, date: NaiveDate) {
        self.days
            .retain(|&d, _| d == date || Some(d) == date.pred_opt());
    }

    fn summary(&self, today: NaiveDate) -> Summary {
        let day = |date| self.days.get(&date).map(|b| b.summary(date));
        Summary {
            today: day(today).unwrap_or_else(|| Day {
                date: today,
                ..Default::default()
            }),
            yesterday: today.pred_opt().and_then(day),
        }
    }

    fn record(&mut self, snapshot: &Snapshot) {
        let wall = snapshot.wall_at;
        let date = wall.date_naive();
        self.shift(date);
        let at = snapshot.sample.at;
        let cpu = snapshot
            .processes
            .iter()
            .filter(|p| p.key.started.is_some())
            .map(|p| (p.key, p.cpu_ms))
            .collect();
        let Some(old) = self.baseline.replace(Baseline { at, wall, cpu }) else {
            return;
        };
        let Some(elapsed) = at.checked_duration_since(old.at) else {
            return;
        };
        let wall_elapsed = wall.signed_duration_since(old.wall).to_std().ok();
        // 采样中断、睡眠、手动改钟后重新建立基线，不能把空档按某一帧的负载计算。
        if elapsed > MAX_SAMPLE_GAP
            || elapsed.as_micros() == 0
            || wall_elapsed
                .is_none_or(|duration| duration.abs_diff(elapsed) > Duration::from_millis(250))
        {
            return;
        }
        let elapsed = elapsed.as_micros() as u64;
        let interval = Interval {
            previous: &old.cpu,
            begin: old.wall.into(),
            end: wall.into(),
            elapsed,
        };
        let prev = old.wall.date_naive();
        let mut start = 0;
        if date != prev {
            if date.pred_opt() != Some(prev) || wall.offset() != old.wall.offset() {
                return;
            }
            let today_us = u64::from(wall.time().num_seconds_from_midnight()) * 1_000_000
                + u64::from(wall.time().nanosecond() / 1000);
            start = elapsed.saturating_sub(today_us);
            self.days
                .entry(prev)
                .or_default()
                .apply(snapshot, &interval, 0, start);
        }
        self.days
            .entry(date)
            .or_default()
            .apply(snapshot, &interval, start, elapsed);
    }
}

pub(super) struct Tracker {
    book: Book,
    store: Store,
    last_save: Option<Instant>,
    date: NaiveDate,
}

impl Tracker {
    pub fn new() -> Self {
        // 单元测试使用临时目录验证持久化，后台监控测试不接触用户的真实文件。
        let mut store = Store::new(if cfg!(test) {
            None
        } else {
            crate::settings::directory().ok()
        });
        let date = Local::now().date_naive();
        let mut book = store.load().map(Book::restore).unwrap_or_default();
        book.shift(date);
        Self {
            book,
            store,
            last_save: None,
            date,
        }
    }

    pub fn observe(&mut self, reading: &Reading, slot: &Mutex<Slot>) {
        let date = reading
            .as_ref()
            .map_or_else(|_| Local::now().date_naive(), |s| s.wall_at.date_naive());
        self.observe_on(reading, slot, date);
    }

    fn observe_on(&mut self, reading: &Reading, slot: &Mutex<Slot>, date: NaiveDate) {
        let old_date = self.date;
        self.date = date;
        if let Ok(snapshot) = reading {
            self.book.record(snapshot);
        } else {
            self.book.shift(self.date);
            self.book.baseline = None;
        }
        // 锁内仅交接消息，不在锁内做排序、序列化或文件读写。
        let request = slot.lock().ok().and_then(|mut s| s.save.take());
        let data = self.book.summary(self.date);
        if request.is_some()
            || (self.store.enabled()
                && (old_date != self.date
                    || self
                        .last_save
                        .is_none_or(|last| last.elapsed() >= Duration::from_secs(60))))
        {
            self.store.write(request.unwrap_or(true), &data);
            self.last_save = Some(Instant::now());
        }
        let report = Report {
            data,
            saving: self.store.enabled(),
            error: reading.as_ref().err().copied(),
            storage_error: self.store.error,
        };
        if let Ok(mut s) = slot.lock() {
            s.report = Some(report)
        }
    }

    pub fn finish(&mut self, slot: &Mutex<Slot>) {
        let request = slot.lock().ok().and_then(|mut s| s.save.take());
        if request.is_some() || self.store.enabled() {
            self.store
                .write(request.unwrap_or(true), &self.book.summary(self.date));
        }
    }
}
