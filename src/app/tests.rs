use super::RustPulse;
use eframe::App;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape};

#[test]
fn about_opens_and_closes_at_both_window_sizes() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let ctx = egui::Context::default();
        let icon = eframe::icon_data::from_png_bytes(crate::ICON).unwrap();
        let mut app = RustPulse::new(&ctx, icon);
        let mut frame = eframe::Frame::_new_kittest();
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let mut draw = |app: &mut RustPulse, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
            // 无窗口测试不连接 GPU，显式丢弃本帧待上传的纹理。
            output.textures_delta.clear();
            output
        };

        // 从实际布局定位按钮，避免在测试里重复维护坐标。
        let output = draw(&mut app, vec![]);
        let about = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "关于" => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("关于按钮应可见");
        assert!(screen.contains_rect(about));
        assert!(!app.show_about);

        let click = |pressed| Event::PointerButton {
            pos: about.center(),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(
            &mut app,
            vec![
                Event::PointerMoved(about.center()),
                click(true),
                click(false),
            ],
        );
        assert!(app.show_about);
        draw(
            &mut app,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!app.show_about);
    }
}
