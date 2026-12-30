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
    w.click("复制记录");
    let text = w.copied.unwrap();
    assert!(text.contains("启动时间  未知"));
    assert!(text.contains("退出时间  约 "));
    assert!(text.contains("运行时长  —"));
    assert!(text.contains("PID 321  ·  名称未确认"));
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
