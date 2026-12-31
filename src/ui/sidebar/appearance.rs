use crate::ui::{
    components::{action, icon, row},
    theme::Theme,
};
use egui::{
    Align2, FontId, Frame, Key, Modifiers, Popup, Rect, Response, ThemePreference, Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant};

pub(crate) fn warning(ctx: &egui::Context, t: Theme, message: &str, since: Instant) -> bool {
    let Some(remaining) = Duration::from_secs(5).checked_sub(since.elapsed()) else {
        return false;
    };
    ctx.request_repaint_after(remaining);
    egui::Area::new(egui::Id::unique("appearance-warning"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .anchor(Align2::LEFT_BOTTOM, vec2(16.0, -48.0))
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .inner_margin(12)
                .fill(t.panel)
                .stroke(t.border())
                .show(ui, |ui| {
                    ui.colored_label(t.amber, message);
                });
        });
    true
}

const MODES: [ThemePreference; 3] = [
    ThemePreference::Light,
    ThemePreference::Dark,
    ThemePreference::System,
];

fn description(mode: ThemePreference) -> (&'static str, &'static str) {
    match mode {
        ThemePreference::Light => ("浅色", icons::SUN),
        ThemePreference::Dark => ("深色", icons::MOON),
        ThemePreference::System => ("跟随系统", icons::MONITOR),
    }
}

pub(super) fn show(ui: &Ui, t: Theme, rect: Rect, compact: bool) -> Option<ThemePreference> {
    let current = ui.ctx().options(|o| o.theme_preference);
    let mut selected = current;
    if compact {
        menu(ui, t, rect, &mut selected);
    } else {
        segments(ui, t, rect, &mut selected);
    }
    // 即使两种选择当前都显示深色，也需要保存新的模式。
    (selected != current).then_some(selected)
}

fn segments(ui: &Ui, t: Theme, rect: Rect, selected: &mut ThemePreference) {
    let p = ui.painter();
    p.rect_filled(rect, 10, t.rail);
    let inner = rect.shrink(3.0);
    // 按实际字宽分配三个按钮，给每个图标和左右留白分配相同的空间。
    let choices = MODES.map(|mode| {
        let (label, glyph) = description(mode);
        let text = p.layout_no_wrap(label.to_owned(), FontId::proportional(12.5), t.fg);
        (mode, label, glyph, text)
    });
    let text_width: f32 = choices.iter().map(|(_, _, _, text)| text.size().x).sum();
    let gap = 2.0;
    let padding = (inner.width() - text_width - 2.0 * gap) / 3.0;
    let mut x = inner.left();
    for (mode, label, glyph, text) in choices {
        let size = text.size();
        let button =
            Rect::from_min_size(pos2(x, inner.top()), vec2(size.x + padding, inner.height()));
        x = button.right() + gap;
        let active = mode == *selected;
        let response = option(ui, button, label, active);
        if active {
            p.rect(button, 7, t.panel, t.border(), egui::StrokeKind::Inside);
        }
        let ink = if active || response.hovered() || response.has_focus() {
            t.fg
        } else {
            t.muted
        };
        icon(
            p,
            button.center() - vec2((size.x + 3.0) / 2.0, 0.0),
            glyph,
            15.0,
            ink,
        );
        p.galley_with_override_text_color(button.center() + vec2(9.0, 0.0) - size * 0.5, text, ink);
        if response.clicked() {
            *selected = mode;
        }
    }
}

fn option(ui: &Ui, rect: Rect, label: &str, active: bool) -> Response {
    let response = action(ui, rect, label);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, label)
    });
    response
}

fn menu(ui: &Ui, t: Theme, rect: Rect, selected: &mut ThemePreference) {
    let (label, glyph) = description(*selected);
    let button = action(ui, rect, "appearance");
    button.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("外观 · {label}"),
        )
    });
    let popup = Popup::menu(&button)
        .accessible_name("外观")
        .align(egui::emath::RectAlign::RIGHT_END)
        .gap(8.0)
        .width(148.0)
        .frame(
            Frame::popup(ui.style())
                .inner_margin(5)
                .corner_radius(12)
                .fill(t.panel)
                .stroke(t.border()),
        );
    let p = ui.painter();
    if button.hovered() || button.has_focus() || popup.is_open() {
        p.rect_filled(rect, 8, t.selected);
    }
    icon(p, rect.center() - vec2(4.0, 0.0), glyph, 19.0, t.secondary);
    icon(
        p,
        rect.center() + vec2(11.0, 0.0),
        icons::CARET_UP_DOWN,
        13.0,
        t.muted,
    );
    if !popup.is_open() {
        button.on_hover_text(format!("切换外观 · {label}"));
    }
    let shown = popup.show(|ui| {
        ui.set_width(136.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        for mode in MODES {
            let (label, glyph) = description(mode);
            let item = row(ui, 35.0);
            let active = *selected == mode;
            let response = option(ui, item, label, active);
            let p = ui.painter();
            if response.hovered() || response.has_focus() {
                p.rect_filled(item, 7, t.surface);
            }
            let ink = if active { t.accent } else { t.fg };
            icon(p, item.left_center() + vec2(18.0, 0.0), glyph, 17.0, ink);
            p.text(
                item.left_center() + vec2(35.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.0),
                ink,
            );
            if active {
                icon(
                    p,
                    item.right_center() - vec2(16.0, 0.0),
                    icons::CHECK,
                    16.0,
                    ink,
                );
            }
            if response.clicked() {
                *selected = mode;
                ui.close();
            }
        }
    });
    if shown.is_some() {
        // Esc 只关闭外观菜单，避免同时清空当前页面的搜索条件。
        ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    }
}
