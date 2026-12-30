mod metrics;
mod search;
pub use metrics::{Resource, chart, metric_cards};
pub use search::search_box;

use super::theme::{Theme, strong};
use egui::{
    Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, StrokeKind, Ui, vec2,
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
