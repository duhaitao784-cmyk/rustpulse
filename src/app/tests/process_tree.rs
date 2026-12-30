use super::*;

fn family() -> Snapshot {
    let mut data = sample();
    data.processes[1].parent_pid = Some(12648);
    data.processes[2].parent_pid = Some(9512);
    data.processes[3].parent_pid = Some(12648);
    data
}

fn tree(size: Vec2) -> Window {
    let mut w = Window::open(size);
    w.app.update_data(Ok(family()));
    w.click("进程树");
    w.draw(vec![]);
    w
}

#[test]
fn group_totals_survive_folding_and_only_apply_in_tree_mode() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = tree(size);
        assert!(w.visible("16.4%").is_some());
        assert!(w.visible("20.0 MiB").is_some());
        w.click(icons::MINUS_SQUARE);
        assert!(w.visible("16.4%").is_some());
        assert!(w.visible("40.0 MiB").is_some());

        w.click("按组汇总");
        assert!(w.visible("9.8%").is_some());
        assert!(w.visible("10.0 MiB").is_some());
        assert!(w.visible("16.4%").is_none());
        w.click("按组汇总");
        assert!(w.visible("16.4%").is_some());
        w.click("进程列表");
        assert!(w.visible("9.8%").is_some());
        assert!(w.visible("16.4%").is_none());
    }
}

#[test]
fn filtered_tree_counts_and_refreshes_hidden_descendants() {
    let mut w = tree(crate::INITIAL_SIZE);
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("7280".into())]);
    assert!(w.visible("Notepad.exe").is_none());
    assert!(w.visible("共 4").is_some());
    assert!(w.visible("共 2").is_some());
    assert!(w.visible("6.0 KB/s").is_some());

    let mut next = family();
    next.processes[3].cpu_percent = None;
    next.processes[3].write_bytes_sec = Some(2700.0);
    for process in &mut next.processes {
        process.read_bytes_sec = None;
    }
    w.app.update_data(Ok(next));
    w.draw(vec![]);
    assert!(w.visible("Notepad.exe").is_none());
    assert!(w.visible("16.0%*").is_some());
    assert!(w.visible("2.7 KB/s").is_some());
    assert!(w.visible("—").is_some());

    // 仅父进程命中时没有可展开的子行，仍需让用户知道该行是汇总值。
    w.key(Key::Escape, Modifiers::NONE);
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("12648".into())]);
    assert!(w.visible(icons::CARET_DOWN).is_none());
    assert!(w.visible("共 4").is_some());
    assert!(w.visible("16.0%*").is_some());
}

#[test]
fn grouped_parent_menu_and_details_target_the_parent_alone() {
    let mut w = tree(crate::INITIAL_SIZE);
    w.click("全部折叠");
    assert!(w.visible("9.8%").is_none());
    w.click_with("chrome.exe", PointerButton::Secondary);
    w.draw(vec![]);
    assert!(w.visible("PID 12648").is_some());
    w.click("查看进程详情");
    w.draw(vec![]);
    assert!(w.visible("进程详情").is_some());
    assert!(w.visible("9.8%").is_some());
    assert!(w.visible("10.0 MiB").is_some());
}

#[test]
fn arrows_and_bulk_controls_work_in_both_layouts() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = tree(size);
        assert!(w.visible("Code.exe").unwrap().left() > w.visible("chrome.exe").unwrap().left());
        w.click(icons::CARET_DOWN);
        assert!(w.visible("Code.exe").is_none());
        assert!(w.visible("1 / 4 个进程").is_some());
        assert!(w.visible("已选中 PID 12648").is_none());
        w.click(icons::CARET_RIGHT);
        assert!(w.visible("Code.exe").is_some());
        assert!(w.visible("进程详情").is_none());
        w.click(icons::MINUS_SQUARE);
        assert!(w.visible("Code.exe").is_none());
        w.click(icons::PLUS_SQUARE);
        assert!(w.visible("Code.exe").is_some());
        assert!(w.visible("4 个进程").is_some());
    }
}

#[test]
fn search_reveals_the_path_then_restores_the_previous_folds() {
    let mut w = tree(crate::INITIAL_SIZE);
    w.click("全部折叠");
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("7280".into())]);
    w.draw(vec![]);
    assert!(w.visible("匹配 1 个进程").is_some());
    let root = w.visible("chrome.exe").unwrap();
    let parent = w.visible("Code.exe").unwrap();
    let child = w.visible("Photos.exe").unwrap();
    assert!(root.left() < parent.left() && parent.left() < child.left());
    assert!(root.top() < parent.top() && parent.top() < child.top());
    assert!(w.visible("Notepad.exe").is_none());
    w.key(Key::Num3, Modifiers::CTRL);
    w.key(Key::Num1, Modifiers::CTRL);
    assert!(w.visible("Photos.exe").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("1 / 4 个进程").is_some());
    w.click("进程列表");
    assert!(w.visible("Photos.exe").is_some());
    w.click("进程树");
    assert!(w.visible("Photos.exe").is_none());
}

#[test]
fn refresh_and_sort_keep_the_right_click_target_on_the_child() {
    let mut w = tree(crate::INITIAL_SIZE);
    w.click_with("Photos.exe", PointerButton::Secondary);
    w.draw(vec![]);
    let mut next = family();
    next.processes.reverse();
    w.app.update_data(Ok(next));
    w.draw(vec![]);
    assert!(w.visible("已选中 PID 7280").is_some());
    assert!(w.visible("查看进程详情").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    w.click("进程名称");
    assert!(w.visible("Notepad.exe").unwrap().top() < w.visible("Code.exe").unwrap().top());
    assert!(w.visible("Code.exe").unwrap().top() < w.visible("Photos.exe").unwrap().top());
    assert!(w.visible("已选中 PID 7280").is_some());
    w.click("进程列表");
    assert!(w.visible("chrome.exe").unwrap().top() < w.visible("Notepad.exe").unwrap().top());
    assert!(w.visible("已选中 PID 7280").is_some());
}

#[test]
fn left_and_right_keys_only_fold_a_selected_branch_outside_the_search_field() {
    let mut w = tree(crate::INITIAL_SIZE);
    w.click("Code.exe");
    w.key(Key::ArrowLeft, Modifiers::NONE);
    assert!(w.visible("Photos.exe").is_none());
    assert!(w.visible("Notepad.exe").is_some());
    w.key(Key::ArrowRight, Modifiers::NONE);
    assert!(w.visible("Photos.exe").is_some());
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("exe".into())]);
    w.key(Key::ArrowLeft, Modifiers::NONE);
    assert!(w.visible("Photos.exe").is_some());
    w.draw(vec![Event::Text("x".into())]);
    assert!(w.visible("没有匹配的进程").is_some());
}

#[test]
fn deep_tree_keeps_pid_clear_and_scrolls_to_the_last_process_in_a_narrow_window() {
    let mut w = Window::open(crate::MIN_SIZE);
    let mut data = sample();
    let mut item = data.processes[0].clone();
    data.processes.clear();
    for i in 0..40 {
        item.key.pid = 20_000 + i;
        item.parent_pid = Some(item.key.pid - 1);
        item.name = format!("worker-{i}-with-a-long-process-name.exe");
        data.processes.push(item.clone());
    }
    w.app.update_data(Ok(data));
    w.click("进程树");
    let first = w.visible("20000").unwrap();
    for _ in 0..5 {
        w.scroll_down(first.center());
    }
    let last = w.visible("20039").unwrap();
    let name = w.visible(&item.name).unwrap();
    assert!(w.visible("…").is_some());
    assert!(last.left() > name.right());
    w.click(icons::MINUS_SQUARE);
    assert!(w.visible("20000").is_some());
    assert!(w.visible("20039").is_none());
}
