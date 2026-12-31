use super::*;
use crate::model::lifecycle::{Exit, Parent, Record, Report};
use std::sync::Arc;

fn session(ended: bool) -> Report {
    let at = |second: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + second);
    let record = |id, pid, name: &str, start, end: Option<u64>, parent| {
        Arc::new(Record {
            id,
            pid,
            name: name.into(),
            started: Some(at(start)),
            first_seen: at(start.max(100)),
            exited: end.map(|s| Exit {
                at: at(s),
                exact: true,
            }),
            parent,
            initial: start < 100,
        })
    };
    Report {
        rows: vec![
            record(1, 321, "original.exe", 1, Some(120), None),
            record(4, 777, "other.exe", 33, None, None),
            record(3, 321, "reused.exe", 122, None, None),
            record(
                2,
                654,
                "worker.exe",
                110,
                ended.then_some(125),
                Some(Parent {
                    pid: 321,
                    instance: Some((1, "original.exe".into())),
                }),
            ),
        ],
        since: Some(at(100)),
        interval: Duration::from_millis(50),
        ..Default::default()
    }
}

fn search(w: &mut Window, value: &str) {
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text(value.to_owned())]);
    w.draw(vec![]);
}

#[test]
fn filters_search_both_sides_and_open_the_historical_parent_at_both_sizes() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = Window::open(size);
        w.app.lifecycle.update(session(true));
        w.click_page(Page::Lifecycle);
        assert_eq!(w.app.page, Page::Lifecycle);
        assert!(w.visible("追踪中").is_some());
        assert!(w.visible("worker.exe").is_some());
        w.click("新启动");
        assert!(w.visible("PID 777").is_none());
        w.click("已退出");
        assert!(w.visible("reused.exe").is_none());
        w.click("全部记录");
        search(&mut w, "321");
        assert!(w.visible("worker.exe").is_some());
        assert!(w.visible("other.exe").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        search(&mut w, "ORIGINal");
        assert!(w.visible("worker.exe").is_some());
        assert!(w.visible("reused.exe").is_none());
        w.click("worker.exe");
        assert!(w.app.lifecycle.details_open());
        w.draw(vec![]);
        assert!(w.visible("15.000 秒").is_some());
        w.key(Key::Num2, Modifiers::CTRL);
        assert_eq!(w.app.page, Page::Lifecycle);
        w.click("查看父进程");
        w.click("复制记录");
        let text = w.copied.as_deref().unwrap();
        assert!(text.starts_with("original.exe  ·  PID 321"));
        assert!(text.contains("追踪开始时已在运行"));
        w.click("返回子进程");
        w.click("复制记录");
        let text = w.copied.as_deref().unwrap();
        assert!(text.starts_with("worker.exe  ·  PID 654"));
        assert!(text.contains("父进程  original.exe  ·  PID 321"));
        assert!(text.contains("退出时间") && text.contains("15.000 秒"));
        w.key(Key::Escape, Modifiers::NONE);
        assert!(!w.app.lifecycle.details_open());
        assert!(w.visible("reused.exe").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        w.click_theme("深色");
        assert_eq!(w.ctx.theme(), egui::Theme::Dark);
        w.click_theme("浅色");
        assert_eq!(w.ctx.theme(), egui::Theme::Light);
        w.click_page(Page::Lifecycle);
        assert_eq!(w.ctx.theme(), egui::Theme::Light);
    }
}

#[test]
fn paused_performance_does_not_freeze_an_open_record_or_retarget_it_on_pid_reuse() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.click("实时 · 1 秒");
    assert!(w.app.live.paused);
    w.app.lifecycle.update(session(false));
    w.key(Key::Num6, Modifiers::CTRL);
    search(&mut w, "654");
    w.click("worker.exe");
    w.draw(vec![]);
    assert!(w.visible("尚未退出").is_some());
    let mut later = session(true);
    let mut replacement = (*later.rows[3]).clone();
    replacement.id = 9;
    replacement.name = "replacement.exe".into();
    replacement.exited = None;
    later.rows.push(Arc::new(replacement));
    w.app.lifecycle.update(later);
    w.draw(vec![]);
    assert!(w.visible("尚未退出").is_none());
    w.click("复制记录");
    let text = w.copied.as_deref().unwrap();
    assert!(text.starts_with("worker.exe"));
    assert!(text.contains("15.000 秒"));
    w.click("关闭");
    assert!(!w.app.lifecycle.details_open());
    assert!(w.app.live.paused);
    w.key(Key::Escape, Modifiers::NONE);
    search(&mut w, "32");
    assert!(w.visible("没有匹配的进程，按 Esc 清空搜索").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("reused.exe").is_some());
}

#[test]
fn unknown_start_and_estimated_exit_are_explicit_even_after_a_failed_scan() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut report = session(true);
    let child = Arc::make_mut(&mut report.rows[3]);
    child.started = None;
    child.exited.as_mut().unwrap().exact = false;
    child.parent.as_mut().unwrap().instance = None;
    w.app.lifecycle.update(report);
    w.app.lifecycle.update(Report {
        error: Some("读取进程列表失败，正在重试"),
        ..Default::default()
    });
    w.key(Key::Num6, Modifiers::CTRL);
    assert!(w.visible("已中断").is_some());
    w.click("worker.exe");
    w.draw(vec![]);
    assert!(w.visible("查看父进程").is_none());
    assert!(w.visible("无法核实启动时间，未记录性能历史").is_some());
    assert!(w.visible("查看性能历史").is_none());
    w.click("复制记录");
    let text = w.copied.unwrap();
    assert!(text.contains("启动时间  未知"));
    assert!(text.contains("退出时间  约 "));
    assert!(text.contains("运行时长  —"));
    assert!(text.contains("PID 321  ·  名称未确认"));
}

fn frame(
    key: ProcessKey,
    start: Instant,
    second: u64,
    load: Option<f32>,
    child_load: Option<f32>,
) -> Sample {
    let mut data = sample();
    let p = &mut data.processes[0];
    p.key = key;
    p.name = "worker.exe".into();
    p.cpu_percent = load;
    p.memory_bytes = Some(128 << 20);
    p.read_bytes_sec = Some(4096.0);
    p.write_bytes_sec = Some(0.0);
    if let Some(cpu) = child_load {
        let child = &mut data.processes[1];
        child.parent_pid = Some(key.pid);
        child.key.started = key.started.map(|at| at + Duration::from_millis(100));
        child.cpu_percent = Some(cpu);
    }
    data.sample.at = start + Duration::from_secs(second);
    data.sample.local_time = format!("12:{:02}:{:02}", second / 60, second % 60);
    data.sample.process_history = crate::model::process_history::Frame::capture(&data.processes);
    data.sample
}

#[test]
fn exited_instance_without_a_preopened_window_has_a_summary_and_read_only_history() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        let report = session(true);
        let key = report.rows[3].key();
        let reused = ProcessKey {
            started: key.started.map(|v| v + Duration::from_nanos(100)),
            ..key
        };
        let start = Instant::now();
        for (second, load) in [
            (0, None),
            (1, Some(20.0)),
            (2, Some(60.0)),
            (12, Some(10.0)),
        ] {
            // 只有第二帧有子进程，目标退出后仍应能回看它的贡献。
            let child = (second == 1).then_some(55.0);
            w.app.live.push(frame(key, start, second, load, child));
        }
        w.app.live.push(frame(reused, start, 13, Some(99.0), None));
        w.app.lifecycle.update(report);
        w.key(Key::Num6, Modifiers::CTRL);
        w.click("已退出");
        w.click("worker.exe");
        w.draw(vec![]);
        for label in [
            "采样区间  12:00:00 – 12:00:12  ·  4 次",
            "60.0%",
            "30.0%",
            "128.0 MiB",
            "≈8.0 KiB",
            "0 B",
        ] {
            assert!(w.visible(label).is_some(), "{label}");
        }
        w.click("查看性能历史");
        w.draw(vec![]);
        for label in [
            "进程回溯",
            "只读快照",
            "峰值  60.0%",
            "平均  30.0%",
            "15 秒前",
        ] {
            assert!(w.visible(label).is_some(), "{label}");
        }
        assert!(w.visible("进程详情").is_none());
        assert!(w.visible("结束进程").is_none());
        w.key(Key::Num1, Modifiers::CTRL);
        assert_eq!(w.app.page, Page::Lifecycle);
        w.click("读取 I/O");
        assert!(w.visible("峰值  4.1 KB/s").is_some());
        w.click("进程组");
        assert!(w.visible("峰值  5.6 KB/s").is_some());
        w.click("CPU");
        assert!(w.visible("峰值  75.0%").is_some());
        assert!(w.visible("只读快照").is_some());
        assert!(w.visible("进程详情").is_none());
        assert!(w.visible("结束进程").is_none());
        w.key(Key::Escape, Modifiers::NONE);
        w.draw(vec![]);
        assert!(w.visible("查看性能历史").is_some());
        w.click("复制记录");
        let text = w.copied.as_deref().unwrap();
        assert!(text.contains("累计读取  ≈8.0 KiB") && text.contains("CPU 峰值  60.0%"));
        w.click("查看父进程");
        assert!(w.visible("查看性能历史").is_none());
        w.click("返回子进程");
        assert!(w.visible("查看性能历史").is_some());
        w.click("关闭");
        assert!(!w.app.lifecycle.details_open());
        assert!(w.visible("reused.exe").is_none());
    }
}

#[test]
fn a_single_memory_sample_survives_expiry_in_the_open_replay_but_not_on_reopen() {
    let mut w = Window::open(crate::MIN_SIZE);
    let mut report = session(true);
    let record = Arc::make_mut(&mut report.rows[3]);
    let exit = SystemTime::now() - Duration::from_secs(601);
    record.exited.as_mut().unwrap().at = exit;
    record.started = Some(exit - Duration::from_millis(800));
    let key = record.key();
    let start = Instant::now();
    let mut other = key;
    other.pid += 1;
    w.app.live.push(frame(key, start, 0, None, None));
    w.app.live.push(frame(other, start, 600, Some(30.0), None));
    w.app.lifecycle.update(report);
    w.key(Key::Num6, Modifiers::CTRL);
    search(&mut w, "654");
    w.click("worker.exe");
    w.draw(vec![]);
    w.click("查看性能历史");
    w.draw(vec![]);
    w.app.live.push(frame(other, start, 601, Some(60.0), None));
    w.draw(vec![]);
    assert!(w.visible("内存工作集").is_some());
    assert!(w.visible("峰值  128.0 MiB").is_some());
    w.click("关闭");
    w.draw(vec![]);
    assert!(w.visible("查看性能历史").is_none());
    assert!(
        w.visible("性能历史已过期，仅保留最近 10 分钟的采样")
            .is_some()
    );
    assert!(w.app.lifecycle.details_open());
    w.click("复制记录");
    assert!(!w.copied.as_ref().unwrap().contains("采样区间"));
}

#[test]
fn unsampled_short_lifetime_is_distinct_from_an_expired_curve() {
    let mut w = Window::open(crate::MIN_SIZE);
    let mut report = session(true);
    let child = Arc::make_mut(&mut report.rows[3]);
    child.exited.as_mut().unwrap().at = SystemTime::now();
    child.started = Some(SystemTime::now() - Duration::from_millis(20));
    w.app.lifecycle.update(report);
    w.key(Key::Num6, Modifiers::CTRL);
    search(&mut w, "654");
    w.click("worker.exe");
    w.draw(vec![]);
    assert!(
        w.visible("未采到性能数据，进程可能在两次采样之间退出")
            .is_some()
    );
    assert!(w.visible("查看性能历史").is_none());
}

#[test]
fn paused_tracking_replay_respects_the_held_time_and_restores_navigation() {
    let mut w = Window::open(crate::MIN_SIZE);
    let report = session(false);
    let key = report.rows[3].key();
    let start = Instant::now();
    w.app
        .live
        .push(frame(key, start, 0, Some(25.0), Some(20.0)));
    w.app.lifecycle.update(report);
    w.app.live.paused = true;
    w.key(Key::Num6, Modifiers::CTRL);
    w.click("追踪中");
    w.app
        .live
        .push(frame(key, start, 50, Some(75.0), Some(15.0)));
    search(&mut w, "654");
    w.click("worker.exe");
    w.draw(vec![]);
    assert!(w.app.live.paused);
    w.click("恢复并查看");
    w.draw(vec![]);
    assert!(!w.app.live.paused);
    assert!(w.visible("峰值  25.0%").is_some());
    w.click("进程组");
    assert!(w.visible("峰值  45.0%").is_some());
    w.click("关闭");
    w.draw(vec![]);
    w.click("关闭");
    w.click("已定格");
    w.click("worker.exe");
    w.draw(vec![]);
    assert!(w.visible("75.0%").is_some());
}

#[test]
fn manual_hold_and_scrolling_keep_rows_stable_then_catch_up() {
    let mut w = Window::open(crate::MIN_SIZE);
    w.app.lifecycle.update(session(false));
    w.key(Key::Num6, Modifiers::CTRL);
    w.click("追踪中");
    w.app.lifecycle.update(session(true));
    w.draw(vec![]);
    assert!(w.visible("已定格").is_some());
    assert!(w.visible("reused.exe").is_some());
    search(&mut w, "654");
    w.click("worker.exe");
    w.draw(vec![]);
    assert!(w.visible("尚未退出").is_some());
    w.click("复制记录");
    assert!(w.copied.as_deref().unwrap().contains("定格时间"));
    w.click("关闭");
    w.key(Key::Escape, Modifiers::NONE);
    w.click("已定格");
    assert!(w.visible("worker.exe").is_some());
    let at = w.visible("worker.exe").unwrap().center();
    w.scroll_down(at);
    assert!(w.visible("已定格").is_some());
    let mut later = session(true);
    Arc::make_mut(&mut later.rows[3]).name = "latest.exe".into();
    w.app.lifecycle.update(later);
    w.draw(vec![]);
    assert!(w.visible("other.exe").is_some());
    w.click("已定格");
    assert!(w.visible("追踪中").is_some());
    assert!(w.visible("latest.exe").is_some());
}
