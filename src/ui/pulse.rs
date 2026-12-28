use std::f32::consts::TAU;

use egui::{Color32, Painter, Rect, pos2};

/// 侧边栏与设备横幅的静态装饰，不代表采样数据。
pub(super) fn paint(painter: &Painter, area: Rect) {
    let steps = (area.width() / 4.0).clamp(55.0, 180.0) as usize;
    for layer in (0..30).rev() {
        let depth = layer as f32 / 29.0;
        let points = (0..=steps)
            .map(|i| {
                let x = i as f32 / steps as f32;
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
            let fade = (x * 6.0).clamp(0.0, 1.0);
            Color32::from_rgba_unmultiplied(255, (60.0 + 106.0 * glow) as u8, 44, opacity)
                .gamma_multiply(fade)
        });
        painter.line(points, stroke);
    }
}
