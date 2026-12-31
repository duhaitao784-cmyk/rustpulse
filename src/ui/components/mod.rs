mod metrics;
mod overview;
mod search;
pub use metrics::{Resource, chart, metric_cards};
pub use overview::Overview;
pub use search::search_box;

use super::{
    brand::Symbol,
    pages::Page,
    theme::{Theme, serif, strong},
};
use egui::{
    Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, StrokeKind, Ui, vec2,
};

pub fn row(ui: &mut Ui, height: f32) -> Rect {
    ui.allocate_space(vec2(ui.available_width(), height)).1
}

pub fn panel(p: &Painter, rect: Rect, theme: Theme) {
    let fill = if p.ctx().theme() == egui::Theme::Dark {
        // 大面积的表格与图表沿用纯黑背景，只用细边框划分区域。
        theme.bg
    } else {
        let shadow = egui::epaint::Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(10),
        };
        p.add(shadow.as_shape(rect, 12));
        theme.panel
    };
    p.rect(rect, 12, fill, theme.border(), StrokeKind::Inside);
}

pub fn keycap(p: &Painter, rect: Rect, label: &str, t: Theme, active: bool) {
    let (fill, line, ink) = if active {
        (
            t.symbol.gamma_multiply(0.04),
            t.symbol.gamma_multiply(0.16),
            t.symbol,
        )
    } else {
        (t.surface, t.line, t.muted)
    };
    p.rect(
        rect,
        5,
        fill,
        egui::Stroke::new(1.0, line),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(11.0),
        ink,
    );
}

pub fn table_head(p: &Painter, rect: Rect, t: Theme) {
    let rounding = egui::CornerRadius {
        nw: 11,
        ne: 11,
        ..Default::default()
    };
    p.rect_filled(rect, rounding, t.surface);
    p.hline(rect.x_range(), rect.bottom() - 0.5, t.divider());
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

pub fn icon_tile(p: &Painter, at: Pos2, glyph: &str, side: f32, color: Color32) {
    let rect = Rect::from_center_size(at, vec2(side, side));
    p.rect_filled(rect, side * 0.29, color.gamma_multiply(0.11));
    icon(p, at, glyph, (side * 0.64).clamp(18.0, 21.0), color);
}

pub fn action(ui: &Ui, rect: Rect, id: impl egui::AsIdSalt) -> Response {
    ui.interact(rect, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn modal(ctx: &egui::Context, t: Theme, name: &str, margin: i8) -> egui::Modal {
    let style = ctx.global_style();
    egui::Modal::new(egui::Id::unique(name))
        .frame(
            egui::Frame::popup(&style)
                .inner_margin(margin)
                .corner_radius(16)
                .fill(t.panel)
                .stroke(t.border()),
        )
        .backdrop_color(Color32::from_black_alpha(if style.visuals.dark_mode {
            132
        } else {
            68
        }))
}

/// 标题后的状态提示。实时、定格等可操作状态使用相同的点击区域。
pub fn status_chip(
    p: &Painter,
    title: Rect,
    label: &str,
    glyph: Option<&str>,
    color: Color32,
) -> Rect {
    let font = FontId::proportional(13.0);
    let width = p
        .layout_no_wrap(label.to_owned(), font.clone(), color)
        .size()
        .x
        + 38.0;
    let rect = Rect::from_center_size(
        title.right_center() + vec2(12.0 + width * 0.5, 1.0),
        vec2(width, 27.0),
    );
    p.rect_filled(rect, 14, color.gamma_multiply(0.10));
    let center = rect.left_center() + vec2(15.0, 0.0);
    if let Some(glyph) = glyph {
        icon(p, center, glyph, 15.0, color);
    } else {
        p.circle_filled(center, 3.0, color);
    }
    p.text(
        rect.center() + vec2(8.0, 0.0),
        Align2::CENTER_CENTER,
        label,
        font,
        color,
    );
    rect
}

pub fn header_button(
    ui: &Ui,
    t: Theme,
    bar: Rect,
    id: impl egui::AsIdSalt,
    glyph: &str,
    label: &str,
    color: Option<Color32>,
) -> Response {
    let rect = Rect::from_center_size(bar.right_center() - vec2(58.0, 0.0), vec2(116.0, 35.0));
    let response = if color.is_some() {
        action(ui, rect, id)
    } else {
        ui.interact(rect, ui.make_persistent_id(id), Sense::hover())
    };
    let hover = color.is_some() && (response.hovered() || response.has_focus());
    let p = ui.painter();
    let ink = if hover {
        t.accent
    } else {
        color.unwrap_or(t.muted)
    };
    let stroke = if hover {
        egui::Stroke::new(1.0, t.brand)
    } else {
        t.border()
    };
    p.rect(
        rect,
        9,
        if hover { t.surface } else { t.panel },
        stroke,
        StrokeKind::Inside,
    );
    let text = p.text(
        rect.center() + vec2(12.0, 0.0),
        Align2::CENTER_CENTER,
        label,
        strong(13.5),
        ink,
    );
    icon(p, text.left_center() - vec2(15.0, 0.0), glyph, 18.0, ink);
    response
}

pub fn segment(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    id: impl egui::AsIdSalt,
    label: &str,
    selected: Option<Color32>,
) -> Response {
    let response = action(ui, rect, id);
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            ui.is_enabled(),
            selected.is_some(),
            label,
        )
    });
    let p = ui.painter();
    let color = if let Some(color) = selected {
        p.rect(rect, 7, t.panel, t.border(), StrokeKind::Inside);
        color
    } else if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 7, t.surface);
        t.fg
    } else {
        t.secondary
    };
    let font = if selected.is_some() {
        strong(13.5)
    } else {
        FontId::proportional(13.5)
    };
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    if response.has_focus() {
        p.rect_stroke(
            rect,
            7,
            egui::Stroke::new(1.5, t.accent),
            StrokeKind::Inside,
        );
    }
    response
}

pub fn page_title(ui: &mut Ui, page: Page, theme: Theme) -> (Rect, Rect) {
    let label = if page == Page::Daily {
        "资源排行榜"
    } else {
        page.title()
    };
    heading(ui, label, Symbol::Page(page), theme)
}

pub(super) fn heading_layout(width: f32) -> (f32, bool) {
    if width < 550.0 {
        (40.0, true)
    } else {
        (44.0, false)
    }
}

pub fn heading(ui: &mut Ui, title: &str, symbol: Symbol, theme: Theme) -> (Rect, Rect) {
    let (height, narrow) = heading_layout(ui.available_width());
    let rect = row(ui, height);
    let mut start = rect.left_center();
    if !narrow {
        symbol.draw(ui.painter(), start + vec2(16.0, 0.0), 32.0, theme);
        start.x += 44.0;
    }
    let title_rect = ui.painter().text(
        start,
        Align2::LEFT_CENTER,
        title,
        serif(if narrow { 23.0 } else { 28.0 }),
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
