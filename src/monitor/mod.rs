mod alerts;
mod collector;
mod daily;
pub mod lifecycle;
mod memory;
mod network;
pub mod system;

use crate::model::{
    Sample, Snapshot,
    alerts::{Notice, Report, Rules},
    history,
};
use alerts::Detector;
use collector::Collector;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const INTERVAL: Duration = Duration::from_secs(1);
pub type Reading = Result<Snapshot, &'static str>;

/// 慢帧、最小化和暂停期间，旧快照只保留曲线与排行，完整进程和连接表仅保留一份。
pub struct Delivery {
    pub earlier: VecDeque<Sample>,
    pub latest: Reading,
}

impl Delivery {
    fn new(latest: Reading) -> Self {
        Self {
            earlier: VecDeque::new(),
            latest,
        }
    }

    fn replace(&mut self, reading: Reading) {
        if let Ok(previous) = std::mem::replace(&mut self.latest, reading) {
            self.earlier.push_back(previous.sample);
        }
        let now = self
            .latest
            .as_ref()
            .map_or_else(|_| Instant::now(), |s| s.sample.at);
        history::expire(&mut self.earlier, now);
    }
}

pub struct Monitor {
    pending: Arc<Mutex<Option<Delivery>>>,
    daily: Arc<Mutex<daily::Slot>>,
    detector: Arc<Mutex<Detector>>,
    history: alerts::archive::Writer,
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(
        rules: Rules,
        directory: Option<std::path::PathBuf>,
        mut on_sample: impl FnMut(Option<Notice>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let pending = Arc::new(Mutex::new(None::<Delivery>));
        let daily = Arc::new(Mutex::new(daily::Slot::default()));
        let board = Arc::clone(&daily);
        let detector = Arc::new(Mutex::new(Detector::new(rules)));
        let history = alerts::archive::Writer::start(detector.clone(), directory);
        let alerts = Arc::clone(&detector);
        let slot = Arc::clone(&pending);
        let (stop, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("rustpulse-monitor".into())
            .spawn(move || {
                let mut collector = None;
                let mut tracker = daily::Tracker::new();
                loop {
                    let deadline = Instant::now() + INTERVAL;
                    let reading = match collector.get_or_insert_with(Collector::new) {
                        Ok(source) => source.sample(),
                        Err(_) => Err("无法初始化系统采集，正在重试"),
                    };
                    if reading.is_err() {
                        collector = None;
                    }
                    // 检测必须先于快照合并。慢帧和暂停刷新都不能跳过中间的低读数。
                    let notice = alerts.lock().ok().and_then(|mut d| d.observe(&reading));
                    tracker.observe(&reading, &board);
                    if let Ok(mut slot) = slot.lock() {
                        if let Some(batch) = slot.as_mut() {
                            batch.replace(reading);
                        } else {
                            *slot = Some(Delivery::new(reading));
                        }
                    }
                    on_sample(notice);
                    // Windows 首次初始化性能计数器可能较慢，避免紧接着采一次过短的间隔。
                    let wait = deadline
                        .saturating_duration_since(Instant::now())
                        .max(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
                    if receiver.recv_timeout(wait) != Err(mpsc::RecvTimeoutError::Timeout) {
                        break;
                    }
                }
                tracker.finish(&board);
            })?;
        Ok(Self {
            pending,
            daily,
            detector,
            history,
            stop,
            worker: Some(worker),
        })
    }

    pub fn configure_alerts(&self, rules: Rules) {
        if let Ok(mut detector) = self.detector.lock() {
            detector.configure(rules);
        }
    }

    pub fn archive_alerts(&self, action: crate::model::alerts::ArchiveAction) {
        self.history.request(action);
    }

    pub fn save_daily(&self, enable: bool) {
        if let Ok(mut slot) = self.daily.lock() {
            slot.save = Some(enable);
        }
    }

    pub fn poll_daily(&self) -> Option<crate::model::daily::Report> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Some(crate::model::daily::Report {
                error: Some("采集线程已停止，请重启 RustPulse"),
                ..Default::default()
            });
        }
        self.daily.try_lock().ok()?.report.take()
    }

    pub fn poll_alerts(&self) -> Option<Report> {
        let mut detector = self.detector.try_lock().ok()?;
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            detector.observe(&Err("采集线程已停止，请重启 RustPulse"));
        }
        detector.take_report()
    }

    pub fn poll(&self) -> Option<Delivery> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Some(Delivery::new(Err("采集线程已停止，请重启 RustPulse")));
        }
        self.pending.try_lock().ok()?.take()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Metrics, network::NetworkSnapshot};

    #[test]
    fn long_pause_only_retains_the_last_ten_minutes_and_one_complete_snapshot() {
        let start = Instant::now();
        let snapshot = |seconds| {
            Ok(Snapshot {
                wall_at: chrono::Local::now().fixed_offset(),
                sample: Sample {
                    at: start + Duration::from_secs(seconds),
                    local_time: seconds.to_string(),
                    metrics: Metrics::default(),
                    rankings: Default::default(),
                    process_history: Default::default(),
                },
                processes: Vec::new(),
                network: NetworkSnapshot::empty(),
            })
        };
        let mut batch = Delivery::new(snapshot(0));
        for second in 1..=1200 {
            if second == 740 {
                batch.replace(Err("一次采样失败"));
            } else {
                batch.replace(snapshot(second));
            }
        }
        assert_eq!(batch.earlier.len(), 599);
        assert_eq!(batch.earlier.front().unwrap().local_time, "600");
        assert_eq!(batch.earlier.back().unwrap().local_time, "1199");
        assert!(!batch.earlier.iter().any(|s| s.local_time == "740"));
        assert_eq!(batch.latest.as_ref().unwrap().sample.local_time, "1200");
        batch.replace(snapshot(1900));
        assert!(batch.earlier.is_empty());
    }

    #[test]
    fn slow_consumer_receives_the_latest_snapshot_and_drop_stops_the_worker() {
        let (ready, updates) = mpsc::channel();
        let monitor = Monitor::start(Rules::default(), None, move |_| {
            let _ = ready.send(());
        })
        .unwrap();
        // 故意不取首帧，第二帧的 CPU 数据已完成预热。
        for _ in 0..2 {
            updates.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        let delivery = monitor.poll().unwrap();
        let snapshot = delivery.latest.unwrap();
        let daily = monitor.poll_daily().unwrap();
        assert!(daily.error.is_none());
        assert_eq!(daily.data.today.date, snapshot.wall_at.date_naive());
        let mine = snapshot
            .processes
            .iter()
            .find(|p| p.key.pid == std::process::id())
            .unwrap();
        assert!(
            std::iter::once(&daily.data.today)
                .chain(daily.data.yesterday.as_ref())
                .any(|day| day.covered_us > 0
                    && day
                        .rows
                        .iter()
                        .any(|r| r.key == Some(mine.key) && r.name == mine.name && r.byte_us > 0))
        );
        assert!(!delivery.earlier.is_empty());
        assert!(delivery.earlier.back().unwrap().at < snapshot.sample.at);
        let first = delivery
            .earlier
            .front()
            .unwrap()
            .process_history
            .get(mine.key)
            .unwrap();
        assert_eq!(first.cpu_percent, None);
        assert!(first.memory_bytes.is_some());
        let current = snapshot.sample.process_history.get(mine.key).unwrap();
        assert_eq!(current.cpu_percent, mine.cpu_percent);
        assert_eq!(current.memory_bytes, mine.memory_bytes);
        assert_eq!(current.read_bytes_sec, mine.read_bytes_sec);
        assert_eq!(current.write_bytes_sec, mine.write_bytes_sec);
        let available = snapshot
            .processes
            .iter()
            .filter(|p| p.memory_bytes.is_some())
            .count();
        assert_eq!(
            snapshot.sample.rankings.memory.len(),
            available.min(history::LIMIT)
        );
        assert!(!snapshot.sample.rankings.cpu.is_empty());
        for row in snapshot
            .sample
            .rankings
            .cpu
            .iter()
            .chain(&snapshot.sample.rankings.memory)
        {
            let actual = snapshot
                .processes
                .iter()
                .find(|p| p.key == row.key)
                .unwrap();
            assert_eq!(row.name.as_ref(), actual.name);
            assert_eq!(row.cpu_percent, actual.cpu_percent);
            assert_eq!(row.memory_bytes, actual.memory_bytes);
        }
        assert!(snapshot.sample.metrics.cpu_percent.is_some());
        assert!(
            snapshot
                .processes
                .iter()
                .any(|p| p.key.pid == std::process::id())
        );
        drop(monitor);
        // 即使测试线程被系统延迟调度，丢弃监控器后也不应再有生产者。
        while updates.try_recv().is_ok() {}
        assert_eq!(updates.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
