mod metrics;
pub use metrics::{Resource, chart, metric_cards};

use super::theme::{Theme, strong};
use egui::{
    Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, StrokeKind, Ui,
    pos2, vec2,
};

pub fn row(ui: &mut Ui, height: f32) -> Rect {
    ui.allocate_space(vec2(ui.available_width(), height)).1
}

pub fn panel(p: &Painter, rect: Rect, theme: Theme) {
    p.rect(rect, 12, theme.panel, theme.border(), StrokeKind::Inside);
}

pub fn icon(p: &Painter, at: Pos2, glyph: &str, size: f32, color: Color32) {
    p.text(
        at,
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(size, FontFamily::Name("icons".into())),
        color,
    );
}

pub fn action(ui: &Ui, rect: Rect, id: impl egui::AsIdSalt) -> Response {
    ui.interact(rect, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn page_title(ui: &mut Ui, title: &str, theme: Theme) -> (Rect, Rect) {
    let rect = row(ui, 42.0);
    let title_rect = ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        title,
        strong(25.0),
        theme.fg,
    );
    (rect, title_rect)
}

pub fn preview_header(ui: &mut Ui, title: &str, theme: Theme) {
    let (rect, title_rect) = page_title(ui, title, theme);
    let p = ui.painter();
    let badge = Rect::from_center_size(
        pos2(title_rect.right() + 53.0, rect.center().y + 1.0),
        vec2(82.0, 25.0),
    );
    p.rect_filled(badge, 6, theme.amber.gamma_multiply(0.12));
    icon(
        p,
        badge.left_center() + vec2(14.0, 0.0),
        egui_phosphor::regular::FLASK,
        15.0,
        theme.amber,
    );
    p.text(
        badge.right_center() - vec2(9.0, 0.0),
        Align2::RIGHT_CENTER,
        "示例数据",
        FontId::proportional(12.0),
        theme.amber,
    );
    ui.interact(badge, ui.make_persistent_id("sample"), Sense::hover())
        .on_hover_text("页面展示静态示例，尚未采集此电脑的数据。");
}

pub fn format_memory(memory: Option<u64>) -> String {
    let Some(bytes) = memory else {
        return "—".into();
    };
    let mib = bytes as f64 / 1_048_576.0;
    if mib >= 1024.0 {
        format!("{:.2} GiB", mib / 1024.0)
    } else {
        format!("{mib:.1} MiB")
    }
}
