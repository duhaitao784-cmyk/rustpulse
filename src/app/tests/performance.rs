use super::*;
use crate::model::MemoryDetails;
use egui::pos2;

#[test]
fn overview_peaks_use_the_last_thirty_seconds_and_pause_with_the_snapshot() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let start = w.app.live.history.back().unwrap().at;
    let push = |w: &mut Window, second, value| {
        let mut data = sample();
        data.sample.at = start + Duration::from_secs(second);
        data.sample.metrics.cpu_percent = value;
        w.app.update_data(Ok(data));
        w.draw(vec![]);
    };
    assert!(w.visible("峰值 18.2%").is_none());
    push(&mut w, 1, Some(42.0));
    push(&mut w, 3, Some(21.0));
    push(&mut w, 31, Some(12.0));
    assert!(w.visible("峰值 42.0%").is_some());
    w.click("实时 · 1 秒");
    w.click(icons::CPU);
    w.click("15 秒");
    assert!(w.visible("峰值 42.0%").is_some());
    w.click("已暂停");
    push(&mut w, 32, None);
    assert!(w.visible("峰值 42.0%").is_none());
    assert!(w.visible("峰值 21.0%").is_some());
    w.screen.set_width(980.0);
    w.draw(vec![]);
    assert!(w.visible("峰值 21.0%").is_none());
    assert!(w.visible("CPU 使用率").is_some());
}

#[test]
fn medium_height_keeps_both_charts_and_the_summary_in_view() {
    let mut w = Window::open(egui::vec2(1120.0, 650.0));
    w.click(icons::CPU);
    for label in ["当前", "平均", "峰值", "18.2 %", "CPU 1"] {
        let rect = w.visible(label).unwrap_or_else(|| panic!("未显示 {label}"));
        assert!(rect.bottom() <= w.screen.bottom() - 24.0);
    }
    w.click(icons::MEMORY);
    assert!(w.visible("非分页池").is_some());
    w.screen.set_height(600.0);
    w.click(icons::HARD_DRIVE);
    for label in ["读取", "写入", "200.0 MB/s", "50.0 MB/s"] {
        assert!(w.visible(label).is_some(), "{label}");
    }
}

#[test]
fn all_32_logical_processors_fit_and_selection_follows_refresh() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut data = sample();
    data.sample.metrics.logical_cpus = (0..32).map(|i| Some(i as f32)).collect();
    data.sample.metrics.physical_cores = Some(16);
    w.app.update_data(Ok(data));
    w.key(Key::Num2, Modifiers::CTRL);
    assert!(w.visible("16 核心 · 32 线程").is_some());
    for i in 0..32 {
        assert!(w.visible(&format!("CPU {i}")).is_some());
    }
    w.screen.max = pos2(1707.0, 998.0);
    w.draw(vec![]);
    w.draw(vec![]);
    let first_row_end = w.visible("CPU 3").unwrap();
    let last = w.visible("CPU 31").unwrap();
    assert!((first_row_end.left() - last.left()).abs() < 1.0);
    assert!(w.visible("CPU 4").unwrap().top() > first_row_end.bottom());
    w.click("CPU 31");
    assert!(w.visible("CPU 31 使用率").is_some());
    assert!(w.visible("31.0 %").is_some());
    w.click("查看总体");
    assert!(w.visible("CPU 使用率").is_some());
    w.click("CPU 0");
    w.click("CPU 0");
    assert!(w.visible("18.2 %").is_some());
    w.click("CPU 31");
    w.app.update_data(Ok(sample()));
    w.draw(vec![]);
    assert!(w.visible("CPU 使用率").is_some());
    assert!(w.visible("查看总体").is_none());
}

#[test]
fn large_cpu_grid_scrolls_without_moving_the_main_chart() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let m = &mut w.app.live.history.back_mut().unwrap().metrics;
    m.logical_cpus = vec![Some(100.0); 128];
    m.physical_cores = Some(64);
    w.key(Key::Num2, Modifiers::CTRL);
    let first = w.visible("CPU 0").unwrap().center();
    assert!(w.visible("CPU 127").is_none());
    w.scroll_down(first);
    assert!(w.visible("CPU 使用率").is_some());
    w.click("CPU 127");
    assert!(w.visible("CPU 127 使用率").is_some());
    assert!(w.visible("100.0 %").is_some());
}

#[test]
fn committed_memory_is_separate_from_physical_ram_and_optional() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.click(icons::MEMORY);
    assert!(w.visible("已用 8.00 GiB  /  共 16.00 GiB").is_some());
    assert!(w.visible("50.0 %").is_some());
    assert!(w.visible("—").is_some());
    let mut snapshot = sample();
    snapshot.sample.metrics.memory.as_mut().unwrap().details = Some(MemoryDetails {
        committed: 18 << 30,
        commit_limit: 32 << 30,
        commit_peak: 22 << 30,
        system_cache: 3 << 30,
        paged_pool: 350 << 20,
        nonpaged_pool: 512 << 20,
    });
    w.app.update_data(Ok(snapshot));
    w.draw(vec![]);
    for text in [
        "18.00 GiB / 32.00 GiB",
        "50.0 %",
        "22.00 GiB",
        "3.00 GiB",
        "350.0 MiB",
        "512.0 MiB",
    ] {
        assert!(w.visible(text).is_some(), "{text}");
    }
}

#[test]
fn independent_rates_and_shared_hover_keep_the_same_sample_time() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut next = sample();
    next.sample.at = w.app.live.history.back().unwrap().at + Duration::from_secs(30);
    next.sample.local_time = "09:25:40".into();
    next.sample.metrics.disk_read_mb_sec = None;
    next.sample.metrics.disk_write_mb_sec = Some(0.5);
    next.sample.metrics.download_mbps = Some(2.5);
    next.sample.metrics.upload_mbps = Some(0.0004);
    w.app.update_data(Ok(next));
    w.click(icons::HARD_DRIVE);
    for label in ["读取", "写入", "— MB/s", "500.0 KB/s", "200.0 MB/s"] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    w.click(icons::WIFI_HIGH);
    for label in ["下载", "上传", "2.5 Mbps", "400.0 bps"] {
        assert!(w.visible(label).is_some(), "{label}");
    }
    let left = w.visible("60 秒前").unwrap().center();
    let right = w.visible("现在").unwrap().center();
    let mid = pos2((left.x + right.x) / 2.0, left.y - 70.0);
    w.draw(vec![Event::PointerMoved(mid)]);
    w.draw(vec![]);
    for label in ["09:25:10", "下载   200.0 Kbps", "上传   50.0 Kbps"] {
        let rect = w
            .visible(label)
            .unwrap_or_else(|| panic!("提示缺少 {label}"));
        assert!(rect.height() < 24.0, "读数和单位应在同一行 {label}");
    }
    w.click("实时 · 1 秒");
    w.click("15 秒");
    assert!(w.visible("暂停时").is_some());
    assert!(w.visible("15 秒前").is_some());
    assert!(w.visible("50.0 Kbps").is_none());
}

#[test]
fn smallest_window_can_reach_the_second_chart_and_details() {
    for (icon, last) in [
        (icons::CPU, "CPU 1"),
        (icons::MEMORY, "非分页池"),
        (icons::HARD_DRIVE, "写入"),
        (icons::WIFI_HIGH, "上传"),
    ] {
        let mut w = Window::open(crate::MIN_SIZE);
        w.key(Key::Num2, Modifiers::CTRL);
        w.click(icon);
        w.scroll_down(pos2(220.0, 148.0));
        assert!(w.visible(last).is_some(), "未能滚动到 {last}");
    }
}
