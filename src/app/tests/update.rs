use super::*;
use crate::update::{Package, Status};

#[test]
fn update_controls_are_visible_in_both_sizes_and_themes() {
    for size in [
        crate::MIN_SIZE,
        egui::vec2(520.0, 440.0),
        crate::INITIAL_SIZE,
    ] {
        for dark in [false, true] {
            let mut w = Window::open(size);
            if dark {
                w.click(icons::MOON);
            }
            w.click("关于");
            assert!(matches!(w.app.updater.status, Status::Idle));
            for (status, title, button) in [
                (Status::Idle, "版本更新", "检查更新"),
                (Status::Checking, "正在检查更新…", "取消"),
                (Status::Current, "已是最新版本", "重新检查"),
                (
                    Status::Available(Package::sample().release),
                    "发现新版本 v1.2.3",
                    "下载更新",
                ),
                (
                    Status::Downloading {
                        received: 100,
                        total: 200,
                    },
                    "正在下载  50%",
                    "取消",
                ),
                (Status::Failed("请检查网络后重试"), "更新未完成", "重试"),
                (
                    Status::Ready(Package::sample()),
                    "v1.2.3 已通过校验",
                    "重启并更新",
                ),
            ] {
                w.app.updater.status = status;
                w.draw(vec![]);
                w.draw(vec![]);
                for label in ["关于 RustPulse", "发布记录", title, button] {
                    assert!(w.visible(label).is_some(), "{size:?} {label}");
                }
                assert!(w.visible(title).unwrap().bottom() < w.visible(button).unwrap().top());
            }
            w.click("取消");
            assert!(!w.app.show_about);
            assert!(matches!(w.app.updater.status, Status::Idle));
        }
    }
}

#[test]
fn close_cancels_the_download_but_does_not_interrupt_replacement() {
    let mut w = Window::open(crate::MIN_SIZE);
    w.click("关于");
    w.app.updater.status = Status::Downloading {
        received: 1,
        total: 10,
    };
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.show_about);
    assert!(matches!(w.app.updater.status, Status::Idle));
    w.click("关于");
    w.app.updater.status = Status::Installing;
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.app.show_about);
    assert!(w.visible("正在更新并重启…").is_some());
    assert!(matches!(w.app.updater.status, Status::Installing));
}
