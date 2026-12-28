use std::f32::consts::TAU;

use egui::{Color32, Painter, Rect, pos2};

/// 欢迎页的装饰波纹。只在窗口需要重绘时绘制，不启动采样或动画计时器。
pub(super) fn paint(painter: &Painter, area: Rect) {
    for layer in (0..48).rev() {
        let depth = layer as f32 / 47.0;
        let points = (0..=200)
            .map(|i| {
                let x = i as f32 / 200.0;
                let y = 0.71 + 0.12 * depth
                    - 0.097 * (TAU * 1.8 * (x - 0.18) - 2.1 * depth).cos()
                    - 0.035 * (TAU * 3.4 * (x - 0.21) + 3.2 * depth).cos();
                pos2(
                    area.left() + x * area.width(),
                    area.top() + y * area.height(),
                )
            })
            .collect();
        let opacity = (160.0 * (1.0 - depth).powi(2) + 14.0) as u8;
        let stroke = egui::epaint::PathStroke::new_uv(1.0, move |_, pos| {
            let x = (pos.x - area.left()) / area.width();
            let glow = (TAU * (x - 0.24)).cos().powi(2) * (1.0 - depth);
            Color32::from_rgba_unmultiplied(255, (60.0 + 106.0 * glow) as u8, 44, opacity)
        });
        painter.line(points, stroke);
    }
}
