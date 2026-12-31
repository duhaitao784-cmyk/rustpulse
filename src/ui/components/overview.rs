use super::{Theme, action, icon_tile, panel, row, strong};
use egui::{Align2, Color32, Painter, Rect, Response, Stroke, StrokeKind, Ui, vec2};

/// 指标和筛选项共用网格，间距从给定的总高度内扣除，避免把下方的表格挤出首屏。
pub struct Overview {
    bounds: Rect,
    columns: usize,
    size: egui::Vec2,
    gap: f32,
    theme: Theme,
}

impl Overview {
    pub fn new(ui: &mut Ui, theme: Theme, columns: usize, rows: usize, height: f32) -> Self {
        let bounds = row(ui, height * rows as f32);
        let gap = if height < 65.0 || bounds.width() < 640.0 {
            6.0
        } else {
            12.0
        };
        let size = vec2(
            (bounds.width() + gap) / columns as f32 - gap,
            (bounds.height() + gap) / rows as f32 - gap,
        );
        Self {
            bounds,
            columns,
            size,
            gap,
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
        let origin = self.bounds.min
            + vec2(
                (index % self.columns) as f32 * (self.size.x + self.gap),
                (index / self.columns) as f32 * (self.size.y + self.gap),
            );
        let rect = Rect::from_min_size(origin, self.size);
        let click = action(ui, rect, id);
        let p = ui.painter();
        let t = self.theme;
        panel(p, rect, t);
        if let Some(color) = selected {
            p.rect(
                rect,
                12,
                color.gamma_multiply(0.055),
                Stroke::new(1.5, color),
                StrokeKind::Inside,
            );
        } else if click.hovered() {
            p.rect(
                rect,
                12,
                t.symbol.gamma_multiply(0.035),
                Stroke::new(1.0, t.symbol.gamma_multiply(0.55)),
                StrokeKind::Inside,
            );
        }
        if click.has_focus() {
            p.rect_stroke(
                rect.expand(1.0),
                13,
                Stroke::new(1.5, t.accent),
                StrokeKind::Outside,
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
            let name = p.layout_no_wrap(label.to_owned(), strong(13.0), t.secondary);
            let count = p.layout_no_wrap(value, strong(14.0), color);
            let width = name.size().x + 8.0 + count.size().x;
            if rect.width() >= 120.0 && width + 16.0 <= rect.width() {
                let start = rect.center() - vec2(width * 0.5, 0.0);
                p.galley(start - vec2(0.0, name.size().y * 0.5), name, t.secondary);
                p.galley(
                    start + vec2(width - count.size().x, -count.size().y * 0.5),
                    count,
                    color,
                );
            } else {
                p.galley(rect.center() - name.size() * 0.5, name, t.secondary);
            }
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
            let at = rect.left_center() + vec2(32.0, 0.0);
            icon_tile(p, at, glyph, 34.0, color);
            let start = at + vec2(29.0, 0.0);
            p.text(
                start - vec2(0.0, 14.0),
                Align2::LEFT_CENTER,
                label,
                strong(13.0),
                t.secondary,
            );
            p.text(
                start + vec2(0.0, 10.0),
                Align2::LEFT_CENTER,
                value,
                strong(23.0),
                t.fg,
            );
        }
    }
}
