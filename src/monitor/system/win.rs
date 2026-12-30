mod drive;

use super::clean;
use crate::model::system::{GraphicsCard, SystemInfo};
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
        },
        System::{
            Registry::{
                HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
                RegGetValueW,
            },
            SystemInformation::{
                GetNativeSystemInfo, GetPhysicallyInstalledSystemMemory,
                PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
                PROCESSOR_ARCHITECTURE_INTEL, SYSTEM_INFO,
            },
        },
    },
    core::{PCWSTR, w},
};

const VERSION_KEY: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");

pub(super) fn populate(info: &mut SystemInfo) {
    // sysinfo 已按系统内部版本处理 Windows 11 仍返回 Windows 10 产品名的情况。
    info.os = info.os.take().map(localize_edition);
    info.version = registry_text(VERSION_KEY, w!("DisplayVersion"));
    if let Some(build) = &mut info.build
        && let Some(revision) = update_revision()
    {
        build.push_str(&format!(".{revision}"));
    }
    info.bios = registry_text(w!("HARDWARE\\DESCRIPTION\\System\\BIOS"), w!("BIOSVersion"));
    let mut ram_kib = 0;
    let mut system = SYSTEM_INFO::default();
    // SAFETY: 两个 API 分别写入对应的本地整数和 SYSTEM_INFO 结构。
    unsafe {
        if GetPhysicallyInstalledSystemMemory(&mut ram_kib).is_ok() && ram_kib > 0 {
            info.installed_bytes = ram_kib.checked_mul(1024);
        }
        GetNativeSystemInfo(&mut system);
        let arch = system.Anonymous.Anonymous.wProcessorArchitecture;
        if arch == PROCESSOR_ARCHITECTURE_AMD64 {
            info.arch = "x86_64".into();
        } else if arch == PROCESSOR_ARCHITECTURE_ARM64 {
            info.arch = "aarch64".into();
        } else if arch == PROCESSOR_ARCHITECTURE_INTEL {
            info.arch = "x86".into();
        }
    }
    info.graphics = graphics();
    info.drive = drive::system_drive();
}

fn localize_edition(name: String) -> String {
    for (english, chinese) in [
        ("Home Single Language", "家庭单语言版"),
        ("Home China", "家庭中文版"),
        ("Home", "家庭版"),
        ("Pro for Workstations", "专业工作站版"),
        ("Pro", "专业版"),
        ("Enterprise", "企业版"),
        ("Education", "教育版"),
    ] {
        if let Some(prefix) = name.strip_suffix(english)
            && prefix.ends_with(' ')
        {
            return format!("{prefix}{chinese}");
        }
    }
    name
}

fn utf16_text(words: &[u16]) -> Option<String> {
    let end = words.iter().position(|&v| v == 0).unwrap_or(words.len());
    clean(String::from_utf16_lossy(&words[..end]))
}

fn registry_text(key: PCWSTR, field: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: 键名和值名均为下方调用使用的宽字符串常量，长度按字节传递。
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            field,
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status == ERROR_SUCCESS {
        utf16_text(&buffer)
    } else {
        None
    }
}

fn update_revision() -> Option<u32> {
    let mut value = 0u32;
    let mut bytes = size_of_val(&value) as u32;
    // SAFETY: 限制值类型为 DWORD，缓冲区与长度均对应单个 u32。
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            VERSION_KEY,
            w!("UBR"),
            RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut bytes),
        )
    };
    (status == ERROR_SUCCESS && bytes == 4).then_some(value)
}

fn graphics() -> Vec<GraphicsCard> {
    let mut cards = Vec::new();
    // SAFETY: DXGI 接口只在当前工作线程中使用，绑定负责释放工厂及适配器。
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return cards;
        };
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & (DXGI_ADAPTER_FLAG_REMOTE.0 | DXGI_ADAPTER_FLAG_SOFTWARE.0) as u32 != 0
            {
                continue;
            }
            if let Some(name) = utf16_text(&desc.Description) {
                cards.push(GraphicsCard {
                    name,
                    dedicated_bytes: (desc.DedicatedVideoMemory > 0)
                        .then_some(desc.DedicatedVideoMemory as u64),
                });
            }
        }
    }
    cards
}
