use super::{Page, RustPulse};
use crate::model::{Metrics, Process, ProcessKey, ProcessState, Sample, Snapshot};
use eframe::App;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant, SystemTime};

mod alerts;
mod appearance;
mod daily;
mod history;
mod lifecycle;
mod network;
mod performance;
#[cfg(windows)]
mod process_history;
#[cfg(windows)]
mod process_menu;
mod process_tree;
mod system;
#[cfg(windows)]
mod update;

// 固定的交互测试数据只在测试编译时使用，不启动后台线程。
fn sample() -> Snapshot {
    let process = |name: &str, pid, cpu| Process {
        key: ProcessKey {
            pid,
            started: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(50)),
        },
        name: name.into(),
        parent_pid: Some(1111),
        run_seconds: 3661,
        cpu_ms: 1250,
        state: ProcessState::Running,
        cpu_percent: Some(cpu),
        memory_bytes: Some(10_485_760),
        read_bytes_sec: Some(1500.0),
        write_bytes_sec: Some(0.0),
    };
    Snapshot {
        wall_at: chrono::Local::now().fixed_offset(),
        network: crate::model::network::NetworkSnapshot::empty(),
        sample: Sample {
            rankings: Default::default(),
            process_history: Default::default(),
            at: Instant::now(),
            local_time: "09:25:10".to_owned(),
            metrics: Metrics {
                cpu_percent: Some(18.2),
                logical_cpus: vec![Some(8.0), Some(28.4)],
                cpu_model: "Test CPU".into(),
                physical_cores: Some(1),
                memory: Some(crate::model::Memory {
                    total_bytes: 16 << 30,
                    available_bytes: 8 << 30,
                    details: None,
                }),
                disk_read_mb_sec: Some(200.0),
                disk_write_mb_sec: Some(50.0),
                download_mbps: Some(0.2),
                upload_mbps: Some(0.05),
            },
        },
        processes: vec![
            process("chrome.exe", 12648, 9.8),
            process("Code.exe", 9512, 6.2),
            process("Photos.exe", 7280, 0.0),
            process("Notepad.exe", 17048, 0.4),
        ],
    }
}

struct Window {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: RustPulse,
    screen: Rect,
    system_theme: Option<egui::Theme>,
    labels: Vec<(String, Rect)>,
    copied: Option<String>,
    _temp_dir: Option<tempfile::TempDir>,
}

impl Window {
    fn open(size: Vec2) -> Self {
        // 每个测试窗口独立保存设置，重启测试则显式复用同一目录。
        let dir = tempfile::tempdir().unwrap();
        let mut window = Self::with_appearance(size, None, dir.path());
        window._temp_dir = Some(dir);
        window
    }

    fn with_appearance(
        size: Vec2,
        system_theme: Option<egui::Theme>,
        data_dir: &std::path::Path,
    ) -> Self {
        let ctx = egui::Context::default();
        let mut app = RustPulse::init(&ctx, Some(data_dir.to_owned()));
        app.update_data(Ok(sample()));
        app.system = super::SystemPage::with_info(crate::model::system::SystemInfo {
            collected_at: "09:25:10".into(),
            host: Some("TEST-WORKSTATION".into()),
            device: Some("Test hardware".into()),
            ..Default::default()
        });
        let mut window = Self {
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            screen: Rect::from_min_size(Pos2::ZERO, size),
            system_theme,
            labels: Vec::new(),
            copied: None,
            _temp_dir: None,
        };
        window.draw(vec![]);
        window
    }

    fn draw(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(self.screen),
            system_theme: self.system_theme,
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            self.app.logic(ui.ctx(), &mut self.frame);
            self.app.ui(ui, &mut self.frame);
        });
        // 无窗口测试不连接 GPU，显式丢弃本帧待上传的纹理。
        output.textures_delta.clear();
        for cmd in output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = cmd {
                self.copied = Some(text);
            }
        }
        self.labels.clear();
        for item in output.shapes {
            if let Shape::Text(text) = item.shape {
                let label = text.galley.text();
                assert!(!label.contains("use of widget ID"), "控件 ID 冲突 {label}");
                self.labels
                    .push((label.to_owned(), text.visual_bounding_rect()));
            }
        }
    }

    fn visible(&self, label: &str) -> Option<Rect> {
        self.labels.iter().find_map(|(text, rect)| {
            (text == label && self.screen.contains_rect(*rect)).then_some(*rect)
        })
    }

    fn click(&mut self, label: &str) {
        self.click_with(label, PointerButton::Primary);
    }

    fn click_theme(&mut self, label: &str) {
        if self.visible("跟随系统").is_none() {
            let current = self.ctx.options(|o| o.theme_preference);
            self.click(match current {
                egui::ThemePreference::Light => icons::SUN,
                egui::ThemePreference::Dark => icons::MOON,
                egui::ThemePreference::System => icons::MONITOR,
            });
        }
        self.click(label);
    }

    fn click_page(&mut self, page: Page) {
        let target = self
            .ctx
            .read_response(crate::ui::sidebar::page_id(page))
            .unwrap_or_else(|| panic!("找不到导航按钮 {}", page.title()));
        assert!(self.screen.contains_rect(target.rect));
        self.click_at(target.rect.center(), PointerButton::Primary);
    }

    fn click_with(&mut self, label: &str, button: PointerButton) {
        let pos = self
            .visible(label)
            .unwrap_or_else(|| panic!("找不到 {label}"))
            .center();
        self.click_at(pos, button);
    }

    fn click_at(&mut self, pos: Pos2, button: PointerButton) {
        self.click_frame(pos, button);
        self.draw(vec![]);
    }

    fn click_frame(&mut self, pos: Pos2, button: PointerButton) {
        let press = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.draw(vec![Event::PointerMoved(pos), press(true), press(false)]);
    }

    fn scroll_down(&mut self, pos: Pos2) {
        self.draw(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Page,
                delta: egui::vec2(0.0, -4.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            },
        ]);
        for _ in 0..12 {
            self.draw(vec![]);
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.draw(vec![event(true), event(false)]);
        self.draw(vec![]);
    }
}

#[test]
fn about_opens_and_closes_at_both_window_sizes() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut window = Window::open(size);
        assert!(window.visible("chrome.exe").is_some());
        window.click("关于");
        assert!(window.app.show_about);
        window.key(Key::Num2, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::Processes);
        window.key(Key::Escape, Modifiers::NONE);
        assert!(!window.app.show_about);
    }
}

#[test]
fn sidebar_and_shortcuts_switch_pages_in_both_layouts() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut window = Window::open(size);
        assert_eq!(window.app.page, Page::Processes);
        window.click_page(Page::Performance);
        assert_eq!(window.app.page, Page::Performance);
        window.click_page(Page::System);
        assert_eq!(window.app.page, Page::System);
        assert!(window.visible("TEST-WORKSTATION").is_some());
        assert!(window.visible("系统运行时间").is_some());
        window.click_theme("深色");
        assert_eq!(window.ctx.theme(), egui::Theme::Dark);
        window.click_theme("浅色");
        assert_eq!(window.ctx.theme(), egui::Theme::Light);
        window.key(Key::Num1, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::Processes);
        window.key(Key::Num2, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::Performance);
        window.key(Key::Num3, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::System);
        assert!(window.visible("本机数据").is_some());
        assert!(window.visible("示例数据").is_none());
    }
}

#[test]
fn search_is_preserved_across_pages_and_escape_clears_it() {
    let mut window = Window::open(crate::INITIAL_SIZE);
    for (query, expected) in [
        ("9512", "Code.exe"),
        ("chROme", "chrome.exe"),
        ("xyz", "没有匹配的进程"),
    ] {
        window.key(Key::F, Modifiers::CTRL);
        window.draw(vec![Event::Text(query.to_owned())]);
        assert!(window.visible(expected).is_some(), "搜索 {query}");
        window.key(Key::Num3, Modifiers::CTRL);
        window.key(Key::Num1, Modifiers::CTRL);
        assert!(window.visible(expected).is_some());
        window.key(Key::Escape, Modifiers::NONE);
        assert!(window.visible("4 个进程").is_some());
    }
}

#[test]
fn column_sort_and_metric_click_have_independent_targets() {
    let mut window = Window::open(crate::INITIAL_SIZE);
    window.click(icons::ARROW_DOWN);
    assert_eq!(window.app.page, Page::Processes);
    assert!(
        window.visible("Photos.exe").unwrap().top() < window.visible("Notepad.exe").unwrap().top()
    );
    window.click(icons::MEMORY);
    assert_eq!(window.app.page, Page::Performance);
    assert!(window.visible("内存使用率").is_some());
    window.click("15 秒");
    assert!(window.visible("15 秒前").is_some());
    window.click(icons::HARD_DRIVE);
    assert!(window.visible("磁盘读写速度").is_some());
    window.click("30 秒");
    assert!(window.visible("30 秒前").is_some());
    window.click(icons::WIFI_HIGH);
    assert!(window.visible("网络吞吐量").is_some());
    window.click("60 秒");
    assert!(window.visible("60 秒前").is_some());
}

#[test]
fn refresh_preserves_search_and_selection_until_process_exits_or_pid_is_reused() {
    let mut window = Window::open(crate::INITIAL_SIZE);
    window.key(Key::F, Modifiers::CTRL);
    window.draw(vec![Event::Text("9512".into())]);
    window.click("Code.exe");
    assert!(window.visible("已选中 PID 9512").is_some());
    let mut changed = sample();
    changed.processes[1].cpu_percent = Some(25.0);
    changed.processes.reverse();
    window.app.update_data(Ok(changed));
    window.draw(vec![]);
    assert!(window.visible("1 / 4 个进程").is_some());
    assert!(window.visible("已选中 PID 9512").is_some());
    assert!(window.visible("25.0%").is_some());

    let mut reused = sample();
    reused.processes[1].key.started = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(51));
    reused.processes[1].name = "新进程.exe".into();
    window.app.update_data(Ok(reused));
    window.draw(vec![]);
    assert!(window.visible("新进程.exe").is_some());
    assert!(window.visible("已选中 PID 9512").is_none());
    window.click("新进程.exe");
    let mut exited = sample();
    exited.processes.remove(1);
    window.app.update_data(Ok(exited));
    window.draw(vec![]);
    assert!(window.visible("没有匹配的进程").is_some());
    assert!(window.visible("已选中 PID 9512").is_none());
    window.app.update_data(Ok(sample()));
    window.draw(vec![]);
    assert!(window.visible("Code.exe").is_some());
    assert!(window.visible("已选中 PID 9512").is_none());
}

#[test]
fn missing_metrics_stay_at_the_end_in_both_sort_directions() {
    let mut window = Window::open(crate::INITIAL_SIZE);
    let mut data = sample();
    data.processes[1].cpu_percent = None;
    window.app.update_data(Ok(data));
    window.draw(vec![]);
    for arrow in [icons::ARROW_DOWN, icons::ARROW_UP] {
        assert!(window.visible("—").is_some());
        for name in ["chrome.exe", "Photos.exe", "Notepad.exe"] {
            assert!(
                window.visible(name).unwrap().top() < window.visible("Code.exe").unwrap().top()
            );
        }
        window.click(arrow);
    }
}

#[test]
fn live_header_and_sampling_failures_are_visible_in_both_layouts() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut window = Window::open(size);
        assert!(window.visible("示例数据").is_none());
        assert!(window.visible("采样于 09:25:10").is_some());
        window.click("实时 · 1 秒");
        assert!(window.app.live.paused);
        window.key(Key::Num2, Modifiers::CTRL);
        assert!(window.visible("示例数据").is_none());
        window.click("已暂停");
        assert!(!window.app.live.paused);
        window.key(Key::Num1, Modifiers::CTRL);
        window.app.update_data(Err("无法采集，正在重试"));
        window.draw(vec![]);
        assert!(window.visible("采集异常").is_some());
        assert!(window.visible("无法采集，正在重试").is_some());
        assert!(window.visible("chrome.exe").is_none());
        window.app.update_data(Ok(sample()));
        window.draw(vec![]);
        assert!(window.visible("chrome.exe").is_some());
        assert!(window.visible("采集异常").is_none());
    }
}

#[test]
fn empty_and_partial_samples_show_no_invented_rates() {
    let mut window = Window::open(crate::INITIAL_SIZE);
    window.app.live.history.clear();
    window.app.processes.update(Vec::new());
    window.draw(vec![]);
    assert!(window.visible("正在读取本机进程…").is_some());
    window.key(Key::Num2, Modifiers::CTRL);
    assert!(window.visible("正在采集本机数据…").is_some());
    let mut warmup = sample();
    warmup.sample.metrics = Metrics::default();
    window.app.update_data(Ok(warmup));
    window.draw(vec![]);
    assert!(window.visible("— %").is_some());
    window.app.update_data(Ok(sample()));
    window.draw(vec![]);
    assert!(window.visible("18.2 %").is_some());
    assert!(window.visible("正在采集本机数据…").is_none());
}
