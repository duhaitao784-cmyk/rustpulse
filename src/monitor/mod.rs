mod collector;
mod memory;
mod network;
pub mod system;

use crate::model::Snapshot;
use collector::Collector;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const INTERVAL: Duration = Duration::from_secs(1);
pub type Reading = Result<Snapshot, &'static str>;

/// 只交付最新快照。窗口最小化或暂停显示时，后台不会积压进程列表。
pub struct Monitor {
    latest: Arc<Mutex<Option<Reading>>>,
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(repaint: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let latest = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&latest);
        let (stop, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("rustpulse-monitor".into())
            .spawn(move || {
                let mut collector = None;
                loop {
                    let deadline = Instant::now() + INTERVAL;
                    let reading = match collector.get_or_insert_with(Collector::new) {
                        Ok(source) => source.sample(),
                        Err(_) => Err("无法初始化系统采集，正在重试"),
                    };
                    if reading.is_err() {
                        collector = None;
                    }
                    if let Ok(mut pending) = slot.lock() {
                        *pending = Some(reading);
                    }
                    repaint();
                    // Windows 首次初始化性能计数器可能较慢，避免紧接着采一次过短的间隔。
                    let wait = deadline
                        .saturating_duration_since(Instant::now())
                        .max(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
                    if receiver.recv_timeout(wait) != Err(mpsc::RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            latest,
            stop,
            worker: Some(worker),
        })
    }

    pub fn poll(&self) -> Option<Reading> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Some(Err("采集线程已停止，请重启 RustPulse"));
        }
        self.latest.try_lock().ok()?.take()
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

    #[test]
    fn slow_consumer_receives_the_latest_snapshot_and_drop_stops_the_worker() {
        let (ready, updates) = mpsc::channel();
        let monitor = Monitor::start(move || {
            let _ = ready.send(());
        })
        .unwrap();
        // 故意不取首帧，第二帧的 CPU 数据已完成预热。
        for _ in 0..2 {
            updates.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        let snapshot = monitor.poll().unwrap().unwrap();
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
