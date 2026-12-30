use super::{Theme, action, icon, panel, row, strong};
use egui::{Align2, Color32, Painter, Rect, Response, StrokeKind, Ui, vec2};

/// 指标和筛选项共用一个面板，每项仍可独立点击。窄窗口允许换成两行。
pub struct Overview {
    bounds: Rect,
    columns: usize,
    height: f32,
    theme: Theme,
}

impl Overview {
    pub fn new(ui: &mut Ui, theme: Theme, columns: usize, rows: usize, height: f32) -> Self {
        let bounds = row(ui, height * rows as f32);
        let p = ui.painter();
        panel(p, bounds, theme);
        let inset = (height * 0.18).min(16.0);
        for i in 1..columns {
            let x = bounds.left() + bounds.width() * i as f32 / columns as f32;
            p.vline(
                x,
                bounds.top() + inset..=bounds.bottom() - inset,
                theme.border(),
            );
        }
        for i in 1..rows {
            let y = bounds.top() + i as f32 * height;
            p.hline(
                bounds.left() + inset..=bounds.right() - inset,
                y,
                theme.border(),
            );
        }
        Self {
            bounds,
            columns,
            height,
            theme,
        }
    }

    pub fn item(
        &self,
        ui: &Ui,
        index: usize,
        id: impl egui::AsIdSalt,
        selected: Option<Color32>,
    ) -> Response {
        let width = self.bounds.width() / self.columns as f32;
        let origin = self.bounds.min
            + vec2(
                (index % self.columns) as f32 * width,
                (index / self.columns) as f32 * self.height,
            );
        let rect = Rect::from_min_size(origin, vec2(width, self.height));
        let click = action(ui, rect, id);
        let inset = rect.shrink(if self.height < 45.0 { 3.0 } else { 5.0 });
        let p = ui.painter();
        if let Some(color) = selected {
            p.rect_filled(inset, 8, color.gamma_multiply(0.09));
            p.rect_filled(
                Rect::from_center_size(inset.center_bottom(), vec2(inset.width() * 0.42, 2.5)),
                2,
                color,
            );
        } else if click.hovered() || click.has_focus() {
            p.rect_filled(inset, 8, self.theme.surface);
        }
        if click.has_focus() {
            p.rect_stroke(
                inset,
                8,
                egui::Stroke::new(1.0, self.theme.accent),
                StrokeKind::Inside,
            );
        }
        click
    }

    pub fn count(
        &self,
        p: &Painter,
        rect: Rect,
        label: &str,
        value: String,
        glyph: &str,
        color: Color32,
    ) {
        let t = self.theme;
        if rect.height() < 45.0 {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                strong(13.0),
                t.secondary,
            );
        } else if rect.width() < 140.0 || rect.height() < 64.0 {
            p.text(
                rect.center() - vec2(0.0, 11.0),
                Align2::CENTER_CENTER,
                label,
                strong(12.5),
                t.secondary,
            );
            p.text(
                rect.center() + vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                value,
                strong(18.0),
                color,
            );
        } else {
            let start = rect.left_center() + vec2(21.0, -15.0);
            icon(p, start + vec2(9.0, 0.0), glyph, 19.0, color);
            p.text(
                start + vec2(25.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                strong(13.5),
                t.secondary,
            );
            p.text(
                start + vec2(0.0, 28.0),
                Align2::LEFT_CENTER,
                value,
                strong(24.0),
                t.fg,
            );
        }
    }
}
