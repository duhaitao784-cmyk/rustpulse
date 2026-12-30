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
    let border = if focused {
        Stroke::new(1.0, t.accent)
    } else {
        t.border()
    };
    ui.painter()
        .rect(rect, 9, t.panel, border, StrokeKind::Inside);
    icon(
        ui.painter(),
        rect.left_center() + vec2(20.0, 0.0),
        icons::MAGNIFYING_GLASS,
        18.0,
        t.muted,
    );
    let edit = Rect::from_min_max(rect.min + vec2(36.0, 0.0), rect.max - vec2(32.0, 0.0));
    ui.place(
        edit,
        TextEdit::singleline(query)
            .id(id)
            .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(0, 9)))
            .font(FontId::proportional(14.0))
            .text_color(t.fg)
            .min_size(edit.size())
            .desired_width(edit.width())
            .char_limit(128),
    );
    if query.is_empty() {
        ui.painter().text(
            edit.left_center() + vec2(2.0, 0.0),
            Align2::LEFT_CENTER,
            hint,
            FontId::proportional(14.0),
            t.muted,
        );
    }
    if query.is_empty() && !focused && rect.width() > 250.0 {
        ui.painter().text(
            rect.right_center() - vec2(12.0, 0.0),
            Align2::RIGHT_CENTER,
            "Ctrl+F",
            FontId::monospace(11.0),
            t.muted,
        );
    } else if !query.is_empty() {
        let clear = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(28.0, 28.0));
        icon(ui.painter(), clear.center(), icons::X, 16.0, t.muted);
        if action(ui, clear, ("clear", id))
            .on_hover_text("清空搜索")
            .clicked()
        {
            query.clear();
            ui.memory_mut(|m| m.request_focus(id));
        }
    }
    *query != previous
}
