//! 采集线程只保留已结束的提醒。历史线程负责文件锁、定期写入和退出时的最后一次保存。
mod store;
#[cfg(test)]
mod tests;

use super::{Alert, Detector, MAX_FINISHED};
use crate::model::alerts::{Archive, ArchiveAction};
use chrono::{Local, NaiveDate};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use store::{FAILED, Store};

const UNAVAILABLE: &str = "历史保存线程不可用，实时检测仍在运行";
const UPDATE: Duration = Duration::from_secs(5);
const CHECKPOINT: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Log {
    pub recent: VecDeque<Alert>,
    pub archive: Archive,
    pub changed: bool,
}

impl Log {
    pub fn push(&mut self, alert: Alert) {
        // 直接接收每次结束事件，不能从只保留 100 条记录的界面报告反推。
        if self.archive.saving {
            self.archive.insert(Arc::new(alert.clone()));
            self.changed = true;
        }
        self.recent.push_front(alert);
        self.recent.truncate(MAX_FINISHED);
    }

    fn attach(&mut self, events: VecDeque<Arc<Alert>>) {
        self.archive.error = None;
        self.archive.saving = true;
        self.archive.finished = Arc::new(events);
        for event in self.recent.iter().rev() {
            self.archive.insert(Arc::new(event.clone()));
        }
        self.changed = !self.recent.is_empty();
    }

    fn prune(&mut self, today: NaiveDate) {
        let stale = |event: &Arc<Alert>| !Archive::retained(event, today);
        if self.archive.finished.iter().any(stale) {
            Arc::make_mut(&mut self.archive.finished).retain(|e| !stale(e));
            self.changed = true;
        }
    }
}

enum Message {
    Request(ArchiveAction, u64),
    Stop,
}

pub(crate) struct Writer {
    detector: Arc<Mutex<Detector>>,
    tx: mpsc::Sender<Message>,
    worker: Option<JoinHandle<()>>,
}

impl Writer {
    pub(in crate::monitor) fn start(detector: Arc<Mutex<Detector>>, dir: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut session = Session::new(detector.clone(), dir);
        let worker = thread::Builder::new()
            .name("rustpulse-alert-history".into())
            .spawn(move || {
                session.restore();
                loop {
                    // 未启用时不轮询，也不会因采样而唤醒。
                    let message = if session.store.is_some() {
                        match rx.recv_timeout(Duration::from_secs(1)) {
                            Ok(message) => message,
                            Err(mpsc::RecvTimeoutError::Disconnected) => Message::Stop,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                let _ = session.flush(false);
                                continue;
                            }
                        }
                    } else {
                        rx.recv().unwrap_or(Message::Stop)
                    };
                    match message {
                        Message::Request(action, through) => session.apply(action, through),
                        Message::Stop => {
                            let _ = session.flush(true);
                            break;
                        }
                    }
                }
            })
            .ok();
        if worker.is_none() {
            let mut d = detector.lock().unwrap();
            d.log.archive.busy = false;
            d.log.archive.error = Some(UNAVAILABLE);
            d.dirty = true;
        }
        Self {
            detector,
            tx,
            worker,
        }
    }

    pub fn request(&self, action: ArchiveAction) {
        if let Ok(mut d) = self.detector.lock() {
            if d.log.archive.busy {
                return;
            }
            if self.tx.send(Message::Request(action, d.last_id)).is_ok() {
                d.log.archive.busy = true;
            } else {
                d.log.archive.error = Some(UNAVAILABLE);
            }
            d.dirty = true;
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.tx.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Session {
    detector: Arc<Mutex<Detector>>,
    dir: Option<PathBuf>,
    store: Option<Store>,
    last_write: Option<Instant>,
    date: NaiveDate,
}

impl Session {
    fn new(detector: Arc<Mutex<Detector>>, dir: Option<PathBuf>) -> Self {
        detector.lock().unwrap().log.archive.busy = true;
        Self {
            detector,
            dir,
            store: None,
            last_write: None,
            date: Local::now().date_naive(),
        }
    }

    fn restore(&mut self) {
        let result = self.open(false);
        self.complete(result);
    }

    fn open(&mut self, create: bool) -> Result<(), &'static str> {
        let Some(directory) = &self.dir else {
            return if create { Err(FAILED) } else { Ok(()) };
        };
        let Some(loaded) = Store::open(directory, create)? else {
            return Ok(());
        };
        // 首次开启先验证能成功创建空文件。失败时不能进入已开启状态。
        if loaded.fresh {
            loaded.store.write(&[])?;
        }
        self.store = Some(loaded.store);
        self.date = Local::now().date_naive();
        {
            let mut d = self.detector.lock().unwrap();
            d.log.attach(loaded.events);
            d.log.prune(self.date);
        }
        self.flush(true)
    }

    fn apply(&mut self, action: ArchiveAction, through: u64) {
        let result = match action {
            ArchiveAction::Enable if self.store.is_none() => self.open(true),
            ArchiveAction::Clear | ArchiveAction::Disable => self.clear(action, through),
            _ => Ok(()),
        };
        self.complete(result);
    }

    fn clear(&mut self, action: ArchiveAction, through: u64) -> Result<(), &'static str> {
        let store = self.store.as_ref().ok_or(FAILED)?;
        if action == ArchiveAction::Disable {
            store.remove()?;
            self.store = None;
        } else {
            store.write(&[])?;
        }
        // 只在文件操作成功后提交清空结果。确认后刚触发的新事件不能被误删。
        let mut d = self.detector.lock().unwrap();
        let archive = &mut d.log.archive;
        archive.cleared_through = through;
        archive.saving = self.store.is_some();
        if archive.saving {
            Arc::make_mut(&mut archive.finished).retain(|e| e.id > through);
        } else {
            archive.finished = Default::default();
        }
        d.log.changed = d.last_id > through;
        self.last_write = None;
        Ok(())
    }

    fn complete(&self, result: Result<(), &'static str>) {
        let mut d = self.detector.lock().unwrap();
        d.log.archive.busy = false;
        d.log.archive.error = result.err();
        d.dirty = true;
    }

    fn flush(&mut self, force: bool) -> Result<(), &'static str> {
        let Some(store) = self.store.as_ref() else {
            return Ok(());
        };
        let today = Local::now().date_naive();
        let rollover = self.date != today;
        self.date = today;
        let elapsed = self.last_write.map_or(Duration::MAX, |t| t.elapsed());
        if !force && !rollover && elapsed < UPDATE {
            return Ok(());
        }
        let (archive, current) = {
            let mut d = self.detector.lock().unwrap();
            if rollover {
                d.log.prune(today);
                d.dirty = true;
            }
            let active = d
                .streaks
                .values()
                .filter_map(|s| s.alert.as_ref())
                .filter(|e| e.id > d.log.archive.cleared_through);
            // 新触发和结束的记录合并写入，持续超限时每分钟更新读数和峰值。
            if !d.log.changed
                && ((!force && !rollover && elapsed < CHECKPOINT)
                    || active.clone().next().is_none())
            {
                return Ok(());
            }
            let current: Vec<_> = active.cloned().collect();
            d.log.changed = false;
            (d.log.archive.clone(), current)
        };
        // 排序、序列化和文件系统操作都在检测器锁外进行。
        let result = store.write(&archive.rows(current.iter(), today));
        self.last_write = Some(Instant::now());
        let mut d = self.detector.lock().unwrap();
        d.log.changed |= result.is_err();
        if d.log.archive.error != result.err() {
            d.log.archive.error = result.err();
            d.dirty = true;
        }
        result
    }
}
