use super::*;
use crate::model::system::{GraphicsCard, SystemDrive, SystemInfo};

fn workstation() -> SystemInfo {
    SystemInfo {
        collected_at: "10:25:45".into(),
        host: Some("WORKSTATION-42".into()),
        device: Some("Test Devices · Studio".into()),
        cpu: Some("Test CPU 420".into()),
        physical_cores: Some(6),
        logical_cpus: Some(12),
        installed_bytes: Some(32 << 30),
        usable_bytes: Some(31 << 30),
        graphics: vec![
            GraphicsCard {
                name: "Test integrated GPU".into(),
                dedicated_bytes: None,
            },
            GraphicsCard {
                name: "Test dedicated GPU".into(),
                dedicated_bytes: Some(6 << 30),
            },
        ],
        board: Some("Test board".into()),
        bios: Some("F12".into()),
        drive: SystemDrive {
            mount: Some("D:".into()),
            model: Some("Test drive".into()),
            medium: Some("SSD"),
            bus: Some("SATA"),
            file_system: Some("NTFS".into()),
            volume_bytes: Some(480 << 30),
        },
        os: Some("Test OS".into()),
        version: Some("Test version".into()),
        build: Some("10000.9999".into()),
        arch: "aarch64".into(),
        boot_time: Some(1_700_000_000),
    }
}

#[test]
fn system_fields_use_the_snapshot_even_when_processes_are_paused() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.click("实时 · 1 秒");
    w.app.system = crate::ui::pages::SystemPage::with_info(workstation());
    w.key(Key::Num3, Modifiers::CTRL);
    for text in [
        "配置更新于 10:25:45",
        "WORKSTATION-42",
        "Test Devices · Studio",
        "Test CPU 420",
        "6 个物理核心  ·  12 个逻辑处理器",
        "已安装 32.00 GiB",
        "系统可用总量 31.00 GiB",
        "显卡 1",
        "Test integrated GPU",
        "显卡 2",
        "Test dedicated GPU",
        "专用显存 6.00 GiB",
        "Test board",
        "F12",
        "Test drive",
        "SATA SSD",
        "D:  ·  NTFS  ·  480.00 GiB",
        "Test OS",
        "Test version",
        "10000.9999",
        "64 位  ·  aarch64",
        "上次启动",
        "系统运行时间",
    ] {
        assert!(w.visible(text).is_some(), "未显示 {text}");
    }
    assert!(w.app.live.paused);
    w.app.update_data(Err("进程采集失败"));
    w.draw(vec![]);
    assert!(w.visible("Test board").is_some());
    assert!(w.visible("刷新配置").is_some());
}

#[test]
fn missing_fields_are_explicit_and_small_window_reaches_the_last_row() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.key(Key::Num3, Modifiers::CTRL);
    assert!(w.visible("—").is_some());
    assert!(w.visible("示例数据").is_none());
    assert!(w.visible("TEST-WORKSTATION").is_some());
    let mut info = workstation();
    info.cpu = Some("Long Processor Name ".repeat(10));
    info.device = Some("Long Model ".repeat(20));
    w.app.system = crate::ui::pages::SystemPage::with_info(info);
    w.screen = Rect::from_min_size(Pos2::ZERO, crate::MIN_SIZE);
    w.draw(vec![]);
    w.draw(vec![]);
    assert!(w.visible("系统运行时间").is_some());
    assert!(w.visible("WORKSTATION-42").is_some());
    assert!(w.visible("处理器").is_some());
    assert!(w.visible("核心与线程").unwrap().bottom() < w.visible("运行中").unwrap().top());
    assert!(w.visible("时区").is_none());
    w.scroll_down(egui::pos2(200.0, 153.0));
    assert!(w.visible("时区").is_some());
    assert!(w.visible("上次启动").is_some());
    assert!(w.visible("D:  ·  NTFS  ·  480.00 GiB").is_some());
}
