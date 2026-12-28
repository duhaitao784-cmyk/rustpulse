//! 第三步的静态示例集中在这里。页面不读取或修改本机进程。
use super::{components::Resource, theme::Theme};
use egui::Color32;
use egui_phosphor::regular as icons;

pub(super) struct Process {
    pub name: &'static str,
    pub pid: u32,
    pub paused: bool,
    pub cpu: f32,
    pub memory: u32,
    pub disk: f32,
    pub network: f32,
    pub glyph: &'static str,
    pub color: Color32,
}

// 仅供界面预览，示例 PID 不对应任何系统操作。
pub(super) fn processes(t: Theme) -> [Process; 12] {
    let item = |name, pid, cpu, memory, disk, network, glyph, color| Process {
        name,
        pid,
        paused: false,
        cpu,
        memory,
        disk,
        network,
        glyph,
        color,
    };
    [
        item(
            "chrome.exe",
            12648,
            9.8,
            1248,
            1.4,
            2.1,
            icons::GOOGLE_CHROME_LOGO,
            t.amber,
        ),
        item("Code.exe", 9512, 6.2, 862, 3.2, 0.2, icons::CODE, t.blue),
        item(
            "WeChat.exe",
            8400,
            4.5,
            486,
            0.6,
            0.8,
            icons::WECHAT_LOGO,
            t.green,
        ),
        item(
            "explorer.exe",
            4256,
            3.1,
            218,
            0.3,
            0.0,
            icons::FOLDER_OPEN,
            t.amber,
        ),
        item(
            "Discord.exe",
            12140,
            2.6,
            338,
            0.2,
            0.4,
            icons::DISCORD_LOGO,
            t.purple,
        ),
        item(
            "Spotify.exe",
            6824,
            1.9,
            274,
            0.1,
            0.5,
            icons::SPOTIFY_LOGO,
            t.green,
        ),
        item(
            "WindowsTerminal.exe",
            15328,
            1.3,
            132,
            0.1,
            0.0,
            icons::TERMINAL_WINDOW,
            t.secondary,
        ),
        item(
            "OneDrive.exe",
            5780,
            0.9,
            168,
            6.2,
            0.2,
            icons::CLOUD,
            t.blue,
        ),
        item(
            "dwm.exe",
            1732,
            0.7,
            106,
            0.0,
            0.0,
            icons::WINDOWS_LOGO,
            t.blue,
        ),
        item(
            "svchost.exe",
            3180,
            0.6,
            62,
            0.3,
            0.0,
            icons::GEAR_SIX,
            t.secondary,
        ),
        item(
            "Notepad.exe",
            17048,
            0.4,
            43,
            0.0,
            0.0,
            icons::NOTEPAD,
            t.purple,
        ),
        Process {
            paused: true,
            ..item("Photos.exe", 7280, 0.0, 86, 0.0, 0.0, icons::IMAGE, t.blue)
        },
    ]
}

// 静态预览数据，从 60 秒前到现在，每秒一个点。磁盘和网络以 0.1 个单位保存。
#[rustfmt::skip]
    pub(super) fn samples(resource: Resource) -> &'static [u8; 61] {
        match resource {
            Resource::Cpu => &[
                21,24,22,28,33,28,34,55,39,43,22,24,29,25,30,36,28,35,29,48,52,
                44,65,72,58,54,39,40,35,33,46,28,27,31,25,24,31,29,42,43,34,
                28,37,33,45,61,48,49,37,25,27,23,29,34,27,22,33,45,39,30,32,
            ],
            Resource::Memory => &[
                44,44,45,45,44,44,46,46,47,48,49,48,48,50,52,52,53,55,58,58,59,
                59,60,58,58,59,59,55,53,54,54,52,47,46,47,45,45,44,46,46,46,
                49,50,49,53,54,54,53,56,52,53,52,53,53,54,55,55,54,55,56,56,
            ],
            Resource::Disk => &[
                19,22,14,20,35,76,27,33,39,32,22,73,112,39,61,50,45,14,23,25,25,
                12,19,32,60,48,39,42,34,75,107,142,88,82,31,34,26,45,28,34,42,
                35,79,60,28,25,81,46,18,27,35,22,18,38,74,117,103,68,93,147,124,
            ],
            Resource::Network => &[
                20,16,12,14,12,20,14,19,45,21,31,15,19,13,46,24,21,15,18,29,27,
                30,24,19,31,23,12,21,36,64,79,54,48,26,13,22,16,25,18,14,27,
                57,32,42,25,51,17,20,22,29,10,18,21,46,35,25,19,26,23,39,42,
            ],
        }
    }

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
