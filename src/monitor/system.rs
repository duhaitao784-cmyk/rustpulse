//! 系统配置单独按需采集，耗时的固件、磁盘和图形设备查询不影响进程刷新。
#[cfg(windows)]
mod win;

use crate::model::system::{SystemDrive, SystemInfo};
use std::{io, sync::mpsc, thread};
use sysinfo::{
    CpuRefreshKind, DiskKind, DiskRefreshKind, Disks, MemoryRefreshKind, Motherboard, Product,
    RefreshKind, System,
};

pub fn request(repaint: impl FnOnce() + Send + 'static) -> io::Result<mpsc::Receiver<SystemInfo>> {
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("rustpulse-system".into())
        .spawn(move || {
            if send.send(collect()).is_ok() {
                repaint();
            }
        })?;
    Ok(receive)
}

/// Windows 上由 GetTickCount64 提供，和进程页的暂停状态相互独立。
pub fn uptime() -> Option<u64> {
    System::uptime().ok()
}

fn collect() -> SystemInfo {
    let source = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .ok();
    let mut info = SystemInfo {
        host: System::host_name().ok().and_then(clean),
        device: device_name(
            Product::vendor_name().ok(),
            Product::family().ok(),
            Product::name().ok(),
        ),
        cpu: source
            .as_ref()
            .and_then(|s| s.cpus().first())
            .and_then(|c| clean(c.brand().into())),
        physical_cores: System::physical_core_count().ok().filter(|&n| n > 0),
        logical_cpus: source.as_ref().map(|s| s.cpus().len()).filter(|&n| n > 0),
        usable_bytes: source.as_ref().map(System::total_memory).filter(|&n| n > 0),
        board: Motherboard::new()
            .ok()
            .and_then(|m| m.name())
            .and_then(clean),
        os: System::long_os_version()
            .ok()
            .and_then(clean)
            .or_else(|| System::name().ok().and_then(clean)),
        build: System::kernel_version().ok().and_then(clean),
        arch: System::cpu_arch(),
        boot_time: System::boot_time().ok().filter(|&time| time > 0),
        ..Default::default()
    };
    #[cfg(windows)]
    win::populate(&mut info);
    #[cfg(not(windows))]
    {
        info.version = System::os_version().ok().and_then(clean);
        info.drive.mount = Some("/".into());
    }
    populate_volume(&mut info.drive);
    info.collected_at = chrono::Local::now().format("%H:%M:%S").to_string();
    info
}

fn populate_volume(drive: &mut SystemDrive) {
    let Some(root) = &drive.mount else { return };
    let Ok(disks) = Disks::new_with_refreshed_list_specifics(
        DiskRefreshKind::nothing().with_kind().with_storage(),
    ) else {
        return;
    };
    // 只匹配系统分区，不能用第一个磁盘的容量充当系统分区容量。
    let Some(disk) = disks.iter().find(|d| {
        d.mount_point()
            .to_string_lossy()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(root)
    }) else {
        return;
    };
    drive.file_system = clean(disk.file_system().to_string_lossy().into_owned());
    drive.volume_bytes = Some(disk.total_space()).filter(|&v| v > 0);
    drive.medium = match disk.kind() {
        DiskKind::SSD => Some("SSD"),
        DiskKind::HDD => Some("HDD"),
        _ => None,
    };
}

fn clean(value: String) -> Option<String> {
    let value = value.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if value.is_empty()
        || [
            "To Be Filled By O.E.M.",
            "Default string",
            "System Product Name",
            "System manufacturer",
            "System Family",
            "None",
            "Unknown",
            "Not applicable",
        ]
        .iter()
        .any(|s| value.eq_ignore_ascii_case(s))
    {
        None
    } else {
        Some(value.to_owned())
    }
}

fn device_name(
    vendor: Option<String>,
    family: Option<String>,
    product: Option<String>,
) -> Option<String> {
    let mut parts = Vec::new();
    for field in [vendor, family, product]
        .into_iter()
        .flatten()
        .filter_map(clean)
    {
        if parts
            .iter()
            .any(|part: &String| part.eq_ignore_ascii_case(&field))
        {
            continue;
        }
        if parts
            .last()
            .is_some_and(|last| field.to_lowercase().starts_with(&last.to_lowercase()))
        {
            parts.pop();
        }
        parts.push(field);
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_local_system_without_process_sampling() {
        let before = uptime().unwrap();
        let info = request(|| {})
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap();
        assert!(info.logical_cpus.is_some_and(|n| n > 0));
        assert!(info.usable_bytes.is_some_and(|n| n > 0));
        assert!(!info.arch.is_empty());
        assert!(info.os.is_some());
        assert!(uptime().unwrap() >= before);
        assert!(chrono::NaiveTime::parse_from_str(&info.collected_at, "%H:%M:%S").is_ok());
        #[cfg(windows)]
        {
            let boot = info.boot_time.unwrap();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            assert!(now.abs_diff(boot + uptime().unwrap()) <= 2);
            assert!(info.drive.mount.is_some());
        }
    }

    #[test]
    fn empty_firmware_values_and_duplicate_vendor_names_are_hidden() {
        assert!(clean(" To Be Filled By O.E.M.\0".into()).is_none());
        assert!(device_name(None, None, Some("  ".into())).is_none());
        assert_eq!(
            device_name(
                Some("OEM".into()),
                Some("OEM Notebook".into()),
                Some("X123".into())
            )
            .as_deref(),
            Some("OEM Notebook · X123")
        );
        assert_eq!(
            device_name(Some("OEM".into()), Some("Desk".into()), Some("desk".into())).as_deref(),
            Some("OEM · Desk")
        );
    }
}
