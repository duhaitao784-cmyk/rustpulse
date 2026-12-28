//! 系统信息页仍处于界面预览阶段。
use egui_phosphor::regular as icons;

pub(super) const DEVICE_NAME: &str = "DESKTOP-DEMO";
pub(super) const EDITION: &str = "Windows 11 专业版  ·  64 位";
type Group = (
    &'static str,
    &'static str,
    [(&'static str, &'static str); 6],
);
pub(super) const SPECS: [Group; 2] = [
    (
        "硬件配置",
        icons::CPU,
        [
            ("处理器", "Intel Core i7-13700K"),
            ("物理核心", "16 核"),
            ("逻辑处理器", "24 个"),
            ("物理内存", "16.0 GB"),
            ("系统磁盘", "1 TB NVMe SSD"),
            ("显卡", "NVIDIA GeForce RTX 4060"),
        ],
    ),
    (
        "操作系统",
        icons::WINDOWS_LOGO,
        [
            ("系统版本", "Windows 11 专业版"),
            ("版本号", "24H2"),
            ("操作系统内部版本", "26100"),
            ("体系结构", "x86_64"),
            ("运行时间", "2 天 5 小时 32 分钟"),
            ("时区", "UTC+08:00"),
        ],
    ),
];
