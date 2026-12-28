use super::{Page, RustPulse};
use eframe::App;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};
use egui_phosphor::regular as icons;

struct Window {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: RustPulse,
    screen: Rect,
    labels: Vec<(String, Rect)>,
}

impl Window {
    fn open(size: Vec2) -> Self {
        let ctx = egui::Context::default();
        let icon = eframe::icon_data::from_png_bytes(crate::ICON).unwrap();
        let app = RustPulse::new(&ctx, icon);
        let mut window = Self {
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            screen: Rect::from_min_size(Pos2::ZERO, size),
            labels: Vec::new(),
        };
        window.draw(vec![]);
        window
    }

    fn draw(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(self.screen),
            events,
            ..Default::default()
        };
        let mut output = self
            .ctx
            .run_ui(input, |ui| self.app.ui(ui, &mut self.frame));
        // 无窗口测试不连接 GPU，显式丢弃本帧待上传的纹理。
        output.textures_delta.clear();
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
        let pos = self
            .visible(label)
            .unwrap_or_else(|| panic!("找不到 {label}"))
            .center();
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.draw(vec![Event::PointerMoved(pos), press(true), press(false)]);
        self.draw(vec![]);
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
        window.click(icons::PULSE);
        assert_eq!(window.app.page, Page::Performance);
        window.click(icons::MONITOR);
        assert_eq!(window.app.page, Page::System);
        assert!(window.visible("DESKTOP-DEMO").is_some());
        window.click(icons::SUN);
        assert!(!window.app.dark);
        window.key(Key::Num1, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::Processes);
        window.key(Key::Num2, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::Performance);
        window.key(Key::Num3, Modifiers::CTRL);
        assert_eq!(window.app.page, Page::System);
        assert!(window.visible("示例数据").is_some());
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
        assert!(window.visible("12 个进程").is_some());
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
