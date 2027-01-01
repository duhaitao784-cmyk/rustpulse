use super::history::{dated, history};
use super::*;
use crate::model::alerts::quiet::{Category, Suppression};
use chrono::Utc;

fn assert_mute_picker(w: &mut Window) {
    w.draw(vec![]);
    w.draw(vec![]);
    assert!(w.app.alerts.modal_open());
    for label in [
        "静音此应用",
        "15 分钟",
        "30 分钟",
        "1 小时",
        "2 小时",
        "直到本次退出",
        "永久静音",
    ] {
        assert!(w.visible(label).is_some(), "缺少 {label}");
    }
}

#[test]
fn quick_mute_from_toast_survives_restart_preserves_session_settings_and_can_be_ended_without_a_record()
 {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let event = memory_event(&mut w);
        report(&mut w, &event, Duration::ZERO);
        w.app.alerts.report.rules.single.cpu_percent = 89;
        assert_eq!(w.app.alerts.unread(), 1);
        w.click("静音");
        assert_mute_picker(&mut w);
        let before = Utc::now();
        w.click("30 分钟");
        assert!(!w.app.alerts.modal_open());
        assert_eq!(w.app.alerts.unread(), 1);
        assert_eq!(w.app.alerts.report.rules.single.cpu_percent, 89);
        let dir = w.app.data_dir.as_ref().unwrap().clone();
        let saved = crate::settings::load(&dir).unwrap();
        assert_eq!(saved.single.cpu_percent, 50);
        let until = saved
            .snoozes
            .find("CHROME.EXE", Scope::Single, before)
            .unwrap()
            .until
            .unwrap();
        assert!(until >= before + chrono::Duration::minutes(30));
        assert!(until <= Utc::now() + chrono::Duration::minutes(30));
        assert!(
            saved
                .snoozes
                .find("chrome.exe", Scope::Group, before)
                .is_none()
        );
        let mut next = Window::with_appearance(size, None, &dir);
        next.key(Key::Num5, Modifiers::CTRL);
        next.click("限时静音 1");
        next.draw(vec![]);
        assert!(next.visible("限时静音管理").is_some());
        assert!(
            next.labels
                .iter()
                .any(|(s, _)| s.contains("剩余") && s.contains("到期"))
        );
        next.click("提前解除");
        assert!(next.visible("限时静音 1").is_none());
        assert_eq!(crate::settings::load(&dir).unwrap(), Rules::default());
    }
}

#[test]
fn live_row_mutes_to_exit_or_permanently_and_never_changes_the_original_event() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let event = memory_event(&mut w);
        report(&mut w, &event, Duration::ZERO);
        w.key(Key::Num5, Modifiers::CTRL);
        w.click("静音");
        assert_mute_picker(&mut w);
        w.key(Key::Escape, Modifiers::NONE);
        assert!(!w.app.alerts.modal_open());
        assert_eq!(w.app.alerts.report.rules, Rules::default());
        w.click_with("chrome.exe", PointerButton::Secondary);
        assert_mute_picker(&mut w);
        w.click("直到本次退出");
        let dir = w.app.data_dir.clone().unwrap();
        assert!(!dir.join("alerts.ini").exists());
        assert!(w.visible("限时静音 1").is_some());
        w.click("静音");
        assert_mute_picker(&mut w);
        assert!(w.visible("静音至本次退出").is_some());
        w.click("永久静音");
        assert!(w.visible("限时静音 1").is_none());
        assert!(
            crate::settings::load(&dir)
                .unwrap()
                .effective("CHROME.exe", Scope::Single)
                .origin
                .muted
        );
        assert_eq!(
            w.app.alerts.report.events[0].origin.category(),
            Category::Normal
        );
        w.click("静音");
        w.draw(vec![]);
        w.click("解除主动静音");
        assert_eq!(crate::settings::load(&dir).unwrap(), Rules::default());
        assert_eq!(w.app.alerts.report.rules, Rules::default());
    }
}

fn open_ranking(size: Vec2, scope: Scope) -> Window {
    let mut w = Window::open(size);
    let base = if scope == Scope::Group {
        snapshots::group_event(&mut w)
    } else {
        memory_event(&mut w)
    };
    let mut event = dated(base, 1);
    event.status = Status::Recovered;
    let records = (0..4)
        .map(|i| {
            let mut e = event.clone();
            let delta = chrono::Duration::minutes(2 * i);
            e.start -= delta;
            e.last_high -= delta;
            Arc::make_mut(&mut e.trigger).wall_at -= delta;
            Arc::make_mut(&mut e.peak).wall_at -= delta;
            match i {
                1 => e.origin.suppress(Suppression::Cooldown(30)),
                2 => e.origin.suppress(Suppression::Session),
                3 => e.origin.muted = true,
                _ => {}
            }
            e
        })
        .collect();
    history(&mut w, records);
    w.click("统计分析");
    w.draw(vec![]);
    w
}

#[test]
fn ranking_and_archived_rows_target_the_original_scope_and_show_persistence_failures() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open_ranking(size, Scope::Group);
        let rule = w.visible("规则").unwrap();
        w.click_at(
            rule.center() - egui::vec2(56.0, 0.0),
            PointerButton::Primary,
        );
        assert_mute_picker(&mut w);
        w.click("15 分钟");
        let rules = &w.app.alerts.report.rules;
        assert!(
            rules
                .snoozes
                .find("chrome.exe", Scope::Group, Utc::now())
                .is_some()
        );
        assert!(
            rules
                .snoozes
                .find("chrome.exe", Scope::Single, Utc::now())
                .is_none()
        );
        w.click("chrome.exe");
        w.draw(vec![]);
        assert!(w.visible("共 4 条").is_some());
        w.click_with("chrome.exe", PointerButton::Secondary);
        assert_mute_picker(&mut w);
        w.click("提前解除");
        assert_eq!(w.app.alerts.report.rules, Rules::default());
        w.app.data_dir = None;
        w.click("静音");
        assert_mute_picker(&mut w);
        w.click("2 小时");
        w.draw(vec![]);
        assert!(
            w.visible("无法保存静音变更，仅本次运行生效，请检查提醒设置和目录权限")
                .is_some()
        );
        assert!(
            w.app
                .alerts
                .report
                .rules
                .snoozes
                .find("chrome.exe", Scope::Group, Utc::now())
                .is_some()
        );
        assert_eq!(
            w.app.alerts.report.archive.finished[0].origin.category(),
            Category::Normal
        );
    }
}

#[test]
fn notification_filter_and_breakdown_open_the_exact_class_and_copy_the_original_reason() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open_ranking(size, Scope::Single);
        w.click("静音");
        w.click("历史记录");
        assert!(w.visible("匹配 2 / 4 条").is_some());
        w.click("正常");
        assert!(w.visible("匹配 1 / 4 条").is_some());
        w.click("冷却");
        assert!(w.visible("匹配 1 / 4 条").is_some());
        w.click("快照");
        w.draw(vec![]);
        w.click("复制报告");
        assert!(w.copied.as_ref().unwrap().contains("通知冷却 30 分钟"));
        w.click("关闭");
        w.click("重置筛选");
        w.click("统计分析");
        w.draw(vec![]);
        if size == crate::MIN_SIZE {
            w.click("降噪");
        }
        for kind in Category::ALL {
            let label = kind.label();
            let target = if size == crate::MIN_SIZE {
                label.into()
            } else {
                format!("{label}  1")
            };
            w.click(&target);
            w.draw(vec![]);
            assert!(w.visible(label).is_some());
            assert!(w.visible("共 1 条").is_some());
            w.click("快照");
            w.draw(vec![]);
            w.click("复制报告");
            let summary = w.copied.as_ref().unwrap();
            match kind {
                Category::Normal => assert!(!summary.contains("静音") && !summary.contains("冷却")),
                Category::Manual => assert!(summary.contains("全局规则 · 静音")),
                Category::Temporary => assert!(summary.contains("静音至本次退出")),
                Category::Cooldown => assert!(summary.contains("通知冷却 30 分钟")),
            }
            w.click("关闭");
            w.click("返回统计");
            w.draw(vec![]);
        }
    }
}

#[test]
fn only_cooldown_simulates_eligible_alerts_and_commits_only_after_apply() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open_ranking(size, Scope::Single);
        w.click("规则");
        w.draw(vec![]);
        w.click("仅冷却");
        w.draw(vec![]);
        assert!(w.visible("近 7 天效果预览").is_some());
        assert!(w.visible("50.0%").is_some());
        assert!(w.visible("留存记录  ·  已排除 2 次静音").is_some());
        w.click("1 分钟");
        assert!(w.visible("0.0%").is_some());
        w.click("不限制");
        w.click("确定并返回");
        assert!(w.visible("近 7 天效果预览").is_some());
        w.click("5 分钟");
        w.click("确定并返回");
        w.draw(vec![]);
        assert!(w.visible("通知冷却 5 分钟").is_some());
        assert_eq!(w.app.alerts.report.rules, Rules::default());
        w.click("保存并应用");
        let rules = crate::settings::load(w.app.data_dir.as_ref().unwrap()).unwrap();
        let effective = rules.effective("chrome.exe", Scope::Single);
        assert_eq!(effective.cooldown_minutes, 5);
        assert!(!effective.origin.muted && !effective.origin.custom);
        assert_eq!(effective.limits, rules.single);
        assert_eq!(
            rules.effective("chrome.exe", Scope::Group).cooldown_minutes,
            0
        );
        assert_eq!(
            w.app.alerts.report.archive.finished[1].origin.quiet,
            Some(Suppression::Cooldown(30))
        );
        w.click("规则");
        w.draw(vec![]);
        w.click("冷却 5 分钟");
        w.draw(vec![]);
        w.click("1 小时");
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(w.visible("冷却 5 分钟").is_some());
        w.click("取消");
        assert_eq!(w.app.alerts.report.rules, rules);
    }
}

#[test]
fn custom_minutes_validate_presets_and_keep_the_custom_group_thresholds() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open_ranking(size, Scope::Group);
        w.click("规则");
        w.draw(vec![]);
        w.click("80%");
        w.click("30 秒");
        w.click("通知冷却");
        w.draw(vec![]);
        w.click("30 分钟");
        w.click("30");
        w.key(Key::A, Modifiers::CTRL | Modifiers::COMMAND);
        w.draw(vec![Event::Text("1441".into())]);
        w.draw(vec![]);
        assert!(w.visible("请输入 0 至 1440 的整数，单位为分钟。").is_some());
        w.click("确定并返回");
        assert!(w.visible("近 7 天效果预览").is_some());
        w.click("1441");
        w.key(Key::A, Modifiers::CTRL | Modifiers::COMMAND);
        w.draw(vec![Event::Text("73".into())]);
        w.click("确定并返回");
        w.draw(vec![]);
        assert!(w.visible("冷却 73 分钟").is_some());
        w.click("仅本次应用");
        let rules = &w.app.alerts.report.rules;
        let rule = rules.effective("Chrome.exe", Scope::Group);
        assert_eq!(
            (
                rule.cooldown_minutes,
                rule.limits.cpu_percent,
                rule.limits.seconds
            ),
            (73, 80, 30)
        );
        assert!(rule.origin.custom && !rule.origin.muted);
        assert!(!w.app.data_dir.as_ref().unwrap().join("alerts.ini").exists());
    }
}

#[test]
fn suppressed_events_alone_never_raise_a_toast_or_change_unread_counts() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let original = memory_event(&mut w);
    report(&mut w, &original, Duration::ZERO);
    w.click(icons::X);
    let mut events = vec![original.clone()];
    for (i, reason) in [
        Suppression::Session,
        Suppression::Until(Utc::now() + chrono::Duration::hours(1)),
        Suppression::Cooldown(10),
    ]
    .into_iter()
    .enumerate()
    {
        let mut e = original.clone();
        e.origin.suppress(reason);
        e.id = 2 + i as u64;
        events.insert(0, e);
        w.app.alerts.update(Report {
            events: events.clone(),
            last_id: 2 + i as u64,
            muted_count: 1 + i as u64,
            ..Default::default()
        });
        w.draw(vec![]);
        assert_eq!(w.app.alerts.unread(), 1);
        assert!(w.visible("查看提醒").is_none());
    }
}

#[test]
fn minimum_window_can_end_a_timed_mute_even_with_a_save_warning() {
    let mut w = Window::open(crate::MIN_SIZE);
    let event = memory_event(&mut w);
    report(&mut w, &event, Duration::ZERO);
    w.key(Key::Num5, Modifiers::CTRL);
    w.app.data_dir = None;
    w.click("静音");
    assert_mute_picker(&mut w);
    w.click("1 小时");
    w.draw(vec![]);
    assert!(
        w.visible("无法保存静音变更，仅本次运行生效，请检查提醒设置和目录权限")
            .is_some()
    );
    w.click("限时静音 1");
    w.draw(vec![]);
    assert!(w.visible("限时静音管理").is_some());
    w.click("提前解除");
    assert_eq!(w.app.alerts.report.rules, Rules::default());
    assert!(w.visible("限时静音 1").is_none());
}
