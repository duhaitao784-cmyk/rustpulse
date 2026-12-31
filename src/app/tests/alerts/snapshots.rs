use super::*;

pub(super) fn group_event(w: &mut Window) -> Alert {
    let mut e = memory_event(w);
    e.scope = Scope::Group;
    let make = |s, at, wall_at, frame: &Frame| {
        let group = frame.sample_point(e.key, at, "").unwrap().group.unwrap();
        let mut top = frame.top_members_by_group(|r| e.metric.reading(r));
        Arc::new(AlertSnapshot {
            at: Some(at + Duration::from_secs(s)),
            wall_at: wall_at + Duration::from_secs(s),
            readings: group.readings,
            members: group.members,
            value: e.metric.reading(group.readings).unwrap(),
            top: top.remove(&e.key).unwrap(),
        })
    };
    e.trigger = make(
        0,
        e.trigger.at.unwrap(),
        e.trigger.wall_at,
        &w.app.live.history.back().unwrap().process_history,
    );
    let mut data = sample();
    data.sample.at = e.trigger.at.unwrap() + Duration::from_secs(5);
    data.sample.local_time = "09:25:46".into();
    data.processes[0].memory_bytes = Some(1536 << 20);
    for i in 1..=4 {
        let mut p = data.processes[1].clone();
        p.key.pid = 20000 + i;
        p.name = format!("child-{i}.exe");
        p.parent_pid = Some(e.key.pid);
        p.memory_bytes = Some((u64::from(i) * 256) << 20);
        if i == 2 {
            p.key.started = None;
        }
        data.processes.push(p);
    }
    data.sample.process_history = Frame::capture(&data.processes);
    e.peak = make(
        5,
        e.trigger.at.unwrap(),
        e.trigger.wall_at,
        &data.sample.process_history,
    );
    e.last_high = e.peak.wall_at;
    e.duration = Duration::from_secs(20);
    w.app.update_data(Ok(data));
    e
}

fn enter(w: &mut Window, e: &Alert, elapsed: Duration) {
    w.app.live.paused = true;
    report(w, e, elapsed);
    w.key(Key::Num5, Modifiers::CTRL);
    w.click("快照");
    w.draw(vec![]);
    assert!(w.app.alerts.modal_open());
    assert!(w.app.live.paused);
    assert!(w.visible("峰值快照").is_some());
    assert!(w.visible("触发快照").is_some());
}

#[test]
fn expired_single_snapshots_keep_both_readings_and_copy_the_original_rule() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut e = memory_event(&mut w);
        e.status = Status::RuleChanged;
        e.seconds = 8;
        let mut newer = sample();
        newer.sample.at = e.trigger.at.unwrap() + WINDOW + Duration::from_secs(10);
        w.app.update_data(Ok(newer));
        enter(&mut w, &e, WINDOW + Duration::from_secs(10));
        assert!(w.visible("曲线已过期").is_some());
        w.click("曲线已过期");
        assert!(w.app.replay.is_none());
        w.click("触发快照");
        w.click("复制报告");
        let text = w.copied.as_ref().unwrap();
        for field in [
            "chrome.exe  ·  PID 12648  ·  单进程",
            "内存 ≥ 2 GiB  ·  连续 8 秒",
            "状态  规则变更",
            "开始超限  2026-12-31 09:25:26",
            "结束时间  2026-12-31 09:25:41",
            "触发快照  2026-12-31 09:25:41",
            "峰值快照  2026-12-31 09:25:36",
            "内存工作集  3.00 GiB",
            "内存工作集  3.50 GiB",
            "读取 I/O  1.5 KB/s",
        ] {
            assert!(text.contains(field), "{field}: {text}");
        }
        assert!(!text.contains("成员排行"));
        assert!(w.visible("已复制").is_some());
        w.key(Key::Num1, Modifiers::CTRL);
        assert_eq!(w.app.page, Page::Alerts);
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(!w.app.alerts.modal_open());
        assert!(w.app.live.paused);
    }
}

#[test]
fn selected_point_controls_rankings_and_replay_returns_to_the_same_snapshot() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let e = group_event(&mut w);
        enter(&mut w, &e, Duration::from_secs(6));
        assert!(w.visible("child-1.exe").is_some());
        assert!(w.visible("37.5%").is_some());
        w.click("child-2.exe");
        assert!(w.app.replay.is_none());
        w.click("child-4.exe");
        w.draw(vec![]);
        assert!(!w.app.live.paused);
        assert!(w.visible("选中时刻  09:25:46  ·  内存  1.00 GiB").is_some());
        for (button, label) in [
            ("定位峰值", "选中时刻  09:25:46  ·  内存  4.00 GiB"),
            ("定位触发点", "选中时刻  09:25:41  ·  内存  3.50 GiB"),
        ] {
            w.key(Key::Escape, Modifiers::NONE);
            w.draw(vec![]);
            w.draw(vec![]);
            assert!(w.visible("峰值快照").is_some());
            if button == "定位触发点" {
                let copy = w.visible("复制报告").unwrap();
                w.click("触发快照");
                w.draw(vec![]);
                assert_eq!(copy, w.visible("复制报告").unwrap());
                assert!(w.visible("child-1.exe").is_none());
                assert!(w.visible("Code.exe").is_some());
            }
            w.click(button);
            w.draw(vec![]);
            assert!(w.visible(label).is_some(), "{label}");
        }
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        w.draw(vec![]);
        assert!(w.visible("定位触发点").is_some());
        w.click("关闭");
        assert!(!w.app.alerts.modal_open());
    }
}

#[test]
fn missing_sample_or_reused_pid_never_substitutes_a_different_curve() {
    let mut w = Window::open(crate::MIN_SIZE);
    let e = group_event(&mut w);
    // 模拟提醒仍有快照，但对应时刻缓存里只有另一个同 PID 实例。
    let mut other = sample();
    other.processes[0].key.started = e.key.started.map(|t| t + Duration::from_nanos(100));
    w.app.live.history.back_mut().unwrap().process_history = Frame::capture(&other.processes);
    enter(&mut w, &e, Duration::from_secs(5));
    w.click("暂无曲线");
    assert!(w.app.replay.is_none());
    assert!(w.visible("child-4.exe").is_some());
    w.click("触发快照");
    assert!(w.visible("定位触发点").is_some());
}

#[test]
fn expired_group_snapshots_are_still_ranked_and_both_lists_survive_filtering_and_exit() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let mut e = group_event(&mut w);
        e.status = Status::Exited;
        let elapsed = WINDOW + Duration::from_secs(6);
        let mut next = sample();
        next.sample.at = e.trigger.at.unwrap() + elapsed;
        next.processes.clear();
        w.app.update_data(Ok(next));
        assert_eq!(w.app.live.history.len(), 1);
        report(&mut w, &e, elapsed);
        w.key(Key::Num5, Modifiers::CTRL);
        w.click("已结束");
        w.click("仅进程组");
        w.click("快照");
        w.draw(vec![]);
        assert!(w.visible("曲线已过期").is_some());
        w.click("child-4.exe");
        assert!(w.app.replay.is_none());
        w.click("触发快照");
        assert!(w.visible("Code.exe").is_some());
        w.click("复制报告");
        let text = w.copied.as_ref().unwrap();
        for field in [
            "共 2 个进程",
            "共 5 个进程",
            "chrome.exe（主进程）",
            "Code.exe",
            "组内占比 37.5%",
            "child-4.exe",
            "child-1.exe",
        ] {
            assert!(text.contains(field), "{field}: {text}");
        }
        w.click("关闭");
        e.status = Status::Active;
        report(&mut w, &e, elapsed);
        // 默认组检测关闭，空列表时同时验证「仅进程组」与「已结束」仍生效。
        assert!(w.visible("进程组提醒已关闭").is_some());
        w.click("全部");
        assert!(w.visible("快照").is_some());
    }
}

#[test]
fn open_snapshot_follows_only_its_id_and_never_consumes_incoming_alerts() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut e = group_event(&mut w);
    enter(&mut w, &e, Duration::from_secs(6));
    let mut fresh = e.clone();
    fresh.id += 1;
    fresh.name = "new.exe".into();
    let high = Arc::make_mut(&mut e.peak);
    high.value = 8192.;
    high.readings.memory_bytes = Some(8192 << 20);
    e.status = Status::Recovered;
    w.app.alerts.update(Report {
        events: vec![fresh.clone(), e.clone()],
        last_id: fresh.id,
        at: Some(e.trigger.at.unwrap() + WINDOW + Duration::from_secs(1)),
        ..Default::default()
    });
    w.draw(vec![]);
    assert_eq!(w.app.alerts.unread(), 1);
    assert!(w.visible("查看提醒").is_none());
    assert!(w.visible("定位峰值").is_some());
    w.click("触发快照");
    assert!(w.visible("曲线已过期").is_some());
    w.click("复制报告");
    let copy = w.copied.as_ref().unwrap();
    assert!(copy.contains("8.00 GiB"));
    assert!(copy.contains("已恢复"));
    assert!(!copy.contains("new.exe"));
    report(&mut w, &fresh, Duration::ZERO);
    assert!(w.visible("已定格").is_some());
    assert!(w.visible("Code.exe").is_some());
    w.click("关闭");
    w.draw(vec![]);
    assert_eq!(w.app.alerts.unread(), 0);
}
