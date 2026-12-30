use super::*;
use crate::model::daily::{Day, Entry, Report, Summary};

fn report() -> Report {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
    let entry = |name: &str, pid: Option<u32>, cpu, avg: u64, peak: u64| Entry {
        name: name.into(),
        cpu_us: Some(cpu),
        observed_us: 10_000_000,
        key: pid.map(|pid| ProcessKey {
            pid,
            started: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(5)),
        }),
        byte_us: u128::from(avg) * 1_048_576 * 10_000_000,
        peak_bytes: peak * 1_048_576,
    };
    let day = Day {
        date: today,
        covered_us: 10_000_000,
        capacity_us: 40_000_000,
        rows: vec![
            entry("browser.exe", None, 3_500_000, 180, 650),
            entry("edit.exe", None, 2_000_000, 300, 400),
            entry("browser.exe", Some(51), 1_500_000, 90, 250),
            entry("browser.exe", Some(510), 2_000_000, 90, 400),
            entry("edit.exe", Some(612), 2_000_000, 300, 400),
        ],
    };
    let prev = Day {
        date: today.pred_opt().unwrap(),
        rows: vec![entry("yesterday.exe", None, 1_000_000, 250, 300)],
        ..day.clone()
    };
    Report {
        data: Summary {
            today: day,
            yesterday: Some(prev),
        },
        ..Default::default()
    }
}

fn open(size: Vec2) -> Window {
    let mut w = Window::open(size);
    w.app.daily.update(report());
    w.key(Key::Num7, Modifiers::CTRL);
    assert_eq!(w.app.page, Page::Daily);
    assert!(w.visible("资源排行榜").is_some());
    w
}

#[test]
fn calendar_filters_rankings_and_an_open_detail_does_not_change_on_refresh() {
    let mut w = open(crate::INITIAL_SIZE);
    assert!(w.visible("有效统计  00:00:10").is_some());
    assert!(w.visible("3.50 秒").unwrap().top() < w.visible("2.00 秒").unwrap().top());
    assert!(w.visible("300.0 MiB").unwrap().top() < w.visible("180.0 MiB").unwrap().top());
    w.click("峰值");
    assert!(w.visible("650.0 MiB").unwrap().top() < w.visible("400.0 MiB").unwrap().top());
    w.click("昨天");
    assert!(w.visible("2026-01-31").is_some());
    assert!(w.visible("yesterday.exe").is_some());
    assert!(w.visible("browser.exe").is_none());
    w.click("今天");
    w.click("3.50 秒");
    w.draw(vec![]);
    assert!(w.app.daily.modal_open());
    let mut changed = report();
    changed.data.today.rows[0].cpu_us = Some(5_500_000);
    w.app.daily.update(changed);
    w.key(Key::Num2, Modifiers::CTRL);
    assert_eq!(w.app.page, Page::Daily);
    w.click("复制详情");
    let text = w.copied.as_deref().unwrap();
    assert!(text.contains("2026-02-01") && text.contains("第 1 名"));
    assert!(text.contains("3.50 秒") && text.contains("8.75%"));
    assert!(text.contains("180.0 MiB") && text.contains("650.0 MiB"));
    assert!(!text.contains("5.50 秒"));
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("5.50 秒").is_some());
}

#[test]
fn pid_search_and_local_storage_confirmation_work_even_in_the_smallest_window() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open(size);
        w.click("独立进程");
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("51".into())]);
        w.draw(vec![]);
        assert!(w.visible("PID 51").is_some());
        assert!(w.visible("PID 510").is_none());
        assert!(w.visible("3").is_some());
        w.click("PID 51");
        w.draw(vec![]);
        assert!(w.visible("进程实例").is_some());
        w.click("复制详情");
        assert!(w.copied.as_deref().unwrap().contains("PID 51  ·"));
        w.click("关闭");
        w.key(Key::Escape, Modifiers::NONE);
        if size == crate::MIN_SIZE {
            w.click("内存榜");
            assert!(w.visible("内存占用榜").is_some());
            w.click("峰值");
            assert!(w.visible("400.0 MiB").is_some());
        }
        w.click("保存日报");
        w.draw(vec![]);
        assert!(w.visible("开启保存").is_some());
        assert!(w.visible(r"data\daily-v1.json").is_some());
        w.click("取消");
        assert!(!w.app.daily.modal_open());
        assert!(!w.app.daily.report.saving);
        let mut enabled = report();
        enabled.saving = true;
        w.app.daily.update(enabled);
        w.draw(vec![]);
        w.click("已开启保存");
        w.draw(vec![]);
        assert!(w.visible("关闭并清除").is_some());
        assert!(w.visible(r"data\daily-v1.json").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.app.daily.report.saving);
    }
}

#[test]
fn sidebar_is_usable_while_performance_is_paused_and_empty_days_are_honest() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        w.app.live.paused = true;
        let mut initial = report();
        initial.data.yesterday = None;
        w.app.daily.update(initial);
        w.click_page(Page::Daily);
        assert_eq!(w.app.page, Page::Daily);
        assert!(w.app.live.paused);
        w.click("昨天");
        assert!(w.visible("昨天没有有效统计").is_some());
        assert!(w.visible("browser.exe").is_none());
        w.click("今天");
        w.click_theme("深色");
        assert_eq!(w.ctx.theme(), egui::Theme::Dark);
        w.click_theme("浅色");
        assert_eq!(w.ctx.theme(), egui::Theme::Light);
        w.click_page(Page::Daily);
        assert_eq!(w.ctx.theme(), egui::Theme::Light);
        assert!(w.app.live.paused);
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("NO_MATCH".into())]);
        w.draw(vec![]);
        assert!(w.visible("没有匹配的上榜进程").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.visible("browser.exe").is_some());
    }
}
