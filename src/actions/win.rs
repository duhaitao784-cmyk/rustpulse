use super::{Access, Action, ActionError, check_termination};
use crate::model::ProcessKey;
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Foundation::{
            E_ACCESSDENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, STILL_ACTIVE, WAIT_OBJECT_0,
            WAIT_TIMEOUT,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            Threading::{
                GetExitCodeProcess, GetProcessTimes, IsProcessCritical, OpenProcess,
                PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW,
                TerminateProcess, WaitForSingleObject,
            },
        },
        UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName},
    },
    core::{BOOL, Error, Owned, PCWSTR, PWSTR},
};

fn map_error(error: Error) -> ActionError {
    match error.code() {
        E_ACCESSDENIED => ActionError::Denied,
        code if code == ERROR_INVALID_PARAMETER.to_hresult() => ActionError::Gone,
        _ => ActionError::Failed,
    }
}

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<Owned<HANDLE>, ActionError> {
    // SAFETY: OpenProcess 成功时返回本线程拥有的新句柄，由 Owned 唯一负责关闭。
    unsafe {
        let handle = OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(map_error)?;
        Ok(Owned::new(handle))
    }
}

fn process_times(handle: HANDLE) -> Result<(FILETIME, FILETIME), ActionError> {
    let mut created = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: 句柄在调用期间有效，输出指向各自独立的 FILETIME。
    unsafe {
        GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user)
            .map_err(map_error)?;
    }
    Ok((created, exit))
}

fn timestamp(value: FILETIME) -> Result<SystemTime, ActionError> {
    // FILETIME 以 1601-01-01 为原点，每个单位为 100 纳秒。
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    let ticks = ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64;
    let ticks = ticks
        .checked_sub(UNIX_EPOCH_TICKS)
        .ok_or(ActionError::Unverified)?;
    SystemTime::UNIX_EPOCH
        .checked_add(Duration::new(
            ticks / 10_000_000,
            (ticks % 10_000_000) as u32 * 100,
        ))
        .ok_or(ActionError::Unverified)
}

fn creation_time(handle: HANDLE) -> Result<SystemTime, ActionError> {
    timestamp(process_times(handle)?.0)
}

/// 只读计时句柄与进程实例一起存活。退出后通过原句柄查询，绝不按旧 PID 重开。
pub(crate) struct ProcessClock {
    handle: Owned<HANDLE>,
    can_wait: bool,
    pub created: SystemTime,
}

impl ProcessClock {
    pub fn capture(pid: u32) -> Option<Self> {
        // 部分系统进程只允许查询，不允许等待。保留可用的只读时间信息。
        let (handle, can_wait) = match open(pid, PROCESS_SYNCHRONIZE) {
            Ok(handle) => (handle, true),
            Err(ActionError::Denied) => (open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?, false),
            Err(_) => return None,
        };
        let created = creation_time(*handle).ok()?;
        Some(Self {
            handle,
            can_wait,
            created,
        })
    }

    pub fn finished(&self) -> bool {
        if self.can_wait {
            // SAFETY: 保持 SYNCHRONIZE 句柄有效，只做零超时检查。
            return unsafe { WaitForSingleObject(*self.handle, 0) == WAIT_OBJECT_0 };
        }
        // SAFETY: 句柄具备有限查询权限，输出指向局部变量。状态不明确时不认定已退出。
        let mut status = 0;
        unsafe {
            GetExitCodeProcess(*self.handle, &mut status).is_ok() && status != STILL_ACTIVE.0 as u32
        }
    }

    pub fn exited(&self) -> Option<SystemTime> {
        if !self.finished() {
            return None;
        }
        let (created, exit) = process_times(*self.handle).ok()?;
        let end = timestamp(exit).ok()?;
        (timestamp(created).ok()? == self.created && end >= self.created).then_some(end)
    }
}

pub(super) fn started(pid: u32) -> Result<SystemTime, ActionError> {
    let handle = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    creation_time(*handle)
}

fn verified(key: ProcessKey, terminate: bool) -> Result<Owned<HANDLE>, ActionError> {
    let started = key.started.ok_or(ActionError::Unverified)?;
    let mut access = PROCESS_SYNCHRONIZE;
    if terminate {
        access |= PROCESS_TERMINATE;
    }
    let handle = open(key.pid, access)?;
    if creation_time(*handle)? != started {
        return Err(ActionError::Changed);
    }
    // SAFETY: 句柄请求了 SYNCHRONIZE，零超时只检查进程是否仍然存活。
    match unsafe { WaitForSingleObject(*handle, 0) } {
        WAIT_TIMEOUT => Ok(handle),
        WAIT_OBJECT_0 => Err(ActionError::Gone),
        _ => Err(ActionError::Unverified),
    }
}

fn check_critical(handle: HANDLE) -> Result<(), ActionError> {
    let mut critical = BOOL::default();
    // SAFETY: 句柄具有查询权限。若检测失败也禁止结束操作。
    unsafe { IsProcessCritical(handle, &mut critical).map_err(map_error)? };
    if critical.as_bool() {
        Err(ActionError::Protected)
    } else {
        Ok(())
    }
}

fn image_path(handle: HANDLE) -> Result<PathBuf, ActionError> {
    let mut buffer = vec![0u16; 32_768];
    let mut len = buffer.len() as u32;
    // SAFETY: len 为可写 UTF-16 缓冲区的元素个数，调用成功后为实际路径长度。
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .map_err(|_| ActionError::NoPath)?;
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(ActionError::NoPath);
    }
    Ok(path)
}

pub(super) fn inspect(key: ProcessKey) -> Result<Access, ActionError> {
    let handle = verified(key, false)?;
    Ok(Access {
        path: image_path(*handle),
        terminate: check_termination(key).and_then(|_| check_critical(*handle)),
    })
}

pub(super) fn execute(action: Action, key: ProcessKey) -> Result<(), ActionError> {
    // 确认后重新校验。查询与结束使用同一个句柄，中间不再通过 PID 打开目标。
    let handle = verified(key, action == Action::Terminate)?;
    match action {
        Action::Reveal => reveal(&image_path(*handle)?),
        Action::Terminate => {
            check_critical(*handle)?;
            // SAFETY: 已验证目标、权限和关键进程标志，句柄由当前函数持有至等待结束。
            unsafe {
                TerminateProcess(*handle, 1).map_err(map_error)?;
                match WaitForSingleObject(*handle, 2000) {
                    WAIT_OBJECT_0 => Ok(()),
                    WAIT_TIMEOUT => Err(ActionError::PendingExit),
                    _ => Err(ActionError::Failed),
                }
            }
        }
    }
}

fn reveal(path: &Path) -> Result<(), ActionError> {
    if !path.is_file() {
        return Err(ActionError::NoPath);
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: 在专用线程中成对初始化并释放 COM。传递完整文件的 PIDL，
    // 由资源管理器打开父目录并选中文件，无需拼接命令行或执行该文件。
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|_| ActionError::OpenFolder)?;
        let mut item = std::ptr::null_mut();
        let result = SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut item, 0, None)
            .and_then(|()| SHOpenFolderAndSelectItems(item, None, 0));
        CoTaskMemFree(Some(item.cast()));
        CoUninitialize();
        result.map_err(|_| ActionError::OpenFolder)
    }
}
