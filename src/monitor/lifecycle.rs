//! 独立的生命周期追踪线程。快照在这里逐轮对账，界面只取合并后的最新记录。
//! 切页、暂停性能刷新或最小化不会跳过中间的进程。
mod ledger;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod wmi;

#[cfg(test)]
mod tests;

#[cfg(windows)]
use crate::actions::ProcessClock as Clock;
use crate::model::lifecycle::Report;
use ledger::Ledger;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};
#[cfg(windows)]
use win::Scanner;
#[cfg(not(windows))]
mod portable;
#[cfg(not(windows))]
use portable::{Clock, Scanner};

struct Observation {
    pid: u32,
    parent: u32,
    name: String,
    sequence: Option<u64>,
    started: Option<SystemTime>,
}

impl Observation {
    fn parent_pid(&self) -> Option<u32> {
        (self.parent != 0 && self.parent != self.pid).then_some(self.parent)
    }
}

pub struct Lifecycle {
    latest: Arc<Mutex<Option<Report>>>,
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl Lifecycle {
    pub fn start() -> std::io::Result<Self> {
        let latest = Arc::new(Mutex::new(None));
        let out = Arc::clone(&latest);
        let (stop, signal) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("rustpulse-lifecycle".into())
            .spawn(move || {
                let mut scanner = Scanner::default();
                let mut ledger = Ledger::default();
                #[cfg(windows)]
                let mut times = wmi::Backfill::default();
                let mut publish = Instant::now();
                loop {
                    let begin = Instant::now();
                    match scanner.scan() {
                        Some(rows) => ledger.reconcile(rows, SystemTime::now(), Clock::capture),
                        None => ledger.fail("读取进程列表失败，正在重试"),
                    }
                    #[cfg(windows)]
                    times.update(&mut ledger);
                    let interval = scanner.interval();
                    // 合并视图更新，不丢弃两次发布之间已启动并退出的进程。
                    if begin >= publish {
                        if let Some(report) = ledger.take_report(interval)
                            && let Ok(mut latest) = out.lock()
                        {
                            *latest = Some(report);
                        }
                        publish = begin + Duration::from_millis(200);
                    }
                    let wait = interval
                        .saturating_sub(begin.elapsed())
                        .max(Duration::from_millis(10));
                    if signal.recv_timeout(wait) != Err(mpsc::RecvTimeoutError::Timeout) {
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

    pub fn poll(&self) -> Option<Report> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return Some(Report {
                error: Some("追踪线程已停止，请重启 RustPulse"),
                ..Default::default()
            });
        }
        self.latest.try_lock().ok()?.take()
    }
}

impl Drop for Lifecycle {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
