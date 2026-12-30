//! 面向单个进程实例的操作。列表中的 PID 不能单独作为操作凭据。
use crate::model::ProcessKey;
use std::{path::PathBuf, time::SystemTime};

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub(crate) use win::ProcessClock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Reveal,
    Terminate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionError {
    Unverified,
    Gone,
    Changed,
    Denied,
    Protected,
    SelfProcess,
    NoPath,
    OpenFolder,
    Failed,
    PendingExit,
    #[cfg(not(windows))]
    Unsupported,
}

impl ActionError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Unverified => "无法核实进程身份，操作已禁用",
            Self::Gone => "该进程已退出",
            Self::Changed => "此 PID 已被其他进程使用，操作已取消",
            Self::Denied => "当前权限不足，Windows 拒绝了此次操作",
            Self::Protected => "无法结束系统关键进程",
            Self::SelfProcess => "请使用窗口关闭按钮退出 RustPulse",
            Self::NoPath => "无法读取可执行文件路径，文件可能已移动或受保护",
            Self::OpenFolder => "资源管理器未能定位该文件",
            Self::Failed => "操作失败，请刷新后重试",
            Self::PendingExit => "已发送结束请求，进程尚未退出",
            #[cfg(not(windows))]
            Self::Unsupported => "该操作仅适用于 Windows",
        }
    }
}

#[derive(Debug)]
pub struct Access {
    pub path: Result<PathBuf, ActionError>,
    pub terminate: Result<(), ActionError>,
}

/// sysinfo 的启动时间只精确到秒。Windows 上保留原始的 100 纳秒精度，
/// 即使列表暂停或同一秒内 PID 被重用，旧操作也不会指向新实例。
pub fn process_key(pid: u32, unix_seconds: u64) -> ProcessKey {
    let started = (unix_seconds != 0)
        .then(|| {
            #[cfg(windows)]
            {
                let time = win::started(pid).ok()?;
                let seconds = time.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
                (seconds == unix_seconds).then_some(time)
            }
            #[cfg(not(windows))]
            {
                SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(unix_seconds))
            }
        })
        .flatten();
    ProcessKey { pid, started }
}

fn check_termination(key: ProcessKey) -> Result<(), ActionError> {
    if key.pid <= 4 {
        Err(ActionError::Protected)
    } else if key.pid == std::process::id() {
        Err(ActionError::SelfProcess)
    } else if key.started.is_none() {
        Err(ActionError::Unverified)
    } else {
        Ok(())
    }
}

pub fn inspect(key: ProcessKey) -> Access {
    #[cfg(windows)]
    let result = win::inspect(key);
    #[cfg(not(windows))]
    let result = Err::<Access, _>(ActionError::Unsupported);
    result.unwrap_or_else(|error| Access {
        path: Err(error),
        terminate: check_termination(key).and(Err(error)),
    })
}

pub fn execute(action: Action, key: ProcessKey) -> Result<(), ActionError> {
    if action == Action::Terminate {
        check_termination(key)?;
    }
    #[cfg(windows)]
    return win::execute(action, key);
    #[cfg(not(windows))]
    Err(ActionError::Unsupported)
}

#[cfg(all(test, windows))]
pub(crate) mod tests;
