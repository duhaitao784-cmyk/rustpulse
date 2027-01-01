use super::*;
use crate::model::{
    alerts::{Alert, AlertSnapshot, Limits, Metric, Report, Rules, Scope, Status},
    history::{Rankings, WINDOW},
    process_history::Frame,
};
use std::sync::Arc;

mod applications;
mod history;
mod quiet;
mod snapshots;

fn memory_event(w: &mut Window) -> Alert {
    let mut data = sample();
    data.sample.local_time = "09:25:41".into();
    data.processes[0].memory_bytes = Some(3 << 30);
    data.processes[1].parent_pid = Some(data.processes[0].key.pid);
    data.processes[1].memory_bytes = Some(512 << 20);
    data.sample.rankings = Rankings::capture(&data.processes);
    data.sample.process_history = Frame::capture(&data.processes);
    let process = &data.processes[0];
    let wall_at = "2026-12-31T09:25:41+08:00"
        .parse::<chrono::DateTime<chrono::FixedOffset>>()
        .unwrap();
    let trigger = Arc::new(AlertSnapshot {
        at: Some(data.sample.at),
        wall_at,
        value: 3072.0,
        readings: data.sample.process_history.get(process.key).unwrap(),
        members: 1,
        top: Vec::new(),
    });
    let mut peak = (*trigger).clone();
    peak.at = peak.at.map(|at| at - Duration::from_secs(5));
    peak.wall_at -= Duration::from_secs(5);
    peak.value = 3584.0;
    peak.readings.memory_bytes = Some(3584 << 20);
    let event = Alert {
        id: 1,
        scope: Scope::Single,
        origin: Default::default(),
        key: process.key,
        name: process.name.as_str().into(),
        metric: Metric::Memory,
        limit: 2048.0,
        seconds: 15,
        start: wall_at - Duration::from_secs(15),
        trigger,
        peak: Arc::new(peak),
        last_high: wall_at,
        duration: Duration::from_secs(15),
        status: Status::Active,
        notification: Default::default(),
    };
    w.app.update_data(Ok(data));
    event
}

fn report(w: &mut Window, event: &Alert, elapsed: Duration) {
    w.app.alerts.update(Report {
        events: vec![event.clone()],
        last_id: event.id,
        at: Some(event.trigger.at.unwrap() + elapsed),
        time: Some(event.trigger.time()),
        ..Default::default()
    });
    w.draw(vec![]);
    w.draw(vec![]);
}

#[test]
fn group_and_single_settings_remain_independent_and_restore_together() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        w.click_page(Page::Alerts);
        w.click("提醒设置");
        w.draw(vec![]);
        w.click("25%");
        w.click("进程组");
        w.click("CPU 占用");
        w.click("80%");
        w.click("内存占用");
        w.click("2 GiB");
        w.click("30 秒");
        w.click("后台通知");
        w.click("单进程");
        w.click("5 秒");
        w.click("进程组");
        assert_eq!(w.app.alerts.report.rules, Rules::default());
        w.click("仅本次应用");
        w.draw(vec![]);
        let rules = &w.app.alerts.report.rules;
        assert_eq!(
            rules.single,
            Limits {
                cpu_percent: 25,
                seconds: 5,
                ..Rules::default().single
            }
        );
        assert_eq!(
            rules.group,
            Limits {
                cpu_percent: 80,
                seconds: 30,
                ..Rules::default().single
            }
        );
        assert!(!rules.desktop);
        assert!(w.visible("仅进程组").is_some());
        assert!(
            w.visible(if size == crate::MIN_SIZE {
                "≥ 80%  ·  30 秒"
            } else {
                "≥ 80%  ·  持续 30 秒"
            })
            .is_some()
        );
        w.click("单进程");
        assert!(
            w.visible(if size == crate::MIN_SIZE {
                "≥ 25%  ·  5 秒"
            } else {
                "≥ 25%  ·  持续 5 秒"
            })
            .is_some()
        );
        w.click("提醒设置");
        w.draw(vec![]);
        w.click("恢复默认");
        w.click("仅本次应用");
        assert_eq!(w.app.alerts.report.rules, Rules::default());
    }
}

#[test]
fn group_alert_opens_the_marked_group_then_the_exited_member_with_the_filter_intact() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut event = memory_event(&mut w);
        event.scope = Scope::Group;
        Arc::make_mut(&mut event.trigger).members = 2;
        Arc::make_mut(&mut event.trigger).value = 3584.0;
        event.status = Status::GroupEnded;
        let mut later = sample();
        later.sample.at = event.trigger.at.unwrap() + Duration::from_secs(1);
        later.processes.truncate(1);
        later.sample.process_history = Frame::capture(&later.processes);
        w.app.update_data(Ok(later));
        report(&mut w, &event, Duration::from_secs(1));
        assert!(w.visible("进程组 内存 持续高占用").is_some());
        w.click("查看提醒");
        w.draw(vec![]);
        w.click("仅进程组");
        w.click("已结束");
        assert!(w.visible("组已解散").is_some());
        w.click("进程组 · 2 个");
        w.draw(vec![]);
        assert!(w.visible("选中时刻  09:25:41  ·  内存  3.50 GiB").is_some());
        assert!(w.visible("进程详情").is_none());
        w.click("成员排行");
        w.draw(vec![]);
        w.click("Code.exe");
        w.draw(vec![]);
        assert!(
            w.visible("选中时刻  09:25:41  ·  内存  512.0 MiB")
                .is_some()
        );
        for _ in 0..3 {
            w.key(Key::Escape, Modifiers::NONE);
            w.draw(vec![]);
        }
        assert!(w.visible("进程回溯").is_none());
        assert!(w.visible("组已解散").is_some());
        // 筛选下收到的单进程提醒不能被自动标为已读。
        let single = Alert {
            id: 2,
            scope: Scope::Single,
            trigger: Arc::new(AlertSnapshot {
                members: 1,
                ..(*event.trigger).clone()
            }),
            name: "another.exe".into(),
            ..event.clone()
        };
        w.app.alerts.update(Report {
            events: vec![single, event],
            last_id: 2,
            ..Default::default()
        });
        w.draw(vec![]);
        w.draw(vec![]);
        assert_eq!(w.app.alerts.unread(), 1);
        w.click("查看提醒");
        w.draw(vec![]);
        assert!(w.visible("another.exe").is_some());
        assert_eq!(w.app.alerts.unread(), 0);
    }
}

#[test]
fn compact_bell_exposes_the_unread_count_on_hover_without_marking_it_read() {
    let mut w = Window::open(crate::MIN_SIZE);
    w.app.alerts.report.last_id = 123;
    let bell = w
        .ctx
        .read_response(crate::ui::sidebar::page_id(Page::Alerts))
        .unwrap();
    w.draw(vec![Event::PointerMoved(bell.rect.center())]);
    // 测试时钟每帧走 1/60 秒，等待悬浮提示出现。
    for _ in 0..45 {
        w.draw(vec![]);
    }
    assert!(w.visible("资源提醒 · 123 条未读  Ctrl+5").is_some());
    assert_eq!(w.app.alerts.unread(), 123);
}

#[test]
fn paused_view_gets_a_toast_and_review_opens_the_exact_memory_sample() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let event = memory_event(&mut w);
    let mut now = sample();
    now.processes.remove(0);
    w.app.update_data(Ok(now));
    w.click("实时 · 1 秒");
    report(&mut w, &event, Duration::from_secs(1));
    assert!(w.app.live.paused);
    assert_eq!(w.app.page, Page::Processes);
    assert_eq!(w.app.alerts.unread(), 1);
    assert!(w.visible("内存 持续高占用").is_some());
    w.click("查看提醒");
    assert_eq!(w.app.page, Page::Alerts);
    assert_eq!(w.app.alerts.unread(), 0);
    for label in [
        "09:25:41",
        "3.00 GiB",
        "3.50 GiB",
        "阈值 2 GiB",
        "chrome.exe",
    ] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    w.click("回溯");
    w.draw(vec![]);
    assert!(!w.app.live.paused);
    assert!(w.app.performance.reviewing());
    for label in ["性能回溯", "09:25:41", "内存 使用率", "chrome.exe"] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.performance.reviewing());
}

#[test]
fn clicking_an_exited_alert_replays_only_the_original_process_and_returns_to_the_filter() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut event = memory_event(&mut w);
        event.status = Status::Exited;
        let mut newer = sample();
        newer.sample.at = event.trigger.at.unwrap() + Duration::from_secs(1);
        newer.processes[0].key.started = event.key.started.map(|at| at + Duration::from_nanos(100));
        newer.processes[0].memory_bytes = Some(9 << 30);
        newer.sample.process_history = Frame::capture(&newer.processes);
        w.app.update_data(Ok(newer));
        w.app.live.paused = true;
        report(&mut w, &event, Duration::from_secs(1));
        w.key(Key::Num5, Modifiers::CTRL);
        w.click("已结束");
        w.click("chrome.exe");
        w.draw(vec![]);
        assert!(!w.app.live.paused);
        for label in [
            "进程回溯",
            "内存工作集",
            "峰值  3.00 GiB",
            "选中时刻  09:25:41  ·  内存  3.00 GiB",
        ] {
            assert!(w.visible(label).is_some(), "{label}");
        }
        assert!(w.visible("峰值  9.00 GiB").is_none());
        w.click("进程组");
        assert!(w.visible("选中时刻  09:25:41  ·  内存  3.50 GiB").is_some());
        assert!(w.visible("峰值  3.50 GiB").is_some());
        assert!(w.visible("进程详情").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        assert_eq!(w.app.page, Page::Alerts);
        assert!(w.visible("进程回溯").is_none());
        assert!(w.visible("回溯").is_some());
        event.status = Status::Active;
        report(&mut w, &event, Duration::from_secs(2));
        assert!(w.visible("暂无已结束的提醒").is_some());
    }
}

#[test]
fn group_members_follow_the_frozen_alert_time_even_after_live_history_expires() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut event = memory_event(&mut w);
    event.status = Status::Recovered;
    // 子进程 PID 被复用，整组峰值也移到后来的采样。打开排行仍须定位提醒时刻。
    let mut next = sample();
    next.sample.at = event.trigger.at.unwrap() + Duration::from_secs(30);
    next.sample.local_time = "09:26:11".into();
    next.processes[1].parent_pid = Some(event.key.pid);
    next.processes[1].key.started = event.key.started.map(|at| at + Duration::from_nanos(100));
    next.processes[1].name = "replacement.exe".into();
    next.processes[1].memory_bytes = Some(7 << 30);
    next.sample.process_history = Frame::capture(&next.processes);
    w.app.update_data(Ok(next));
    report(&mut w, &event, Duration::from_secs(30));
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("已结束");
    w.click("chrome.exe");
    w.draw(vec![]);

    let mut later = sample();
    later.sample.at = event.trigger.at.unwrap() + WINDOW + Duration::from_secs(31);
    w.app.update_data(Ok(later));
    assert_eq!(w.app.live.history.len(), 1);
    w.click("进程组");
    w.click("成员排行");
    w.draw(vec![]);
    assert!(w.visible("replacement.exe").is_none());
    w.click("Code.exe");
    w.draw(vec![]);
    assert!(w.visible("进程回溯").is_some());
    assert!(
        w.visible("选中时刻  09:25:41  ·  内存  512.0 MiB")
            .is_some()
    );
    assert!(w.visible("峰值  512.0 MiB").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    w.draw(vec![]);
    assert!(w.visible("Code.exe").is_some());
    // 背后的提醒时长也是 15 秒，点击最上层的时间范围按钮。
    let short = w.labels.iter().rev().find(|(s, _)| s == "15 秒").unwrap().1;
    w.click_at(short.center(), PointerButton::Primary);
    assert!(w.visible("replacement.exe").is_some());
    w.click("读取 I/O");
    w.click("返回曲线");
    w.draw(vec![]);
    assert!(w.visible("选中时刻  09:25:41  ·  内存  3.50 GiB").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("进程回溯").is_none());
    event.status = Status::Active;
    report(&mut w, &event, WINDOW + Duration::from_secs(31));
    assert!(w.visible("暂无已结束的提醒").is_some());
}

#[test]
fn an_expired_trigger_can_still_open_the_process_samples_that_remain() {
    let mut w = Window::open(crate::MIN_SIZE);
    let event = memory_event(&mut w);
    let elapsed = WINDOW + Duration::from_secs(1);
    let mut newer = sample();
    newer.sample.at = event.trigger.at.unwrap() + elapsed;
    newer.sample.local_time = "09:35:42".into();
    newer.processes[0].memory_bytes = Some(4 << 30);
    newer.sample.process_history = Frame::capture(&newer.processes);
    w.app.update_data(Ok(newer));
    report(&mut w, &event, elapsed);
    w.key(Key::Num5, Modifiers::CTRL);
    assert!(w.visible("已过期").is_some());
    assert!(w.visible("回溯").is_none());
    w.click("chrome.exe");
    w.draw(vec![]);
    assert!(w.visible("原时刻已过期或缺少采样，显示现有读数").is_some());
    assert!(w.visible("峰值  4.00 GiB").is_some());
}

#[test]
fn incoming_alerts_stay_unread_while_reviewing_a_process() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut event = memory_event(&mut w);
    report(&mut w, &event, Duration::ZERO);
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("chrome.exe");
    w.draw(vec![]);
    assert!(w.visible("进程回溯").is_some());
    event.id += 1;
    event.name = "other.exe".into();
    event.key.pid += 1;
    report(&mut w, &event, Duration::from_secs(1));
    assert_eq!(w.app.alerts.unread(), 1);
    assert!(w.visible("查看提醒").is_none());
    assert!(w.visible("chrome.exe").is_some());
    w.click("关闭");
    w.draw(vec![]);
    assert_eq!(w.app.alerts.unread(), 0);
    assert!(w.visible("other.exe").is_some());
}

#[test]
fn session_settings_apply_only_after_confirmation_and_cancel_preserves_them() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        w.click_page(Page::Alerts);
        assert_eq!(w.app.page, Page::Alerts);
        assert!(w.visible("暂无持续高占用提醒").is_some());
        w.click("提醒设置");
        w.draw(vec![]);
        assert!(w.app.alerts.modal_open());
        w.key(Key::Num1, Modifiers::CTRL);
        assert_eq!(w.app.page, Page::Alerts);
        w.click("CPU 占用");
        w.click("512 MiB");
        w.click("5 秒");
        w.click("后台通知");
        assert_eq!(w.app.alerts.report.rules, Rules::default());
        w.click("仅本次应用");
        assert!(!w.app.alerts.modal_open());
        let expected = Rules {
            single: Limits {
                cpu_enabled: false,
                memory_mib: 512,
                seconds: 5,
                ..Rules::default().single
            },
            desktop: false,
            ..Rules::default()
        };
        assert_eq!(w.app.alerts.report.rules, expected);
        w.click("提醒设置");
        w.draw(vec![]);
        w.click("恢复默认");
        w.click("取消");
        assert_eq!(w.app.alerts.report.rules, expected);
        w.click("提醒设置");
        w.draw(vec![]);
        w.click("恢复默认");
        w.click("仅本次应用");
        assert_eq!(w.app.alerts.report.rules, Rules::default());
    }
}

#[test]
fn dismissal_preserves_unread_and_filtering_keeps_expired_events_without_a_history_link() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut event = memory_event(&mut w);
        report(&mut w, &event, Duration::ZERO);
        w.click(icons::X);
        report(&mut w, &event, Duration::from_secs(1));
        assert_eq!(w.app.alerts.unread(), 1);
        assert!(w.visible("查看提醒").is_none());
        w.key(Key::Num5, Modifiers::CTRL);
        assert_eq!(w.app.page, Page::Alerts);
        assert_eq!(w.app.alerts.unread(), 0);
        assert!(w.visible("阈值 2 GiB").is_some());
        w.click("已结束");
        assert!(w.visible("暂无已结束的提醒").is_some());
        event.status = Status::Exited;
        report(&mut w, &event, WINDOW);
        assert!(w.visible("已退出").is_some());
        assert!(w.visible("回溯").is_some());
        report(&mut w, &event, WINDOW + Duration::from_millis(1));
        assert!(w.visible("已过期").is_some());
        assert!(w.visible("回溯").is_none());
        w.click("持续中");
        assert!(w.visible("已退出").is_none());
        w.key(Key::Num1, Modifiers::CTRL);
        event.id += 1;
        event.status = Status::Active;
        report(&mut w, &event, Duration::ZERO);
        assert!(w.visible("查看提醒").is_some());
        w.click("查看提醒");
        assert!(w.visible("chrome.exe").is_some());
        assert_eq!(w.app.alerts.unread(), 0);
    }
}

#[test]
fn a_delayed_reminder_distinguishes_recovery_from_an_ongoing_high_reading() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut event = memory_event(&mut w);
    report(&mut w, &event, Duration::ZERO);
    assert!(w.visible("已恢复").is_none());
    event.status = Status::Recovered;
    report(&mut w, &event, Duration::from_secs(1));
    assert!(w.visible("已恢复").is_some());
    assert_eq!(w.app.alerts.unread(), 1);
    w.click("查看提醒");
    assert!(w.visible("已恢复").is_some());
}

#[test]
fn invalid_input_cannot_apply_a_partial_rule_and_escape_discards_the_draft() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("提醒设置");
    w.draw(vec![]);
    w.click("512 MiB");
    w.click("50");
    w.key(Key::A, Modifiers::CTRL);
    w.draw(vec![Event::Text("101".into())]);
    w.draw(vec![]);
    assert!(w.visible("CPU 阈值请输入 1 至 100 的整数。").is_some());
    w.click("仅本次应用");
    assert!(w.app.alerts.modal_open());
    assert_eq!(w.app.alerts.report.rules, Rules::default());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.alerts.modal_open());
    assert_eq!(w.app.alerts.report.rules, Rules::default());
}

#[test]
fn a_modal_never_silently_consumes_the_alert_beneath_it() {
    for page in [Page::Processes, Page::Alerts] {
        let mut w = Window::open(crate::INITIAL_SIZE);
        w.app.page = page;
        w.draw(vec![]);
        w.click("关于");
        assert!(w.app.show_about);
        let event = memory_event(&mut w);
        report(&mut w, &event, Duration::ZERO);
        assert_eq!(w.app.alerts.unread(), 1);
        assert!(w.visible("查看提醒").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        if page == Page::Processes {
            w.click("查看提醒");
        }
        assert_eq!(w.app.page, Page::Alerts);
        assert_eq!(w.app.alerts.unread(), 0);
        assert!(w.visible("3.00 GiB").is_some());
    }
}

#[test]
fn incoming_events_respect_filters_until_the_user_requests_the_latest_record() {
    for filter in ["持续中", "已结束"] {
        let mut w = Window::open(crate::INITIAL_SIZE);
        let mut old = memory_event(&mut w);
        old.status = Status::Exited;
        report(&mut w, &old, Duration::ZERO);
        w.key(Key::Num5, Modifiers::CTRL);
        w.click(filter);
        let new = Alert {
            id: 2,
            name: "new.exe".into(),
            status: Status::Active,
            key: ProcessKey {
                pid: 3610,
                ..old.key
            },
            ..old.clone()
        };
        w.app.alerts.update(Report {
            events: vec![new, old],
            last_id: 2,
            ..Default::default()
        });
        w.draw(vec![]);
        w.draw(vec![]);
        if filter == "持续中" {
            assert!(w.visible("chrome.exe").is_none());
            assert!(w.visible("查看提醒").is_none());
        } else {
            assert!(w.visible("chrome.exe").is_some());
            // 浮层会显示新进程的名字，表格仍只显示已结束的旧进程。
            assert_eq!(
                w.labels
                    .iter()
                    .filter(|(name, _)| name == "new.exe")
                    .count(),
                1
            );
            assert!(w.visible("new.exe").is_some());
            assert_eq!(w.app.alerts.unread(), 1);
            w.click("查看提醒");
            assert!(w.visible("chrome.exe").is_some());
        }
        assert!(w.visible("new.exe").is_some());
        assert_eq!(w.app.alerts.unread(), 0);
    }
}
