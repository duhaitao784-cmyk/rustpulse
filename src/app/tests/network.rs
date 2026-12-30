use super::*;
use crate::model::network::{Connection, State};

fn connections() -> Snapshot {
    let mut snapshot = sample();
    let row = |local: &str, remote: Option<&str>, state, pid| Connection {
        local: local.parse().unwrap(),
        remote: remote.map(|address| address.parse().unwrap()),
        state,
        pid,
    };
    snapshot.network.entries = vec![
        row("127.0.0.1:18080", None, State::Listen, 17048),
        row("127.0.0.1:8080", None, State::Listen, 9512),
        row("[::1]:8080", None, State::UdpBound, 7280),
        row(
            "127.0.0.1:52341",
            Some("127.0.0.1:8080"),
            State::Established,
            12648,
        ),
        row("[::1]:65535", Some("[::1]:443"), State::TimeWait, 0),
    ];
    snapshot
}

fn network(size: Vec2) -> Window {
    let mut w = Window::open(size);
    w.app.update_data(Ok(connections()));
    w.key(Key::Num4, Modifiers::CTRL);
    assert_eq!(w.app.page, Page::Network);
    w
}

fn search(w: &mut Window, text: &str) {
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text(text.into())]);
    w.draw(vec![]);
}

#[test]
fn port_uses_exact_local_numbers_and_keeps_each_protocol_and_owner() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = network(size);
        assert!(w.visible("5 条记录  ·  4 个进程").is_some());
        search(&mut w, "8080");
        assert!(w.visible("2 条记录  ·  2 个进程").is_some());
        assert!(w.visible("Code.exe").is_some());
        if size == crate::MIN_SIZE {
            let footer = w.visible("IPv6").unwrap().top();
            for address in ["127.0.0.1:8080", "[::1]:8080"] {
                assert!(w.visible(address).unwrap().bottom() < footer);
            }
        }
        assert!(w.visible("18080").is_none());
        assert!(w.visible("chrome.exe").is_none());
        w.click("IPv6");
        assert!(w.visible("1 条记录  ·  1 个进程").is_some());
        assert!(w.visible("Photos.exe").is_some());
        assert!(w.visible("已绑定").is_some());
        w.click("全部");
        w.click("TCP 监听");
        assert!(w.visible("9512").is_some());
        assert!(w.visible("1 条记录  ·  1 个进程").is_some());
        w.click("UDP 绑定");
        assert!(w.visible("7280").is_some());
        w.click("全部记录");
        w.click("远端端口");
        assert!(w.visible("52341").is_some());
        assert!(w.visible("chrome.exe").is_some());
        assert!(w.visible("1 条记录  ·  1 个进程").is_some());
        w.key(Key::Num1, Modifiers::CTRL);
        assert!(w.visible("4 个进程").is_some());
        w.click_page(Page::Network);
        assert!(w.visible("52341").is_some());
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.visible("5 条记录  ·  4 个进程").is_some());
    }
}

#[test]
fn invalid_ports_empty_results_and_missing_protocols_are_distinct() {
    let mut w = network(crate::INITIAL_SIZE);
    for text in ["0", "65536", "-1", "+1", "80abc", "80.5"] {
        search(&mut w, text);
        assert!(
            w.visible("请输入 1 至 65535 之间的整数端口号").is_some(),
            "{text}"
        );
        w.key(Key::Escape, Modifiers::NONE);
    }
    search(&mut w, "80");
    assert!(w.visible("本次采样未发现匹配记录").is_some());
    let mut partial = connections();
    partial.network.failures.push(("UDPv4", 5));
    w.app.update_data(Ok(partial));
    w.draw(vec![]);
    assert!(w.visible("部分网络数据缺失").is_some());
    assert!(w.visible("网络数据不完整，正在重试").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("Code.exe").is_some());
    let mut failed = sample();
    failed.network.failures = vec![("TCPv4", 5), ("TCPv6", 5), ("UDPv4", 5), ("UDPv6", 5)];
    w.app.update_data(Ok(failed));
    w.draw(vec![]);
    assert!(w.visible("网络采集失败").is_some());
    w.app.update_data(Ok(connections()));
    w.draw(vec![]);
    assert!(w.visible("网络采集失败").is_none());
    w.click("其他 TCP");
    assert!(w.visible("TIME WAIT").is_some());
    assert!(w.visible("未提供 PID").is_some());
    assert!(w.visible("1 条记录  ·  0 个进程").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    search(&mut w, "65535");
    assert!(w.visible("系统未提供所属进程，无法查看进程详情").is_some());
    w.click_with("TIME WAIT", PointerButton::Secondary);
    assert!(w.visible("结束进程").is_none());
}

#[test]
fn filters_combine_with_numeric_sort_and_shared_pause() {
    let mut w = network(crate::INITIAL_SIZE);
    assert!(w.visible("8080").unwrap().top() < w.visible("18080").unwrap().top());
    w.click(icons::ARROW_UP);
    assert!(w.visible("65535").unwrap().top() < w.visible("18080").unwrap().top());
    w.click("进程名");
    search(&mut w, "cOdE");
    assert!(w.visible("Code.exe").is_some());
    assert!(w.visible("1 条记录  ·  1 个进程").is_some());
    w.click("PID");
    search(&mut w, "95");
    assert!(w.visible("本次采样未发现匹配记录").is_some());
    w.draw(vec![Event::Text("12".into())]);
    assert!(w.visible("Code.exe").is_some());
    w.click("IP 地址");
    search(&mut w, "::1");
    assert!(w.visible("2 条记录  ·  1 个进程").is_some());
    w.click("实时 · 1 秒");
    assert!(w.app.live.paused);
    w.key(Key::Num2, Modifiers::CTRL);
    assert!(w.visible("已暂停").is_some());
    w.click("已暂停");
    w.key(Key::Num4, Modifiers::CTRL);
    assert!(w.visible("2 条记录  ·  1 个进程").is_some());
}

#[test]
fn refresh_rejoins_by_process_identity_and_never_maps_an_older_socket_to_a_new_pid() {
    let mut w = network(crate::INITIAL_SIZE);
    search(&mut w, "8080");
    w.click("Photos.exe");
    assert!(w.visible("PID 7280").is_some());
    let mut data = connections();
    data.processes.reverse();
    data.network.entries.reverse();
    w.app.update_data(Ok(data));
    w.draw(vec![]);
    assert!(w.visible("PID 7280").is_some());
    w.click(icons::COPY);
    assert_eq!(w.copied.as_deref(), Some("7280"));

    let mut replaced = connections();
    replaced.processes[2].key.started = Some(replaced.network.started_at + Duration::from_secs(1));
    replaced.processes[2].name = "replacement.exe".into();
    w.app.update_data(Ok(replaced));
    w.draw(vec![]);
    assert!(w.visible("replacement.exe").is_none());
    assert!(w.visible("未识别进程").is_some());
    assert!(w.visible("PID 9512").is_some());
    assert!(w.visible("2 条记录  ·  1 个进程").is_some());
    w.app.update_data(Ok(sample()));
    w.draw(vec![]);
    assert!(w.visible("本次采样未发现匹配记录").is_some());
    assert!(w.visible("进程详情").is_none());
}

#[cfg(windows)]
#[test]
fn network_details_and_menu_target_the_actual_owner_and_protect_self() {
    let key = crate::actions::tests::actual_key(std::process::id());
    let mut w = network(crate::INITIAL_SIZE);
    let mut data = connections();
    data.network.entries[1].pid = key.pid;
    data.network.entries[2].pid = 0;
    data.processes[1].key = key;
    data.processes.retain(|p| p.name == "Code.exe");
    w.app.update_data(Ok(data));
    search(&mut w, "8080");
    w.click("进程详情");
    w.draw(vec![]);
    assert!(w.visible("可执行文件路径").is_some());
    assert!(w.visible("父进程 PID").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("2 条记录  ·  1 个进程").is_some());
    w.click_with("Code.exe", PointerButton::Secondary);
    w.draw(vec![]);
    assert!(w.visible("查看进程详情").is_some());
    w.click("结束进程");
    assert!(w.visible("确认结束进程？").is_none());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("2 条记录  ·  1 个进程").is_some());
}

#[test]
fn large_list_keeps_bottom_rows_clickable_and_resets_scroll_on_search() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = network(size);
        let mut data = connections();
        let listener = data.network.entries[1];
        data.network.entries = (20000..20200)
            .map(|port| Connection {
                local: ([127, 0, 0, 1], port).into(),
                ..listener
            })
            .collect();
        w.app.update_data(Ok(data));
        w.draw(vec![]);
        w.draw(vec![]);
        assert!(w.visible("200 条记录  ·  1 个进程").is_some());
        if size == crate::INITIAL_SIZE {
            w.click("20007");
            assert!(w.visible("20007").is_some());
            assert!(w.visible("连接信息").is_none());
            for _ in 0..25 {
                w.draw(vec![]);
            }
            assert!(w.visible("127.0.0.1:20007").is_some());
            assert!(w.visible("20007").unwrap().bottom() < w.visible("IPv6").unwrap().top());
        }
        let pos = w.visible("Code.exe").unwrap().center();
        w.scroll_down(pos);
        assert!(w.visible("20000").is_none());
        search(&mut w, "20000");
        assert!(w.visible("1 条记录  ·  1 个进程").is_some());
        assert!(w.visible("Code.exe").is_some());
    }
}
