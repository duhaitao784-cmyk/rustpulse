//! 只有在「关于」中点击操作按钮才联网或替换程序。工作线程不接触监控数据。
mod github;
mod install;

use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

pub use github::RELEASES;
pub use install::finish_restart;

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

#[derive(Default)]
pub struct Updater {
    pub status: Status,
    worker: Option<Receiver<Message>>,
}

#[derive(Default)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Downloading {
        received: usize,
        total: usize,
    },
    Ready(Package),
    Installing,
    Restarting,
    Failed(&'static str),
}

#[derive(Debug)]
pub struct Release {
    pub tag: String,
    pub size: usize,
    digest: String,
}

/// 校验后的内容留在内存，取消或退出时不会留下半个 EXE。
pub struct Package {
    pub release: Release,
    bytes: Vec<u8>,
}

#[cfg(test)]
impl Package {
    pub fn sample() -> Self {
        Self {
            release: Release {
                tag: "v1.2.3".into(),
                size: 10 * 1024 * 1024,
                digest: String::new(),
            },
            bytes: Vec::new(),
        }
    }
}

enum Message {
    Progress(usize),
    Done(Status),
}

impl Updater {
    pub fn advance(&mut self) {
        let next = match &self.status {
            Status::Idle | Status::Current | Status::Failed(_) => Status::Checking,
            Status::Available(release) => Status::Downloading {
                received: 0,
                total: release.size,
            },
            Status::Ready(_) => Status::Installing,
            _ => return,
        };
        let previous = std::mem::replace(&mut self.status, next);
        let (tx, rx) = mpsc::channel();
        let result = thread::Builder::new()
            .name("rustpulse-update".into())
            .spawn(move || {
                let result = match previous {
                    Status::Available(release) => {
                        github::download(release, |n| tx.send(Message::Progress(n)).is_ok())
                            .map(Status::Ready)
                    }
                    Status::Ready(package) => {
                        install::restart(package).map(|()| Status::Restarting)
                    }
                    _ => github::check().map(|release| match release {
                        Some(new) => Status::Available(new),
                        None => Status::Current,
                    }),
                };
                let _ = tx.send(Message::Done(result.unwrap_or_else(Status::Failed)));
            });
        if result.is_ok() {
            self.worker = Some(rx);
        } else {
            self.status = Status::Failed("无法启动更新任务，请重试");
        }
    }

    /// 丢弃旧通道，迟到的网络响应不会修改新一轮检查的状态。
    pub fn cancel(&mut self) {
        if !matches!(self.status, Status::Installing | Status::Restarting) {
            *self = Self::default();
        }
    }

    pub fn poll(&mut self) {
        while let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(Message::Progress(n)) => {
                    if let Status::Downloading { received, .. } = &mut self.status {
                        *received = n;
                    }
                }
                Ok(Message::Done(status)) => {
                    self.worker = None;
                    self.status = status;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.status = Status::Failed("更新任务意外结束，请重试");
                }
            }
        }
    }
}

#[test]
fn cancel_discards_late_results_and_a_stopped_worker_does_not_stall() {
    let (tx, rx) = mpsc::channel();
    let mut updater = Updater {
        status: Status::Downloading {
            received: 0,
            total: 100,
        },
        worker: Some(rx),
    };
    tx.send(Message::Progress(60)).unwrap();
    updater.poll();
    assert!(matches!(
        updater.status,
        Status::Downloading { received: 60, .. }
    ));
    updater.cancel();
    assert!(
        tx.send(Message::Done(Status::Ready(Package::sample())))
            .is_err()
    );
    updater.poll();
    assert!(matches!(updater.status, Status::Idle));

    let (tx, rx) = mpsc::channel();
    updater.status = Status::Checking;
    updater.worker = Some(rx);
    drop(tx);
    updater.poll();
    assert!(matches!(updater.status, Status::Failed(_)));
}
