use super::*;
use crate::model::alerts::{AppRule, AppRules, Leader, Origin};

fn open_apps(w: &mut Window) {
    w.click_page(Page::Alerts);
    w.click("提醒设置");
    w.draw(vec![]);
    w.click("应用规则");
    w.draw(vec![]);
}

fn add(w: &mut Window, name: &str) {
    w.click("添加规则");
    w.draw(vec![]);
    w.click("进程名，如 chrome.exe");
    w.draw(vec![Event::Text(name.into())]);
    w.draw(vec![]);
}

fn from_process(w: &mut Window) {
    w.click_with("chrome.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("设置应用提醒");
    w.draw(vec![]);
}

#[test]
fn stage_edit_filter_disable_and_delete_rules_in_both_layouts() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        open_apps(&mut w);
        assert!(w.visible("暂无应用规则").is_some());
        add(&mut w, "  Code.exe  ");
        w.click("25%");
        w.click("512 MiB");
        w.click("5 秒");
        w.click("加入列表");
        w.draw(vec![]);
        assert!(w.visible("Code.exe").is_some());
        w.click("仅看静音");
        assert!(w.visible("暂无静音应用").is_some());
        w.click("仅看静音");
        add(&mut w, "CODE.EXE");
        assert!(
            w.visible("该进程名在此范围已有规则，请编辑已有条目。")
                .is_some()
        );
        w.click("仅本次应用");
        assert!(w.app.alerts.modal_open());
        w.click("进程组");
        w.click("仅静音");
        assert!(w.visible("沿用进程组全局规则").is_some());
        w.click("加入列表");
        w.draw(vec![]);
        assert_eq!(w.app.alerts.report.rules, Rules::default());
        w.click("仅看静音");
        assert!(w.visible("Code.exe").is_none());
        assert!(w.visible("CODE.EXE").is_some());
        w.click("停用");
        assert!(w.visible("暂无静音应用").is_some());
        w.click("仅看静音");
        w.click("启用");
        w.click("编辑");
        w.draw(vec![]);
        w.click("静音");
        w.click("更新列表");
        w.draw(vec![]);
        w.click("删除");
        w.click("保留");
        w.click("仅本次应用");
        let rules = w.app.alerts.report.rules.clone();
        assert_eq!(rules.apps.entries().len(), 2);
        let single = rules.effective("Code.exe", Scope::Single);
        assert_eq!(
            single.limits,
            Limits {
                cpu_percent: 25,
                memory_mib: 512,
                seconds: 5,
                ..rules.single
            }
        );
        assert!(single.origin.custom && single.origin.muted);
        let group = rules.effective("code.exe", Scope::Group);
        assert_eq!(group.limits, rules.group);
        assert!(group.origin.muted && !group.origin.custom);
        assert!(!w.app.data_dir.as_ref().unwrap().join("alerts.ini").exists());
        open_apps(&mut w);
        w.click("删除");
        w.click("确认删除");
        w.click("取消");
        assert_eq!(w.app.alerts.report.rules, rules);
        open_apps(&mut w);
        w.click("删除");
        w.click("确认删除");
        w.click("仅本次应用");
        assert_eq!(
            w.app.alerts.report.rules.apps.entries(),
            &rules.apps.entries()[1..]
        );
    }
}

#[test]
fn filtering_and_scrolling_keep_edits_attached_to_the_original_entry() {
    let mut w = Window::open(crate::MIN_SIZE);
    let entries: Vec<_> = (0..48)
        .map(|i| AppRule {
            cooldown_minutes: 0,
            name: format!("editor-{i:02}.exe"),
            scope: Scope::Single,
            enabled: true,
            limits: Some(Rules::default().single),
            muted: i % 3 == 0,
        })
        .collect();
    w.app.alerts.report.rules.apps = AppRules::new(entries.clone()).unwrap().into();
    open_apps(&mut w);
    w.click("仅看静音");
    w.draw(vec![]);
    assert!(w.visible("共 16 条").is_some());
    w.scroll_down(w.visible("editor-03.exe").unwrap().center());
    let (name, rect) = w
        .labels
        .iter()
        .find(|(name, rect)| {
            name.starts_with("editor-") && (118.0..202.0).contains(&rect.center().y)
        })
        .unwrap()
        .clone();
    let index = entries.iter().position(|a| a.name == name).unwrap();
    assert!(index > 6 && entries[index].muted);
    let edit = w
        .labels
        .iter()
        .find(|(s, area)| s == "编辑" && (area.center().y - rect.center().y - 11.0).abs() < 4.0)
        .unwrap()
        .1;
    w.click_at(edit.center(), PointerButton::Primary);
    w.draw(vec![]);
    assert!(w.visible("编辑应用规则").is_some());
    w.click("已启用");
    w.click("仅本次应用");
    let mut expected = entries;
    expected[index].enabled = false;
    assert_eq!(w.app.alerts.report.rules.apps.entries(), expected);
}

#[test]
fn invalid_name_and_disabled_custom_metrics_do_not_replace_a_saved_rule() {
    let mut w = Window::open(crate::MIN_SIZE);
    open_apps(&mut w);
    add(&mut w, r"C:\test\*.exe");
    assert!(
        w.visible("请填写进程名称，不能包含路径、通配符或无效字符。")
            .is_some()
    );
    w.click("保存并应用");
    assert!(!w.app.data_dir.as_ref().unwrap().join("alerts.ini").exists());
    w.click("取消");
    w.draw(vec![]);
    add(&mut w, "test.exe");
    w.click("CPU 占用");
    w.click("内存占用");
    assert!(
        w.visible("请启用 CPU 或内存检测，或选择「仅静音」。")
            .is_some()
    );
    w.click("加入列表");
    assert!(w.visible("添加应用规则").is_some());
    w.click("仅静音");
    w.click("保存并应用");
    let dir = w.app.data_dir.as_ref().unwrap();
    assert!(dir.join("alerts.ini").exists());
    let mut reopened = Window::with_appearance(crate::MIN_SIZE, None, dir);
    assert_eq!(reopened.app.alerts.report.rules, w.app.alerts.report.rules);
    assert!(
        reopened
            .app
            .alerts
            .report
            .rules
            .effective("TEST.exe", Scope::Single)
            .origin
            .muted
    );
    reopened.click_page(Page::Alerts);
    reopened.click("提醒设置");
    reopened.draw(vec![]);
    reopened.click("25%");
    reopened.click("恢复默认");
    reopened.click("仅本次应用");
    assert_eq!(reopened.app.alerts.report.rules, w.app.alerts.report.rules);
}

#[test]
fn process_shortcut_preserves_page_and_opens_the_matching_rule_for_each_scope() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut data = sample();
        data.processes[1].parent_pid = Some(data.processes[0].key.pid);
        w.app.update_data(Ok(data));
        w.click("进程树");
        w.draw(vec![]);
        from_process(&mut w);
        assert!(
            w.visible("按主进程名称匹配，对每个匹配的组单独计时。")
                .is_some()
        );
        w.key(Key::Num5, Modifiers::CTRL);
        assert_eq!(w.app.page, Page::Processes);
        w.click("80%");
        w.click("30 秒");
        w.click("单进程");
        w.click("仅静音");
        w.click("进程组");
        w.click("仅本次应用");
        assert_eq!(w.app.page, Page::Processes);
        assert!(!w.app.alerts.modal_open());
        let rules = w.app.alerts.report.rules.clone();
        assert_eq!(rules.apps.entries().len(), 1);
        let group = rules.effective("CHROME.exe", Scope::Group);
        assert_eq!((group.limits.cpu_percent, group.limits.seconds), (80, 30));
        assert!(group.origin.custom);
        w.click("进程列表");
        from_process(&mut w);
        assert!(w.visible("添加应用规则").is_some());
        w.click("仅静音");
        w.click("仅本次应用");
        from_process(&mut w);
        assert!(w.visible("编辑应用规则").is_some());
        assert!(w.visible("沿用单进程全局规则").is_some());
        w.click("进程组");
        assert!(w.visible("编辑应用规则").is_some());
        w.click("静音");
        w.click("仅本次应用");
        let rules = &w.app.alerts.report.rules;
        assert_eq!(rules.apps.entries().len(), 2);
        let group_after = rules.effective("chrome.exe", Scope::Group);
        assert_eq!(group_after.limits, group.limits);
        assert!(
            group_after.origin.muted && rules.effective("chrome.exe", Scope::Single).origin.muted
        );
    }
}

#[test]
fn a_reused_pid_keeps_the_original_name_and_a_failed_save_keeps_the_new_session_rule() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let file = w.app.data_dir.as_ref().unwrap().join("blocked");
    std::fs::write(&file, b"original").unwrap();
    w.app.data_dir = Some(file.clone());
    w.click_with("chrome.exe", PointerButton::Secondary);
    w.draw(vec![]);
    let mut next = sample();
    next.processes[0].name = "reused.exe".into();
    next.processes[0].key.started = Some(SystemTime::now());
    next.processes.reverse();
    w.app.update_data(Ok(next));
    w.draw(vec![]);
    w.click("设置应用提醒");
    w.draw(vec![]);
    w.click("仅静音");
    w.click("保存并应用");
    assert_eq!(w.app.page, Page::Alerts);
    assert!(
        w.visible("无法写入程序旁的 data 目录，新规则仅本次生效")
            .is_some()
    );
    assert!(
        w.app
            .alerts
            .report
            .rules
            .effective("chrome.exe", Scope::Single)
            .origin
            .muted
    );
    assert!(
        !w.app
            .alerts
            .report
            .rules
            .effective("reused.exe", Scope::Single)
            .origin
            .muted
    );
    assert_eq!(std::fs::read(file).unwrap(), b"original");
}

#[test]
fn muted_events_keep_replay_and_report_without_a_toast_or_unread_count() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut event = memory_event(&mut w);
        event.origin = Origin {
            quiet: None,
            custom: true,
            muted: true,
        };
        w.app.alerts.update(Report {
            last_id: 1,
            muted_count: 1,
            events: vec![event],
            ..Default::default()
        });
        w.draw(vec![]);
        w.draw(vec![]);
        assert_eq!(w.app.alerts.unread(), 0);
        assert!(w.visible("查看提醒").is_none());
        w.click_page(Page::Alerts);
        assert!(
            w.labels
                .iter()
                .any(|(s, _)| s.contains("12648") && s.ends_with("静音"))
        );
        w.click("快照");
        w.draw(vec![]);
        assert!(w.visible("应用规则 · 静音").is_some());
        w.click("复制报告");
        let text = w.copied.unwrap();
        assert!(
            text.contains("应用规则 · 静音")
                && text.contains("触发快照")
                && text.contains("峰值快照")
        );
    }
}

#[test]
fn mixed_batch_reveals_the_first_non_muted_event_even_below_several_silent_rows() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut event = memory_event(&mut w);
        event.name = "audible.exe".into();
        let mut events: Vec<_> = (2..=11)
            .rev()
            .map(|id| Alert {
                id,
                name: "quiet.exe".into(),
                origin: Origin {
                    quiet: None,
                    custom: false,
                    muted: true,
                },
                ..event.clone()
            })
            .collect();
        events.push(event);
        w.app.alerts.update(Report {
            events,
            last_id: 11,
            muted_count: 10,
            ..Default::default()
        });
        w.draw(vec![]);
        w.draw(vec![]);
        assert_eq!(w.app.alerts.unread(), 1);
        assert!(w.visible("audible.exe").is_some());
        assert!(w.visible("quiet.exe").is_none());
        w.click("查看提醒");
        w.draw(vec![]);
        assert_eq!(w.app.alerts.unread(), 0);
        assert!(w.visible("audible.exe").is_some());
    }
}

#[test]
fn custom_only_scope_waits_for_a_matching_leader_then_shows_actual_limits() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut rules = Rules::default();
    let limits = Limits {
        memory_mib: 3072,
        seconds: 30,
        cpu_enabled: false,
        ..rules.single
    };
    rules.single = rules.group;
    rules.apps = AppRules::new(vec![AppRule {
        cooldown_minutes: 0,
        name: "Code.exe".into(),
        scope: Scope::Group,
        enabled: true,
        limits: Some(limits),
        muted: true,
    }])
    .unwrap()
    .into();
    w.app.alerts.update(Report {
        rules: rules.clone(),
        ..Default::default()
    });
    w.click_page(Page::Alerts);
    assert!(w.visible("等待匹配应用").is_some());
    let leader = Leader {
        name: "CODE.exe".into(),
        pid: 1234,
        members: 3,
        covered: false,
        value: 3600.0,
        duration: Some(Duration::from_secs(12)),
    };
    w.app.alerts.update(Report {
        rules,
        group_leaders: [None, Some(leader)],
        ..Default::default()
    });
    w.draw(vec![]);
    assert!(w.visible("应用规则 · 静音").is_some());
    assert!(w.visible("≥ 3 GiB  ·  持续 30 秒").is_some());
    assert!(w.visible("计时中  12 / 30 秒").is_some());
}
