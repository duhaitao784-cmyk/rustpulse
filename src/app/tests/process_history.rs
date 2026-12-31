use super::*;
mod member_ranking;
use crate::{
    actions::tests::actual_key,
    model::{history::Rankings, process_history::Frame},
};

fn snapshot(key: ProcessKey, start: Instant, second: u64, load: u32) -> Snapshot {
    capture(fixture(key, start, second, load))
}

fn fixture(key: ProcessKey, start: Instant, second: u64, load: u32) -> Snapshot {
    let mut data = sample();
    data.sample.at = start + Duration::from_secs(second);
    data.sample.local_time = format!("10:{:02}:{:02}", second / 60, second % 60);
    let mut target = data.processes.remove(0);
    target.key = key;
    target.name = "tracked.exe".into();
    target.cpu_percent = Some(load as f32);
    target.memory_bytes = Some((u64::from(load) * 10) << 20);
    target.read_bytes_sec = Some(load as f32 * 1_000.0);
    target.write_bytes_sec = Some(load as f32 * 1_000_000.0);
    // 在单进程测试中，目标没有进入前五名，打开弹窗前的历史仍应可查。
    data.processes = (1..=5)
        .map(|i| {
            let mut other = target.clone();
            other.key.pid += i;
            other.name = "other.exe".into();
            other.cpu_percent = Some(15.0);
            other.memory_bytes = Some(256 << 20);
            other
        })
        .collect();
    data.processes.push(target);
    data
}

fn capture(mut data: Snapshot) -> Snapshot {
    data.sample.rankings = Rankings::capture(&data.processes);
    data.sample.process_history = Frame::capture(&data.processes);
    data
}

fn open_menu(size: Vec2) -> (Window, ProcessKey, Instant) {
    let mut w = Window::open(size);
    let key = actual_key(std::process::id());
    let start = Instant::now();
    for (second, load) in [(0, 12), (40, 8), (70, 6), (85, 4), (100, 2)] {
        w.app.update_data(Ok(snapshot(key, start, second, load)));
    }
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("tracked".into())]);
    w.draw(vec![]);
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    (w, key, start)
}

fn click_metric(w: &mut Window, label: &str) {
    // 从最上层找，避免点到弹窗下面的同名表头。
    let (_, rect) = w
        .labels
        .iter()
        .rev()
        .find(|(text, _)| text == label)
        .unwrap();
    assert!(w.screen.contains_rect(*rect));
    w.click_at(rect.center(), PointerButton::Primary);
}

fn hover_at(w: &mut Window, pos: Pos2) {
    w.draw(vec![Event::PointerMoved(pos)]);
    for _ in 0..40 {
        w.draw(vec![]);
    }
}

#[test]
fn history_includes_prior_samples_and_exact_window_boundaries() {
    let (mut w, _, _) = open_menu(crate::INITIAL_SIZE);
    w.click("查看性能历史");
    w.draw(vec![]);
    assert!(w.visible("60 秒前").is_some());
    assert!(w.visible("平均  5.0%").is_some());
    for (window, peak) in [
        ("15 秒", "峰值  4.0%"),
        ("30 秒", "峰值  6.0%"),
        ("10 分钟", "峰值  12.0%"),
        ("60 秒", "峰值  8.0%"),
    ] {
        w.click(window);
        assert!(w.visible(peak).is_some(), "{window} 未显示 {peak}");
    }
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("性能历史").is_none());
    assert!(w.visible("1 / 6 个进程").is_some());
}

#[test]
fn details_and_all_four_history_metrics_are_reachable_at_both_sizes() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let (mut w, _, _) = open_menu(size);
        w.click("查看进程详情");
        w.draw(vec![]);
        w.click("性能历史");
        w.draw(vec![]);
        for (label, title, peak) in [
            ("内存", "内存工作集", "峰值  80.0 MiB"),
            ("读取 I/O", "读取速率", "峰值  8.0 KB/s"),
            ("写入 I/O", "写入速率", "峰值  8.0 MB/s"),
            ("CPU", "CPU 使用率", "峰值  8.0%"),
        ] {
            click_metric(&mut w, label);
            assert!(w.visible(title).is_some(), "{title}");
            assert!(w.visible(peak).is_some(), "{peak}");
        }
        w.click("进程详情");
        w.draw(vec![]);
        assert!(w.visible("打开文件所在位置").is_some());
        w.click("关闭");
        assert!(w.visible("进程详情").is_none());
    }
}

#[test]
fn quick_history_follows_the_selected_instance_and_current_group_setting() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = Window::open(size);
        let key = actual_key(std::process::id());
        let mut data = fixture(key, Instant::now(), 0, 7);
        data.processes[0].parent_pid = Some(key.pid);
        w.app.update_data(Ok(capture(data)));
        w.click("进程树");
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("tracked".into())]);
        w.draw(vec![]);
        w.click("tracked.exe");
        w.click(icons::ROWS);
        w.click(icons::CHART_LINE_UP);
        w.draw(vec![]);
        assert!(w.visible("峰值  22.0%").is_some());
        assert!(w.visible("成员排行").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        w.click("按组汇总");
        w.key(Key::H, Modifiers::CTRL);
        w.draw(vec![]);
        assert!(w.visible("峰值  7.0%").is_some());
        assert!(w.visible("成员排行").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        w.click("进程列表");
        w.click("历史曲线");
        w.draw(vec![]);
        assert!(w.visible("峰值  7.0%").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.visible("other.exe").is_none());
    }
}

#[test]
fn quick_history_ignores_hidden_or_unverifiable_processes() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.click("Code.exe");
    w.key(Key::F, Modifiers::CTRL);
    w.key(Key::H, Modifiers::CTRL);
    assert!(!w.app.processes.blocks_shortcuts());
    w.draw(vec![Event::Text("chrome".into())]);
    w.click("进程列表");
    assert!(w.visible("历史曲线").is_none());
    w.key(Key::H, Modifiers::CTRL);
    assert!(!w.app.processes.blocks_shortcuts());
    w.key(Key::Escape, Modifiers::NONE);
    let mut data = sample();
    data.processes[1].key.started = None;
    w.app.update_data(Ok(data));
    w.draw(vec![]);
    w.draw(vec![]);
    assert!(w.visible("历史曲线").is_none());
    w.click("Code.exe");
    w.click("历史曲线");
    w.key(Key::H, Modifiers::CTRL);
    assert!(!w.app.processes.blocks_shortcuts());
}

#[test]
fn paused_tree_history_defaults_to_the_parent_and_can_include_hidden_children() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let key = actual_key(std::process::id());
    let mut data = fixture(key, Instant::now(), 0, 7);
    data.processes[0].parent_pid = Some(key.pid);
    w.app.update_data(Ok(capture(data)));
    w.click("进程树");
    w.click("全部折叠");
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("tracked".into())]);
    w.draw(vec![]);
    assert!(w.visible("other.exe").is_none());
    w.click("实时 · 1 秒");
    assert!(w.visible("22.0%").is_some());
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("查看性能历史");
    w.draw(vec![]);
    assert!(w.visible("峰值  7.0%").is_some());
    w.click("进程组");
    assert!(w.visible("峰值  22.0%").is_some());
    assert!(w.visible("已暂停刷新").is_some());
    w.click("关闭");
    assert!(w.app.live.paused);
    assert!(w.visible("22.0%").is_some());
    assert!(w.visible("other.exe").is_none());
}

#[test]
fn group_history_keeps_members_from_each_frame_across_time_and_scope_changes() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = Window::open(size);
        let key = actual_key(std::process::id());
        let start = Instant::now();
        let chain = |key: ProcessKey, second, load, depth| {
            let mut data = fixture(key, start, second, load);
            let parent = data.processes.pop().unwrap();
            data.processes.truncate(depth);
            let mut pid = key.pid;
            for child in &mut data.processes {
                child.parent_pid = Some(pid);
                pid = child.key.pid;
            }
            data.processes.push(parent);
            capture(data)
        };
        // 打开菜单时只剩父进程，前两帧分别包含子进程和孙进程、仅子进程。
        for frame in [
            chain(key, 0, 8, 2),
            chain(key, 15, 5, 1),
            chain(key, 30, 2, 0),
        ] {
            w.app.update_data(Ok(frame));
        }
        w.draw(vec![]);
        w.click_with("tracked.exe", PointerButton::Secondary);
        w.draw(vec![]);
        w.click("查看进程组历史");
        w.draw(vec![]);
        assert!(w.visible("峰值  38.0%").is_some());
        if size == crate::INITIAL_SIZE {
            // 进程数与资源图共用时间轴，指向最早一帧时应能看到已经退出的两个后代。
            let left = w.visible("60 秒前").unwrap().center().x;
            let right = w.visible("10:00:30").unwrap().center().x;
            let y = w.visible("进程数").unwrap().center().y;
            hover_at(&mut w, egui::pos2((left + right) / 2.0, y));
            for label in [
                "10:00:00  ·  共 3 个进程",
                "整组合计",
                "本进程",
                "38.0%",
                "8.0%",
                "3/3",
            ] {
                assert!(w.visible(label).is_some(), "{label}");
            }
        }
        w.click("15 秒");
        assert!(w.visible("平均  11.0%").is_some());
        for (label, group, single) in [
            ("内存", "306.0 MiB", "50.0 MiB"),
            ("读取 I/O", "10.0 KB/s", "5.0 KB/s"),
            ("写入 I/O", "10.0 MB/s", "5.0 MB/s"),
            ("CPU", "20.0%", "5.0%"),
        ] {
            click_metric(&mut w, label);
            assert!(w.visible(&format!("峰值  {group}")).is_some(), "{label}");
            w.click("单进程");
            assert!(w.visible(&format!("峰值  {single}")).is_some(), "{label}");
            w.click("进程组");
            assert!(w.visible("15 秒前").is_some());
        }
        w.app.update_data(Ok(chain(key, 31, 3, 1)));
        w.draw(vec![]);
        assert!(w.visible("峰值  18.0%").is_some());
        let reused = ProcessKey {
            started: key.started.map(|t| t + Duration::from_nanos(100)),
            ..key
        };
        w.app.update_data(Ok(chain(reused, 32, 45, 2)));
        w.draw(vec![]);
        assert!(w.visible("已退出").is_some());
        assert!(w.visible("峰值  18.0%").is_some());
        w.click("10 分钟");
        assert!(w.visible("峰值  38.0%").is_some());
    }
}

#[test]
fn group_history_marks_partial_readings_per_metric_and_preserves_zero() {
    let mut w = Window::open(crate::MIN_SIZE);
    let key = actual_key(std::process::id());
    let mut data = fixture(key, Instant::now(), 0, 4);
    let mut parent = data.processes.pop().unwrap();
    parent.write_bytes_sec = None;
    let mut child = data.processes.pop().unwrap();
    child.parent_pid = Some(key.pid);
    child.cpu_percent = None;
    child.read_bytes_sec = Some(0.0);
    child.write_bytes_sec = None;
    data.processes = vec![parent, child];
    w.app.update_data(Ok(capture(data)));
    w.draw(vec![]);
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("查看进程组历史");
    w.draw(vec![]);
    for label in [
        "4.0%*",
        "平均  4.0%*",
        "峰值  4.0%*",
        "296.0 MiB",
        "4.0 KB/s",
    ] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    click_metric(&mut w, "写入 I/O");
    assert!(w.visible("峰值  —").is_some());
    let end = w.visible("10:00:00").unwrap().center();
    hover_at(&mut w, end - egui::vec2(0.0, 42.0));
    for ratio in ["0/2", "1/2", "2/2"] {
        assert!(w.visible(ratio).is_some(), "{ratio}");
    }
    w.click("单进程");
    click_metric(&mut w, "CPU");
    assert!(w.visible("峰值  4.0%").is_some());
    assert!(w.visible("4.0%*").is_none());
}

#[test]
fn open_history_refreshes_then_freezes_when_the_pid_is_reused() {
    let (mut w, key, start) = open_menu(crate::INITIAL_SIZE);
    w.click("查看性能历史");
    w.draw(vec![]);
    w.app.update_data(Ok(snapshot(key, start, 101, 10)));
    w.draw(vec![]);
    assert!(w.visible("峰值  10.0%").is_some());
    let reused = ProcessKey {
        started: key.started.map(|time| time + Duration::from_nanos(100)),
        ..key
    };
    w.app.update_data(Ok(snapshot(reused, start, 102, 14)));
    w.draw(vec![]);
    assert!(w.visible("已退出").is_some());
    assert!(w.visible("峰值  10.0%").is_some());
    assert!(w.visible("峰值  14.0%").is_none());
    w.click("10 分钟");
    assert!(w.visible("峰值  12.0%").is_some());
    w.app.update_data(Ok(snapshot(reused, start, 750, 25)));
    w.draw(vec![]);
    assert!(w.visible("峰值  12.0%").is_some());
    assert!(w.visible("10:01:41").is_some());
}

#[test]
fn missing_identity_or_an_interrupted_scan_does_not_splice_values_or_claim_exit() {
    let (mut w, key, start) = open_menu(crate::INITIAL_SIZE);
    w.click("查看性能历史");
    let unknown = ProcessKey {
        started: None,
        ..key
    };
    w.app.update_data(Ok(snapshot(unknown, start, 101, 99)));
    w.draw(vec![]);
    assert!(w.visible("身份待核实").is_some());
    assert!(w.visible("峰值  8.0%").is_some());
    w.app.update_data(Ok(snapshot(key, start, 102, 11)));
    w.draw(vec![]);
    assert!(w.visible("实时").is_some());
    assert!(w.visible("峰值  11.0%").is_some());
    w.app.update_data(Err("采集失败"));
    w.draw(vec![]);
    assert!(w.visible("采集中断").is_some());
    assert!(w.visible("已退出").is_none());
    w.app.update_data(Ok(snapshot(key, start, 104, 13)));
    w.draw(vec![]);
    assert!(w.visible("峰值  13.0%").is_some());
    w.click("关闭");

    w.app.update_data(Ok(snapshot(unknown, start, 105, 99)));
    w.draw(vec![]);
    w.click_with("tracked.exe", PointerButton::Secondary);
    w.draw(vec![]);
    w.click("查看进程组历史");
    assert!(w.visible("性能历史").is_none());
    w.click("查看性能历史");
    w.draw(vec![]);
    assert!(w.visible("进程组").is_none());
    assert!(w.visible("无法核实进程启动时间，未记录历史").is_some());
    assert!(w.visible("峰值  —").is_some());
}

#[test]
fn hover_matches_all_four_values_at_the_same_instant_and_skips_gaps() {
    let (mut w, _, _) = open_menu(crate::INITIAL_SIZE);
    w.click("查看性能历史");
    w.draw(vec![]);
    let left = w.visible("60 秒前").unwrap().center();
    let right = w.visible("10:01:40").unwrap().center();
    let hover = |w: &mut Window, fraction| {
        let pos = egui::pos2(egui::lerp(left.x..=right.x, fraction), left.y - 65.0);
        hover_at(w, pos);
    };
    hover(&mut w, 0.5);
    for label in [
        "10:01:10",
        "CPU   6.0%",
        "内存   60.0 MiB",
        "读取 I/O   6.0 KB/s",
        "写入 I/O   6.0 MB/s",
    ] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    hover(&mut w, 0.3);
    assert!(w.visible("10:01:10").is_none());
    assert!(w.visible("10:00:40").is_none());
}
