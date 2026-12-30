use super::{action, icon};
use crate::ui::theme::Theme;
use egui::{Align2, FontId, Frame, Id, Key, Rect, Stroke, StrokeKind, TextEdit, Ui, vec2};
use egui_phosphor::regular as icons;

/// 进程与端口搜索共用清空、焦点和快捷键行为。
pub fn search_box(
    ui: &mut Ui,
    rect: Rect,
    t: Theme,
    query: &mut String,
    id: Id,
    hint: &str,
    shortcuts: bool,
) -> bool {
    let previous = query.clone();
    if shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::F)) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if shortcuts
        && !query.is_empty()
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
    {
        query.clear();
        ui.memory_mut(|m| m.surrender_focus(id));
    }
    let focused = ui.memory(|m| m.has_focus(id));
    let p = ui.painter();
    let border = if focused {
        Stroke::new(1.25, t.brand)
    } else {
        t.border()
    };
    if focused {
        p.rect_stroke(
            rect.expand(2.0),
            13,
            Stroke::new(2.0, t.brand.gamma_multiply(0.12)),
            StrokeKind::Inside,
        );
    } else {
        p.rect_filled(
            rect.translate(vec2(0.0, 1.5)),
            11,
            t.fg.gamma_multiply(0.045),
        );
    }
    p.rect(rect, 11, t.panel, border, StrokeKind::Inside);
    icon(
        p,
        rect.left_center() + vec2(20.0, 0.0),
        icons::MAGNIFYING_GLASS,
        18.0,
        if focused { t.accent } else { t.muted },
    );
    let font = FontId::proportional(14.0);
    let show_key = shortcuts
        && !focused
        && query.is_empty()
        && rect.width()
            > p.layout_no_wrap(hint.to_owned(), font.clone(), t.muted)
                .size()
                .x
                + 111.0;
    let mut edit = rect;
    if !query.is_empty() {
        edit.max.x -= 34.0;
    }
    let margin = egui::Margin {
        left: 37,
        right: if show_key { 66 } else { 6 },
        top: 0,
        bottom: 0,
    };
    ui.place(
        edit,
        TextEdit::singleline(query)
            .id(id)
            .frame(Frame::NONE.inner_margin(margin))
            .hint_text(egui::RichText::new(hint).font(font.clone()))
            .font(font)
            .align(Align2::LEFT_CENTER)
            .text_color(t.fg)
            .min_size(edit.size())
            .desired_width(edit.width())
            .char_limit(128),
    );
    let p = ui.painter();
    if show_key {
        let key = Rect::from_center_size(rect.right_center() - vec2(34.0, 0.0), vec2(48.0, 21.0));
        p.rect(key, 5, t.surface, t.border(), StrokeKind::Inside);
        p.text(
            key.center(),
            Align2::CENTER_CENTER,
            "Ctrl+F",
            FontId::monospace(11.0),
            t.muted,
        );
    } else if !query.is_empty() {
        let clear = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(28.0, 28.0));
        let response = action(ui, clear, ("clear", id));
        if response.hovered() || response.has_focus() {
            p.circle_filled(clear.center(), 11.0, t.selected);
        }
        icon(p, clear.center(), icons::X, 15.0, t.secondary);
        if response.on_hover_text("清空搜索  Esc").clicked() {
            query.clear();
            ui.memory_mut(|m| m.request_focus(id));
        }
    }
    *query != previous
}
