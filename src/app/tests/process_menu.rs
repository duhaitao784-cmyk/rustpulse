use super::*;
use crate::actions::tests::{actual_key, controlled_child};

fn snapshot(key: ProcessKey) -> Snapshot {
    let mut data = sample();
    data.processes[0].key = key;
    data.processes[0].name = "受控程序.exe".into();
    data
}

impl Window {
    fn menu_for(&mut self, key: ProcessKey) {
        self.app.update_data(Ok(snapshot(key)));
        self.draw(vec![]);
        self.draw(vec![]);
        self.click_with("受控程序.exe", PointerButton::Secondary);
        self.draw(vec![]);
        for item in ["查看进程详情", "打开文件所在位置", "结束进程"] {
            assert!(self.visible(item).is_some(), "菜单项不可见 {item}");
        }
    }
}

#[test]
fn context_target_follows_resort_and_details_track_only_that_instance() {
    let key = actual_key(std::process::id());
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.menu_for(key);
    let mut refreshed = snapshot(key);
    refreshed.processes[0].cpu_percent = Some(0.1);
    refreshed.processes[0].run_seconds = 7322;
    refreshed.processes.reverse();
    w.app.update_data(Ok(refreshed));
    w.draw(vec![]);
    assert!(w.visible(&format!("已选中 PID {}", key.pid)).is_some());
    w.click("查看进程详情");
    w.draw(vec![]);
    assert!(w.visible("进程详情").is_some());
    assert!(w.visible("父进程 PID").is_some());
    assert!(w.visible("2 小时 2 分 2 秒").is_some());
    assert!(w.visible("可执行文件路径").is_some());
    w.key(Key::Num2, Modifiers::CTRL);
    assert_eq!(w.app.page, Page::Processes);
    let mut next = snapshot(key);
    next.processes[0].run_seconds = 7323;
    w.app.update_data(Ok(next));
    w.draw(vec![]);
    assert!(w.visible("2 小时 2 分 3 秒").is_some());

    let reused = ProcessKey {
        started: key.started.map(|time| time + Duration::from_nanos(100)),
        ..key
    };
    w.app.update_data(Ok(snapshot(reused)));
    w.draw(vec![]);
    assert!(w.visible("已退出").is_some());
    assert!(w.visible("2 小时 2 分 3 秒").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("进程详情").is_none());
}

#[test]
fn small_window_menu_disables_self_termination_and_esc_preserves_search() {
    let me = actual_key(std::process::id());
    let mut w = Window::open(crate::MIN_SIZE);
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("受控程序".into())]);
    w.menu_for(me);
    w.click("结束进程");
    assert!(w.visible("确认结束进程？").is_none());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("查看进程详情").is_none());
    assert!(w.visible("1 / 4 个进程").is_some());
    w.menu_for(me);
    w.click("查看进程详情");
    w.draw(vec![]);
    assert!(w.visible("进程详情").is_some());
    assert!(w.visible("打开文件所在位置").is_some());
    w.click("关闭");
    assert!(w.visible("进程详情").is_none());
}

#[test]
fn cancel_and_stale_confirmation_never_terminate_the_process() {
    let (mut child, key) = controlled_child();
    let mut w = Window::open(crate::MIN_SIZE);
    w.menu_for(key);
    w.click("结束进程");
    w.draw(vec![]);
    assert!(w.visible("确认结束进程？").is_some());
    assert!(w.visible("确认结束").is_some());
    assert!(child.try_wait().unwrap().is_none());
    w.click("取消");
    assert!(w.visible("确认结束进程？").is_none());
    assert!(child.try_wait().unwrap().is_none());
    w.menu_for(key);
    w.click("结束进程");
    w.app.update_data(Ok(sample()));
    w.draw(vec![]);
    assert!(w.visible("该进程已退出").is_some());
    w.click("确认结束");
    assert!(w.visible("确认结束进程？").is_some());
    assert!(child.try_wait().unwrap().is_none());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("确认结束进程？").is_none());
    assert!(child.wait().unwrap().success());
}

#[test]
fn confirmed_child_exits_and_is_removed_even_when_display_is_paused() {
    let (mut child, key) = controlled_child();
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.click("实时 · 1 秒");
    w.menu_for(key);
    w.click("结束进程");
    w.draw(vec![]);
    w.click("确认结束");
    let timeout = Instant::now() + Duration::from_secs(5);
    while w.visible("受控程序.exe").is_some() && Instant::now() < timeout {
        std::thread::sleep(Duration::from_millis(10));
        w.draw(vec![]);
    }
    assert!(w.visible("受控程序.exe").is_none());
    assert!(w.visible("已暂停").is_some());
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

#[test]
fn double_click_and_copy_path_use_the_full_executable_name() {
    let key = actual_key(std::process::id());
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.app.update_data(Ok(snapshot(key)));
    w.draw(vec![]);
    w.draw(vec![]);
    w.click("受控程序.exe");
    w.click("受控程序.exe");
    w.draw(vec![]);
    assert!(w.visible("进程详情").is_some());
    w.click(icons::COPY);
    assert!(w.visible("已复制").is_some());
    let copied = std::path::PathBuf::from(w.copied.unwrap());
    assert_eq!(
        copied.canonicalize().unwrap(),
        std::env::current_exe().unwrap().canonicalize().unwrap()
    );
}

#[test]
fn sampling_failure_revokes_confirmation_without_claiming_exit() {
    let (mut child, key) = controlled_child();
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.menu_for(key);
    w.click("结束进程");
    w.draw(vec![]);
    assert!(w.visible("确认结束进程？").is_some());
    w.app.update_data(Err("暂时无法采集"));
    w.draw(vec![]);
    assert!(w.visible("暂时无法采集").is_some());
    assert!(w.visible("确认结束").is_none());
    assert!(w.visible("该进程已退出").is_none());
    w.app.update_data(Ok(snapshot(key)));
    w.draw(vec![]);
    assert!(w.visible("受控程序.exe").is_some());
    assert!(child.try_wait().unwrap().is_none());
    assert!(child.wait().unwrap().success());
}
