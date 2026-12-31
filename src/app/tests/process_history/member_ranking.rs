use super::*;

fn open_group(size: Vec2, paused: bool) -> Window {
    let mut w = Window::open(size);
    let root = actual_key(std::process::id());
    let start = Instant::now();
    // CPU 峰值在第一帧。第二帧组外进程复用了 worker 的 PID，组内换成写入量大的成员。
    let mut first = fixture(root, start, 0, 10);
    let mut worker = first.processes.remove(0);
    worker.name = "worker.exe".into();
    worker.parent_pid = Some(root.pid);
    let mut later = fixture(root, start, 15, 4);
    let writer = &mut later.processes[1];
    writer.name = "writer.exe".into();
    writer.parent_pid = Some(root.pid);
    writer.write_bytes_sec = Some(36_000_000.0);
    later.processes[0].key.started = root.started.map(|t| t + Duration::from_nanos(100));
    later.processes[0].cpu_percent = Some(90.0);
    first.processes.push(worker);
    let mut last = fixture(root, start, 30, 2);
    last.processes.retain(|p| p.key == root);
    for frame in [first, later, last] {
        w.app.update_data(Ok(capture(frame)));
    }
    w.draw(vec![]);
    if paused {
        w.click("实时 · 1 秒");
    }
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("查看进程组历史");
    w.draw(vec![]);
    w
}

#[test]
fn peak_ranks_original_member_and_escape_returns_to_the_same_paused_instant() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = open_group(size, true);
        w.click("定位峰值");
        w.draw(vec![]);
        for label in ["成员排行", "worker.exe", "15.0%", "60.0%"] {
            assert!(w.visible(label).is_some(), "{label}");
        }
        w.click("worker.exe");
        w.draw(vec![]);
        for label in [
            "进程回溯",
            "选中时刻  10:00:00  ·  CPU  15.0%",
            "峰值  15.0%",
        ] {
            assert!(w.visible(label).is_some(), "{label}");
        }
        assert!(w.visible("峰值  90.0%").is_none());
        assert!(w.visible("进程详情").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(w.visible("worker.exe").is_some());
        assert!(w.visible("成员排行").is_some());
        w.key(Key::ArrowRight, Modifiers::NONE);
        assert!(w.visible("writer.exe").is_some());
        assert!(w.visible("worker.exe").is_none());
        w.key(Key::ArrowLeft, Modifiers::NONE);
        assert!(w.visible("worker.exe").is_some());
        w.click("返回曲线");
        w.draw(vec![]);
        assert!(w.visible("返回曲线").is_none());
        assert!(w.visible("峰值  25.0%").is_some());
        assert!(w.app.live.paused);
    }
}

#[test]
fn group_chart_skips_gaps_and_peak_uses_the_active_metric_and_window() {
    let mut w = open_group(crate::INITIAL_SIZE, false);
    let left = w.visible("60 秒前").unwrap().center();
    let right = w.visible("10:00:30").unwrap().center();
    let point = |fraction| egui::pos2(egui::lerp(left.x..=right.x, fraction), left.y - 65.0);
    w.click_at(point(0.25), PointerButton::Primary);
    assert!(w.visible("返回曲线").is_none());
    w.click_at(point(0.5), PointerButton::Primary);
    w.draw(vec![]);
    assert!(w.visible("worker.exe").is_some());
    click_metric(&mut w, "写入 I/O");
    assert!(w.visible("worker.exe").is_some());
    w.click("定位峰值");
    assert!(w.visible("writer.exe").is_some());
    assert!(w.visible("90.0%").is_some());
    w.click("writer.exe");
    w.draw(vec![]);
    assert!(
        w.visible("选中时刻  10:00:15  ·  写入 I/O  36.0 MB/s")
            .is_some()
    );
    w.key(Key::Escape, Modifiers::NONE);
    w.draw(vec![]);
    w.click("返回曲线");
    w.draw(vec![]);
    click_metric(&mut w, "CPU");
    w.click("15 秒");
    w.click("定位峰值");
    w.draw(vec![]);
    assert!(w.visible("writer.exe").is_some());
    assert!(w.visible("worker.exe").is_none());
}

#[test]
fn unverified_members_remain_visible_and_only_known_values_contribute_to_shares() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let root = actual_key(std::process::id());
    let mut data = fixture(root, Instant::now(), 0, 5);
    let parent = data.processes.pop().unwrap();
    for (p, (name, cpu)) in data.processes.iter_mut().zip([
        ("unknown.exe", Some(15.0)),
        ("missing.exe", None),
        ("zero.exe", Some(0.0)),
        ("tie-one.exe", Some(5.0)),
        ("tie-two.exe", Some(5.0)),
    ]) {
        p.parent_pid = Some(root.pid);
        p.name = name.into();
        p.cpu_percent = cpu;
    }
    data.processes[0].key.started = None;
    data.processes.push(parent);
    for p in &mut data.processes {
        p.read_bytes_sec = Some(0.0);
        p.write_bytes_sec = None;
    }
    w.app.update_data(Ok(capture(data)));
    w.draw(vec![]);
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("查看进程组历史");
    w.draw(vec![]);
    click_metric(&mut w, "写入 I/O");
    w.click("定位峰值");
    assert!(w.visible("返回曲线").is_none());
    w.click("成员排行");
    w.draw(vec![]);
    assert!(w.visible("有效 0/6").is_some());
    click_metric(&mut w, "读取 I/O");
    assert!(w.visible("读取 I/O 合计  0 B/s").is_some());
    assert!(w.visible("NaN%").is_none());
    click_metric(&mut w, "CPU");
    for label in [
        "未核实",
        "有效 5/6",
        "已知占比",
        "CPU 合计  30.0%*",
        "50.0%",
    ] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    // 列表底下仍有同名进程，按弹窗中绘制的最后一行定位。
    let y = |name| {
        w.labels
            .iter()
            .rev()
            .find(|(label, _)| label == name)
            .unwrap()
            .1
            .center()
            .y
    };
    assert!(y("tie-one.exe") < y("tie-two.exe"));
    assert!(y("zero.exe") < y("missing.exe"));
    click_metric(&mut w, "unknown.exe");
    assert!(w.visible("返回曲线").is_some());
    assert!(w.visible("进程回溯").is_none());
}

#[test]
fn tied_peaks_choose_the_latest_and_a_scrolled_snapshot_survives_live_eviction() {
    let mut w = Window::open(crate::MIN_SIZE);
    let root = actual_key(std::process::id());
    let start = Instant::now();
    for second in 0..=2 {
        let mut data = fixture(root, start, second, 10);
        let parent = data.processes.pop().unwrap();
        for (i, child) in data.processes.iter_mut().enumerate() {
            child.name = format!("part{i}.exe");
            child.parent_pid = Some(root.pid);
            child.cpu_percent = Some(9.0 - i as f32);
        }
        if second == 2 {
            data.processes.clear();
        }
        data.processes.push(parent);
        w.app.update_data(Ok(capture(data)));
    }
    w.draw(vec![]);
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("查看进程组历史");
    w.draw(vec![]);
    w.click("定位峰值");
    w.draw(vec![]);
    assert!(w.visible("10:00:01").is_some());
    let pos = w.visible("part0.exe").unwrap().center();
    w.scroll_down(pos);
    let last = w.visible("part4.exe").unwrap();
    w.app.update_data(Ok(snapshot(root, start, 605, 99)));
    w.draw(vec![]);
    assert_eq!(w.app.live.history.len(), 1);
    w.click_at(last.center(), PointerButton::Primary);
    w.draw(vec![]);
    assert!(w.visible("选中时刻  10:00:01  ·  CPU  5.0%").is_some());
    w.click("返回排行");
    w.draw(vec![]);
    assert!(w.visible("part4.exe").is_some());
    w.key(Key::ArrowLeft, Modifiers::NONE);
    assert!(w.visible("part0.exe").is_some());
    assert!(w.visible("10:00:00").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    w.draw(vec![]);
    assert!(w.visible("峰值  99.0%").is_some());
    w.click("定位峰值");
    w.draw(vec![]);
    assert!(w.visible("共 1 个进程").is_some());
    assert!(w.visible("part0.exe").is_none());
}
