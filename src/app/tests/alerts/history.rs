use super::*;
use crate::model::alerts::{Archive, Origin};
use std::{fs, path::Path};

mod statistics;

pub(super) fn dated(mut e: Alert, age: i64) -> Alert {
    let trigger = chrono::Local::now().fixed_offset() - chrono::Duration::days(age);
    let delta = trigger - e.trigger.wall_at;
    e.start += delta;
    e.last_high += delta;
    Arc::make_mut(&mut e.trigger).wall_at += delta;
    Arc::make_mut(&mut e.peak).wall_at += delta;
    e
}

pub(super) fn history(w: &mut Window, events: Vec<Alert>) {
    let finished = events
        .into_iter()
        .map(|event| {
            let bytes = serde_json::to_vec(&event).unwrap();
            Arc::new(serde_json::from_slice(&bytes).unwrap())
        })
        .collect();
    w.app.alerts.update(Report {
        archive: Archive {
            saving: true,
            finished: Arc::new(finished),
            ..Default::default()
        },
        ..Default::default()
    });
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("提醒历史");
    w.draw(vec![]);
}

#[test]
fn restored_snapshots_copy_original_rankings_without_replaying_a_matching_live_process() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut e = dated(snapshots::group_event(&mut w), 1);
        e.status = Status::Stopped;
        e.origin = Origin {
            quiet: None,
            custom: true,
            muted: true,
        };
        let date = e.trigger.wall_at.format("%Y-%m-%d").to_string();
        w.app.live.paused = true;
        history(&mut w, vec![e]);
        assert_eq!(w.app.alerts.unread(), 0);
        assert!(w.visible("查看提醒").is_none());
        w.click("昨天");
        w.click("静音");
        w.click("快照");
        w.draw(vec![]);
        assert!(w.visible("监控结束").is_some());
        w.click("child-4.exe");
        w.click("仅存快照");
        assert!(w.app.replay.is_none() && w.app.live.paused);
        w.click("触发快照");
        assert!(w.visible("Code.exe").is_some());
        assert!(w.visible("child-4.exe").is_none());
        w.click("复制报告");
        let text = w.copied.as_ref().unwrap();
        for field in [
            &date,
            "应用规则 · 静音",
            "最后采样",
            "状态  监控结束",
            "触发快照",
            "峰值快照",
            "共 2 个进程  ·  前 2 名",
            "共 5 个进程  ·  前 5 名",
            "child-4.exe",
        ] {
            assert!(text.contains(field), "缺少 {field}，实际报告 {text}");
        }
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(w.visible("重置筛选").is_some());
        w.click("返回提醒");
        assert!(w.visible("提醒设置").is_some());
        assert_eq!(w.app.alerts.unread(), 0);
    }
}

#[test]
fn filters_compose_by_local_trigger_day_scope_metric_mute_name_and_pid() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut base = memory_event(&mut w);
        base.status = Status::Recovered;
        let events = [0, 1, 6, 7, 29, 30]
            .into_iter()
            .map(|age| {
                let mut e = dated(base.clone(), age);
                if age == 1 || age == 6 {
                    e.metric = Metric::Cpu;
                    e.origin.muted = true;
                }
                if age == 7 {
                    e.name = "worker-5512.exe".into();
                }
                if age == 6 {
                    e.scope = Scope::Group;
                    e.name = "studio.exe".into();
                    e.key.pid = 5512;
                }
                e
            })
            .collect();
        history(&mut w, events);
        assert!(w.visible("共 5 条").is_some());
        for (choice, count) in [
            ("今天", 1),
            ("昨天", 1),
            ("近 7 天", 3),
            ("CPU", 2),
            ("静音", 2),
            ("单进程", 1),
        ] {
            w.click(choice);
            assert!(
                w.visible(&format!("匹配 {count} / 5 条")).is_some(),
                "{choice}"
            );
        }
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("  CHromE  ".into())]);
        assert!(w.visible("匹配 1 / 5 条").is_some());
        w.click("进程组");
        assert!(w.visible("没有匹配的提醒").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(w.visible("studio.exe").is_some());
        w.click("重置筛选");
        assert!(w.visible("共 5 条").is_some());
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("5512".into())]);
        assert!(w.visible("匹配 1 / 5 条").is_some());
        assert!(w.visible("studio.exe").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(w.visible("提醒设置").is_some());
    }
}

#[test]
fn history_preserves_unread_and_can_still_replay_the_current_session() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let event = dated(memory_event(&mut w), 0);
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("提醒历史");
    report(&mut w, &event, Duration::from_secs(1));
    assert_eq!(w.app.alerts.unread(), 1);
    w.click("查看提醒");
    w.draw(vec![]);
    assert_eq!(w.app.alerts.unread(), 0);
    assert!(w.visible("提醒设置").is_some());
    w.click("提醒历史");
    w.click("快照");
    w.draw(vec![]);
    w.click("触发快照");
    w.click("定位触发点");
    assert!(w.app.replay.is_some());
    w.key(Key::Escape, Modifiers::NONE);
    w.draw(vec![]);
    w.draw(vec![]);
    w.click("关闭");
    assert!(w.visible("返回提醒").is_some());
}

fn wait_for(w: &mut Window, ready: impl Fn(&Archive) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        w.draw(vec![]);
        let archive = &w.app.alerts.report.archive;
        assert!(archive.error.is_none(), "{:?}", archive.error);
        if !archive.busy && ready(archive) {
            return;
        }
        assert!(Instant::now() < deadline, "等待历史线程超时 {archive:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn monitored(dir: &Path) -> Window {
    let mut w = Window::with_appearance(crate::MIN_SIZE, None, dir);
    let mut rules = Rules::default();
    rules.single = rules.group;
    w.app.monitor =
        Some(crate::monitor::Monitor::start(rules, Some(dir.to_owned()), |_| {}).unwrap());
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("提醒历史");
    w
}

#[test]
fn explicit_confirmations_save_restore_clear_and_disable_only_the_alert_archive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alerts-v1.json");
    let mut w = monitored(dir.path());
    wait_for(&mut w, |a| !a.saving);
    w.click("保存历史");
    w.draw(vec![]);
    w.key(Key::Escape, Modifiers::NONE);
    w.draw(vec![]);
    assert!(!path.exists());
    w.click("保存历史");
    w.draw(vec![]);
    w.click("开启保存");
    wait_for(&mut w, |a| a.saving);
    assert!(path.is_file());
    let e = dated(memory_event(&mut w), 1);
    drop(w);
    let saved = serde_json::json!({"version":1, "events":[e]});
    fs::write(&path, saved.to_string()).unwrap();
    let mut w = monitored(dir.path());
    wait_for(&mut w, |a| a.saving && a.finished.len() == 1);
    assert!(w.visible("监控结束").is_some());
    assert_eq!(w.app.alerts.unread(), 0);
    w.click("统计分析");
    assert!(w.visible("1 个").is_some());
    assert!(w.visible("chrome.exe").is_some());
    w.click("历史记录");
    w.click("今天");
    assert!(w.visible("没有匹配的提醒").is_some());
    w.click("清空历史");
    w.draw(vec![]);
    w.click("取消");
    assert_eq!(w.app.alerts.report.archive.finished.len(), 1);
    w.click("清空历史");
    w.draw(vec![]);
    w.click("确认清空");
    wait_for(&mut w, |a| a.saving && a.finished.is_empty());
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["events"], serde_json::json!([]));
    w.click("重置筛选");
    w.click("统计分析");
    assert!(w.visible("暂无提醒数据").is_some());
    assert!(w.visible("chrome.exe").is_none());
    w.click("已开启保存");
    w.draw(vec![]);
    w.click("关闭并清除");
    wait_for(&mut w, |a| !a.saving);
    drop(w);
    assert!(!path.exists());
}
