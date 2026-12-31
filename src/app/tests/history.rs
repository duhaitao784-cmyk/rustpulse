use super::*;
use crate::model::{history::Rankings, process_history::Frame};
use egui::pos2;

// 固定时间轴。两张榜单没有交集，每一帧的进程名都不同，PID 刻意重复。
fn frame_at(start: Instant, second: u64) -> Snapshot {
    let mut data = sample();
    let at = start + Duration::from_secs(second);
    data.sample.at = at;
    data.sample.local_time = format!("10:{:02}:{:02}", second / 60, second % 60);
    data.sample.metrics.cpu_percent = Some(if second == 300 { 91.2 } else { 24.0 });
    data.sample.metrics.memory.as_mut().unwrap().available_bytes =
        if second == 120 { 1 << 30 } else { 8 << 30 };
    data.sample.metrics.disk_read_mb_sec = Some(if second == 400 { 300.0 } else { 20.0 });
    data.sample.metrics.upload_mbps = Some(if second == 500 { 80.0 } else { 0.05 });
    let template = data.processes[0].clone();
    data.processes = (1..=10)
        .map(|n| {
            let mut proc = template.clone();
            proc.name = format!("p{second}-{n}.exe");
            proc.key.pid = 5000 + n;
            proc.key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(second));
            proc.cpu_percent = Some((11 - n) as f32 / 3.0);
            proc.memory_bytes = Some((n as u64 * 25) << 20);
            proc
        })
        .collect();
    data.sample.rankings = Rankings::capture(&data.processes);
    data.sample.process_history = Frame::capture(&data.processes);
    data
}

fn open_history_fixture(size: Vec2) -> (Window, Instant) {
    let mut w = Window::open(size);
    w.app.live.history.clear();
    let start = Instant::now();
    for i in 0..600 {
        w.app.live.push(frame_at(start, i).sample);
    }
    w.app.update_data(Ok(frame_at(start, 600)));
    w.key(Key::Num2, Modifiers::CTRL);
    (w, start)
}

fn click_curve(w: &mut Window, start: &str, end: &str, fraction: f32) {
    let left = w.visible(start).unwrap().center();
    let right = w.visible(end).unwrap().center();
    let pos = pos2(egui::lerp(left.x..=right.x, fraction), left.y - 70.0);
    w.click_at(pos, PointerButton::Primary);
    w.draw(vec![]);
}

fn assert_rankings(w: &Window, second: u64) {
    for (i, pid) in [1, 2, 3, 4, 5, 10, 9, 8, 7, 6].into_iter().enumerate() {
        let name = format!("p{second}-{pid}.exe");
        let r = w.visible(&name).unwrap_or_else(|| panic!("未显示 {name}"));
        assert_eq!(r.left() < w.screen.center().x, i < 5, "排行分组错误 {name}");
        if i % 5 > 0 {
            let prev = if i < 5 { pid - 1 } else { pid + 1 };
            let prev = w.visible(&format!("p{second}-{prev}.exe")).unwrap();
            assert!(r.top() > prev.bottom(), "顺序错误 {name}");
        }
    }
}

#[test]
fn clicking_ten_minute_plot_locks_both_rankings_across_refresh_exit_and_pid_reuse() {
    let (mut w, start) = open_history_fixture(crate::INITIAL_SIZE);
    w.click("10 分钟");
    click_curve(&mut w, "10 分钟前", "现在", 0.5);
    for label in [
        "性能回溯",
        "CPU 占用前 5",
        "内存占用前 5",
        "10:05:00",
        "整机  91.2%",
        "250.0 MiB",
    ] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    assert_rankings(&w, 300);
    assert!(w.visible("p600-1.exe").is_none());
    w.app.update_data(Ok(frame_at(start, 601)));
    w.draw(vec![]);
    assert_rankings(&w, 300);
    w.click_with("p300-1.exe", PointerButton::Secondary);
    assert!(w.visible("结束进程").is_none());
    w.key(Key::ArrowRight, Modifiers::NONE);
    assert_rankings(&w, 301);
    w.click(icons::CARET_LEFT);
    assert_rankings(&w, 300);
    w.key(Key::Num1, Modifiers::CTRL);
    assert!(w.visible("p601-1.exe").is_some());
    w.key(Key::Num2, Modifiers::CTRL);
    assert_rankings(&w, 300);
    w.click("返回实时");
    assert!(w.visible("采样于 10:10:01").is_some());
    assert!(w.visible("10 分钟前").is_some());
    assert!(w.visible("CPU 占用前 5").is_none());
}

#[test]
fn ranking_click_replays_the_original_instance_and_preserves_the_selected_instant() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let start = Instant::now();
    let mut old = frame_at(start, 300);
    old.processes[0].cpu_percent = Some(57.0);
    old.processes[9].memory_bytes = Some(470 << 20);
    old.processes[1].key.started = None;
    old.processes[4].parent_pid = Some(old.processes[0].key.pid);
    old.processes[2].parent_pid = Some(old.processes[9].key.pid);
    old.sample.rankings = Rankings::capture(&old.processes);
    old.sample.process_history = Frame::capture(&old.processes);
    // 20 秒后两个父进程仍在，子进程已经退出。再过一秒，所有 PID 均被复用。
    let mut later = frame_at(start, 320);
    for i in [0, 9] {
        later.processes[i].key = old.processes[i].key;
    }
    later.sample.rankings = Rankings::capture(&later.processes);
    later.sample.process_history = Frame::capture(&later.processes);
    w.app.update_data(Ok(old));
    w.app.update_data(Ok(later));
    w.app.update_data(Ok(frame_at(start, 321)));
    w.key(Key::Num2, Modifiers::CTRL);
    w.click("实时 · 1 秒");
    w.click("历史回溯");
    w.key(Key::ArrowLeft, Modifiers::NONE);
    w.key(Key::ArrowLeft, Modifiers::NONE);
    w.click("p300-2.exe");
    assert!(w.visible("进程回溯").is_none());

    for (name, metric, value, total) in [
        ("p300-1.exe", "CPU", "57.0%", "59.0%"),
        ("p300-10.exe", "内存", "470.0 MiB", "545.0 MiB"),
    ] {
        w.click(name);
        w.draw(vec![]);
        assert!(w.visible("进程回溯").is_some());
        assert!(w.visible(&format!("峰值  {value}")).is_some());
        let mark = format!("选中时刻  10:05:00  ·  {metric}  {value}");
        assert!(w.visible(&mark).is_some(), "{mark}");
        w.click("60 秒");
        w.click("进程组");
        assert!(w.visible("60 秒前").is_some());
        let group_mark = format!("选中时刻  10:05:00  ·  {metric}  {total}");
        assert!(w.visible(&group_mark).is_some(), "{group_mark}");
        w.click("单进程");
        assert!(w.visible(&mark).is_some());
        assert!(w.visible("进程详情").is_none());
        assert!(w.visible("结束进程").is_none());
        w.key(Key::ArrowRight, Modifiers::NONE);
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.visible("进程回溯").is_none());
        assert!(w.app.live.paused);
        assert_rankings(&w, 300);
    }
}

#[test]
fn historical_resource_switch_preserves_time_and_peak_uses_the_selected_metric() {
    let (mut w, _) = open_history_fixture(crate::INITIAL_SIZE);
    w.click("历史回溯");
    assert_rankings(&w, 600);
    for (resource, second) in [
        (icons::CPU, 300),
        (icons::MEMORY, 120),
        (icons::HARD_DRIVE, 400),
        (icons::WIFI_HIGH, 500),
    ] {
        w.click(resource);
        w.click("定位峰值");
        assert_rankings(&w, second);
    }
    w.click(icons::CPU);
    assert_rankings(&w, 500);
    // 回溯图使用实际采样时间，不借用当前进程列表。
    click_curve(&mut w, "10:00:00", "10:10:00", 0.5);
    assert_rankings(&w, 300);
    w.click("关于");
    w.key(Key::Escape, Modifiers::NONE);
    assert!(!w.app.show_about);
    assert_rankings(&w, 300);
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("实时 · 1 秒").is_some());
    assert!(w.visible("性能回溯").is_none());
}

#[test]
fn each_live_plot_opens_the_same_instant_and_paused_view_can_return_to_live() {
    for icon in [
        icons::CPU,
        icons::MEMORY,
        icons::HARD_DRIVE,
        icons::WIFI_HIGH,
    ] {
        let (mut w, _) = open_history_fixture(crate::INITIAL_SIZE);
        w.click(icon);
        w.click("实时 · 1 秒");
        click_curve(&mut w, "60 秒前", "暂停时", 0.5);
        assert_rankings(&w, 570);
        assert!(w.app.live.paused);
        w.click("返回实时");
        assert!(!w.app.live.paused);
        assert!(w.visible("现在").is_some());
    }
}

#[test]
fn first_sample_gaps_errors_and_expired_selections_do_not_invent_or_reuse_values() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let start = Instant::now();
    w.app.live.history.clear();
    let mut first = frame_at(start, 0);
    first.sample.metrics.cpu_percent = None;
    for p in &mut first.processes {
        p.cpu_percent = None;
    }
    first.sample.rankings = Rankings::capture(&first.processes);
    w.app.update_data(Ok(first));
    w.key(Key::Num2, Modifiers::CTRL);
    w.click("历史回溯");
    assert!(w.visible("本次采样没有有效的进程 CPU 读数").is_some());
    assert!(w.visible("p0-10.exe").is_some());
    w.click("返回实时");
    w.app.update_data(Ok(frame_at(start, 60)));
    w.draw(vec![]);
    click_curve(&mut w, "60 秒前", "现在", 0.5);
    assert!(!w.app.performance.reviewing());
    w.app.update_data(Err("采集失败"));
    w.draw(vec![]);
    assert!(w.app.live.latest().is_none());
    w.click("历史回溯");
    assert_rankings(&w, 60);
    w.app.update_data(Ok(frame_at(start, 660)));
    w.draw(vec![]);
    assert_rankings(&w, 60);
    w.app.update_data(Ok(frame_at(start, 661)));
    w.draw(vec![]);
    assert!(w.visible("原采样已过期，显示最早记录").is_some());
    assert_rankings(&w, 660);
    w.key(Key::ArrowRight, Modifiers::NONE);
    assert_rankings(&w, 661);
    assert!(w.visible("原采样已过期，显示最早记录").is_none());
}

#[test]
fn minimum_window_keeps_history_navigation_and_both_rankings_reachable() {
    let (mut w, _) = open_history_fixture(crate::MIN_SIZE);
    w.click("历史回溯");
    assert!(w.visible("10:10:00").is_some());
    assert!(w.visible("返回实时").is_some());
    let axis = w.visible("10:00:00").expect("首屏应能看见时间轴");
    assert!(axis.bottom() < w.visible("运行中").unwrap().top());
    w.click(icons::WIFI_HIGH);
    w.click("定位峰值");
    assert!(w.visible("10:08:20").is_some());
    w.scroll_down(pos2(210.0, 155.0));
    assert!(w.visible("内存占用前 5").is_some());
    assert!(w.visible("p500-6.exe").is_some());
    w.click("p500-6.exe");
    w.draw(vec![]);
    assert!(w.visible("峰值  150.0 MiB").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("p500-6.exe").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("历史回溯").is_some());
}

#[test]
fn logical_processor_plot_reuses_system_rankings_and_keeps_live_processor_selection() {
    let (mut w, _) = open_history_fixture(crate::INITIAL_SIZE);
    w.click("CPU 1");
    click_curve(&mut w, "60 秒前", "现在", 0.5);
    assert!(w.visible("CPU 1 使用率").is_some());
    assert!(w.visible("28.4 %").is_some());
    assert_rankings(&w, 570);
    w.click(icons::CPU);
    assert!(w.visible("CPU 使用率").is_some());
    assert!(w.visible("24.0 %").is_some());
    w.click("返回实时");
    assert!(w.visible("CPU 1 使用率").is_some());
}

#[test]
fn dragging_the_history_cursor_updates_both_rankings_before_release() {
    let (mut w, _) = open_history_fixture(crate::INITIAL_SIZE);
    w.click("历史回溯");
    w.click("定位峰值");
    let start = w.visible("10:00:00").unwrap().center();
    let end = w.visible("10:10:00").unwrap().center();
    let point = |fraction| pos2(egui::lerp(start.x..=end.x, fraction), start.y - 65.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    w.draw(vec![
        Event::PointerMoved(point(0.5)),
        button(point(0.5), true),
    ]);
    w.draw(vec![Event::PointerMoved(point(0.25))]);
    assert_rankings(&w, 150);
    w.draw(vec![
        Event::PointerMoved(point(0.75)),
        button(point(0.75), false),
    ]);
    w.draw(vec![]);
    assert_rankings(&w, 450);
}
