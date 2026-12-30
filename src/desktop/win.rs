use super::Notice;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    sync::mpsc::{self, RecvTimeoutError, SyncSender},
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::Win32::{
    Foundation::HWND,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Shell::{
            NIF_ICON, NIF_INFO, NIF_REALTIME, NIF_SHOWTIP, NIF_TIP, NIIF_RESPECT_QUIET_TIME,
            NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4,
            NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetForegroundWindow, GetWindowThreadProcessId,
            HICON, IDI_WARNING, LoadIconW,
        },
    },
};

/// Shell 调用可能要等待资源管理器响应，故只在单独的线程中调用。
pub(super) struct Desktop {
    sender: Option<SyncSender<Notice>>,
    worker: Option<JoinHandle<()>>,
}

impl Desktop {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let RawWindowHandle::Win32(handle) = cc.window_handle().ok()?.as_raw() else {
            return None;
        };
        let window = handle.hwnd.get();
        let (sender, receiver) = mpsc::sync_channel::<Notice>(4);
        let worker = thread::Builder::new()
            .name("rustpulse-notify".into())
            .spawn(move || {
                let hwnd = HWND(window as *mut _);
                let mut icon = None;
                loop {
                    let event = if icon.is_some() {
                        match receiver.recv_timeout(Duration::from_secs(20)) {
                            Ok(n) => n,
                            Err(RecvTimeoutError::Timeout) => {
                                icon = None;
                                continue;
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else if let Ok(n) = receiver.recv() {
                        n
                    } else {
                        break;
                    };
                    let mut owner = 0;
                    // SAFETY: 只将非拥有的窗口标识传给系统验证，不解引用，失效或复用时放弃。
                    unsafe {
                        GetWindowThreadProcessId(hwnd, Some(&mut owner));
                        if owner != std::process::id() || GetForegroundWindow() == hwnd {
                            continue;
                        }
                        let _ = FlashWindowEx(&FLASHWINFO {
                            cbSize: size_of::<FLASHWINFO>() as u32,
                            hwnd,
                            dwFlags: FLASHW_TRAY,
                            uCount: 3,
                            dwTimeout: 0,
                        });
                    }
                    if icon.is_none() {
                        icon = Icon::add(hwnd);
                    }
                    let submitted = icon.as_mut().is_some_and(|active| active.show(&event));
                    event.complete(submitted);
                    if !submitted {
                        icon = None;
                    }
                }
            })
            .ok()?;
        Some(Self {
            sender: Some(sender),
            worker: Some(worker),
        })
    }

    pub fn send(&self, notice: Notice) {
        if let Some(sender) = &self.sender {
            // Shell 繁忙时不阻塞采集，应用内记录独立保留。
            if let Err(
                mpsc::TrySendError::Full(notice) | mpsc::TrySendError::Disconnected(notice),
            ) = sender.try_send(notice)
            {
                notice.complete(false);
            }
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Icon(NOTIFYICONDATAW);

fn application_icon() -> windows::core::Result<HICON> {
    // winresource::set_icon 将多尺寸图标写入当前可执行文件的 1 号图标组。
    // SAFETY: LoadIconW 将高位为零的值视为资源编号。返回的共享句柄无需销毁。
    unsafe {
        let module = GetModuleHandleW(None)?;
        LoadIconW(
            Some(module.into()),
            windows::core::PCWSTR(std::ptr::without_provenance(1)),
        )
    }
}

impl Icon {
    fn add(hwnd: HWND) -> Option<Self> {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            szTip: wide("RustPulse · 资源提醒"),
            // SAFETY: 如模块资源不可用，退回系统共享警告图标。
            hIcon: application_icon()
                .or_else(|_| unsafe { LoadIconW(None, IDI_WARNING) })
                .ok()?,
            ..Default::default()
        };
        // SAFETY: 结构大小与所有声明使用的字段均已初始化，在调用期内保持有效。
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                return None;
            }
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
        Some(Self(data))
    }

    fn show(&mut self, notice: &Notice) -> bool {
        let event = &notice.first;
        let extra = if notice.count == 1 {
            String::new()
        } else {
            format!("，共 {} 条提醒", notice.count)
        };
        self.0.uFlags = NIF_INFO | NIF_REALTIME;
        self.0.dwInfoFlags = NIIF_WARNING | NIIF_RESPECT_QUIET_TIME;
        self.0.szInfoTitle = wide(&format!(
            "RustPulse · {} 持续高占用{extra}",
            event.metric.label()
        ));
        self.0.szInfo = wide(&format!(
            "{}  ·  PID {}\n{} 达 {}，已持续 {} 秒。按 Ctrl+5 查看记录。",
            event.name.chars().take(48).collect::<String>(),
            event.key.pid,
            event.metric.label(),
            event.metric.display(event.value),
            event.duration.as_secs(),
        ));
        // SAFETY: 修改本线程创建的图标，字符串为有界且以零结尾的 UTF-16。
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.0).as_bool() }
    }
}

#[test]
fn windows_embeds_the_application_icon() {
    assert!(application_icon().is_ok());
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: 仅移除本实例成功注册、且由当前窗口标识的临时图标。
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.0);
        }
    }
}

fn wide<const N: usize>(text: &str) -> [u16; N] {
    let mut buffer = [0; N];
    let mut index = 0;
    for ch in text.chars() {
        if index + ch.len_utf16() >= N || ch == '\0' {
            break;
        }
        index += ch.encode_utf16(&mut buffer[index..]).len();
    }
    buffer
}

#[test]
fn fixed_windows_strings_never_split_surrogate_pairs_or_lose_the_terminator() {
    assert_eq!(wide::<3>("值🦀"), ['值' as u16, 0, 0]);
    assert_eq!(wide::<3>("🦀值"), [0xd83e, 0xdd80, 0]);
    assert_eq!(wide::<3>("ABCD"), [65, 66, 0]);
}
