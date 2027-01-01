use super::*;

fn open(size: Vec2) -> Window {
    let mut w = Window::open(size);
    let mut group = dated(snapshots::group_event(&mut w), 1);
    group.status = Status::Stopped;
    let mut high = dated(group.clone(), 2);
    high.name = "CHROME.EXE".into();
    high.origin = Origin {
        quiet: None,
        custom: true,
        muted: true,
    };
    let peak = Arc::make_mut(&mut high.peak);
    peak.value = 4608.0;
    peak.readings.memory_bytes = Some(4608 << 20);
    let mut single = dated(memory_event(&mut w), 1);
    single.status = Status::Recovered;
    single.key.pid = 876;
    let mut other = dated(single.clone(), 6);
    other.name = "other-chrome.exe".into();
    other.duration = Duration::from_secs(35);
    other.origin.muted = true;
    other.key.pid = 678;
    history(&mut w, vec![group, high, single, other]);
    w.click("统计分析");
    w.draw(vec![]);
    w
}

#[test]
fn application_drilldown_matches_exact_name_and_scope_and_opens_the_original_peak() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open(size);
        assert!(w.visible("4 次").is_some());
        assert!(w.visible("2 个").is_some());
        assert!(w.visible("35 秒").is_some());
        w.click("近 7 天");
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("ChRo".into())]);
        w.click("chrome.exe");
        w.draw(vec![]);
        assert!(w.visible("返回统计").is_some());
        assert!(w.visible("进程组  ·  chrome.exe").is_some());
        assert!(w.visible("共 2 条").is_some());
        assert!(w.visible("other-chrome.exe").is_none());
        w.click("快照");
        w.draw(vec![]);
        assert!(w.visible("仅存快照").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.visible("重置筛选").is_some());
        assert!(w.visible("ChRo").is_some());
        w.click(if size == crate::MIN_SIZE {
            "内存 4.50GiB"
        } else {
            "4.50 GiB"
        });
        w.draw(vec![]);
        assert!(w.visible("仅存快照").is_some());
        w.click("复制报告");
        let text = w.copied.as_ref().unwrap();
        for field in [
            "CHROME.EXE",
            "应用规则 · 静音",
            "峰值快照",
            "4.50 GiB",
            "child-4.exe",
        ] {
            assert!(text.contains(field), "{field} 应出现在 {text}");
        }
        w.click("关闭");
        assert!(w.visible("提醒总数").is_some());
        assert!(w.visible("返回统计").is_none());
        assert_eq!(w.app.alerts.unread(), 0);
    }
}

#[test]
fn chart_day_opens_only_filtered_rows_and_preserves_the_selected_period() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open(size);
        w.click("近 7 天");
        if size == crate::MIN_SIZE {
            w.click("趋势");
        }
        assert!(w.visible("内存  4 次").is_some());
        let date = chrono::Local::now().date_naive().pred_opt().unwrap();
        let label = date.format("%m-%d").to_string();
        w.click(&label);
        w.draw(vec![]);
        assert!(w.visible(&date.to_string()).is_some());
        assert!(w.visible("共 2 条").is_some());
        w.click("返回统计");
        w.draw(vec![]);
        assert!(w.visible("内存  4 次").is_some());
        w.click("进程组");
        w.click(&label);
        w.draw(vec![]);
        assert!(w.visible("共 1 条").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        w.click("昨天");
        w.click(&format!("{date}  ·  共 1 次"));
        w.draw(vec![]);
        assert!(w.visible("返回统计").is_some());
        w.click("返回统计");
        w.click("静音");
        assert!(w.visible("0 个").is_some());
        w.click("重置筛选");
        assert!(w.visible("4 次").is_some());
        assert!(w.visible("重置筛选").is_none());
    }
}

#[test]
fn sort_filter_and_rule_editing_share_the_current_scope_without_rewriting_history() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = open(size);
        w.click("单次最长");
        w.click("other-chrome.exe");
        w.draw(vec![]);
        assert!(w.visible("单进程  ·  other-chrome.exe").is_some());
        w.click("返回统计");
        w.click("累计时长");
        w.click("规则");
        w.draw(vec![]);
        assert!(w.visible("添加应用规则").is_some());
        assert!(
            w.visible("按主进程名称匹配，对每个匹配的组单独计时。")
                .is_some()
        );
        w.click("80%");
        w.click("30 秒");
        w.click("保存并应用");
        w.draw(vec![]);
        let rules = &w.app.alerts.report.rules;
        let group = rules.effective("chrome.EXE", Scope::Group);
        assert!(group.origin.custom);
        assert_eq!((group.limits.seconds, group.limits.cpu_percent), (30, 80));
        assert!(!rules.effective("chrome.exe", Scope::Single).origin.custom);
        assert!(w.app.data_dir.as_ref().unwrap().join("alerts.ini").exists());
        w.click("规则");
        w.draw(vec![]);
        assert!(w.visible("编辑应用规则").is_some());
        w.click("取消");
        w.draw(vec![]);
        assert!(w.visible("提醒总数").is_some());
        w.click("静音");
        w.click("进程组");
        w.click("内存");
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("12648".into())]);
        assert!(w.visible("1 个").is_some());
        w.click("历史记录");
        assert!(w.visible("匹配 1 / 4 条").is_some());
        w.click("统计分析");
        assert!(w.visible("CHROME.EXE").is_some());
        w.click("CPU");
        assert!(w.visible("没有匹配的提醒").is_some());
        w.click("重置筛选");
        assert!(w.visible("4 次").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.visible("共 4 条").is_some());
    }
}

#[test]
fn session_only_statistics_update_in_place_and_replay_only_available_samples() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut event = dated(snapshots::group_event(&mut w), 0);
    event.origin.muted = true;
    w.app.live.paused = true;
    let update = |w: &mut Window, e: &Alert| {
        w.app.alerts.update(Report {
            events: vec![e.clone()],
            last_id: e.id,
            muted_count: 1,
            at: e.peak.at,
            ..Default::default()
        });
        w.draw(vec![]);
    };
    update(&mut w, &event);
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("提醒历史");
    w.click("统计分析");
    assert!(w.visible("1 个").is_some());
    assert!(w.visible("20 秒").is_some());
    event.duration = Duration::from_secs(65);
    update(&mut w, &event);
    assert!(w.visible("1 分 5 秒").is_some());
    w.click("4.00 GiB");
    w.draw(vec![]);
    assert!(w.app.live.paused);
    w.click("定位峰值");
    w.draw(vec![]);
    assert!(w.app.replay.is_some());
    w.key(Key::Escape, Modifiers::NONE);
    w.draw(vec![]);
    w.draw(vec![]);
    w.click("关闭");
    assert!(w.visible("提醒总数").is_some());
    let mut incoming = event.clone();
    incoming.origin.muted = false;
    incoming.id += 1;
    update(&mut w, &incoming);
    w.draw(vec![]);
    assert_eq!(w.app.alerts.unread(), 1);
    w.click("查看提醒");
    assert_eq!(w.app.alerts.unread(), 0);
    assert!(w.visible("提醒设置").is_some());
}

#[test]
fn scrolled_rank_opens_the_right_application_and_filter_reset_returns_to_the_top() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut e = dated(memory_event(&mut w), 0);
    e.status = Status::Exited;
    let rows = (0..132)
        .map(|index| Alert {
            name: format!("rank-{index:03}.exe").into(),
            ..e.clone()
        })
        .collect();
    history(&mut w, rows);
    w.click("统计分析");
    w.draw(vec![]);
    let first = w.visible("rank-000.exe").unwrap();
    w.scroll_down(first.center());
    let (name, rect) = w
        .labels
        .iter()
        .find(|(label, rect)| {
            label.starts_with("rank-")
                && (first.center().y..first.center().y + 90.0).contains(&rect.center().y)
        })
        .unwrap()
        .clone();
    assert_ne!(name, "rank-000.exe");
    w.click_at(rect.center(), PointerButton::Primary);
    w.draw(vec![]);
    assert!(w.visible(&format!("单进程  ·  {name}")).is_some());
    assert!(w.visible("共 1 条").is_some());
    w.click("返回统计");
    w.draw(vec![]);
    assert!(w.visible(&name).is_some());
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("rank-130".into())]);
    assert!(w.visible("rank-130.exe").is_some());
    w.click("重置筛选");
    assert!(w.visible("rank-000.exe").is_some());
}

#[test]
fn failed_rule_save_is_visible_in_statistics_and_preserves_the_archived_snapshot() {
    let mut w = open(crate::MIN_SIZE);
    w.app.data_dir = None;
    w.click("规则");
    w.draw(vec![]);
    w.click("30 秒");
    w.click("保存并应用");
    w.draw(vec![]);
    assert!(
        w.visible("无法写入程序旁的 data 目录，新规则仅本次生效")
            .is_some()
    );
    w.click("内存 4.50GiB");
    w.draw(vec![]);
    w.click("复制报告");
    assert!(w.copied.as_ref().unwrap().contains("连续 15 秒"));
}

#[test]
fn narrow_month_date_labels_select_the_printed_day_even_at_the_text_edges() {
    let mut w = Window::open(crate::MIN_SIZE);
    let mut event = dated(memory_event(&mut w), 5);
    event.status = Status::Exited;
    let date = event.trigger.wall_at.date_naive();
    let before = dated(event.clone(), 6);
    let after = dated(event.clone(), 4);
    history(&mut w, vec![event, before, after]);
    w.click("统计分析");
    w.click("趋势");
    let label = w.visible(&date.format("%m-%d").to_string()).unwrap();
    w.click_at(
        label.left_center() + egui::vec2(2.0, 0.0),
        PointerButton::Primary,
    );
    w.draw(vec![]);
    assert!(w.visible(&date.to_string()).is_some());
    assert!(w.visible("共 1 条").is_some());
}
