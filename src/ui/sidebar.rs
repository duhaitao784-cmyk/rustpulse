use super::{
    VERSION,
    brand::Symbol,
    components::{action, icon},
    pages::Page,
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Frame, Rect, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub fn can_toggle(width: f32) -> bool {
    width >= 860.0
}

pub fn show(
    ui: &mut Ui,
    page: &mut Page,
    dark: &mut bool,
    collapsed: &mut bool,
    t: Theme,
    unread: u64,
) -> bool {
    let toggle = can_toggle(ui.available_width());
    let compact = !toggle || *collapsed;
    let footer = !compact && ui.available_height() >= 500.0;
    let about = egui::Panel::left("sidebar")
        .exact_size(if compact { 60.0 } else { 216.0 })
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(t.rail))
        .show(ui, |ui| {
            let area = ui.max_rect();
            ui.painter()
                .vline(area.right() - 0.5, area.y_range(), t.border());
            header(ui, t, toggle, collapsed);

            let switch_y = area.bottom() - if footer { 108.0 } else { 34.0 };
            navigation(ui, t, page, unread, compact, switch_y);
            let switch = Rect::from_center_size(
                pos2(area.center().x, switch_y),
                vec2(if compact { 38.0 } else { area.width() - 36.0 }, 36.0),
            );
            appearance(ui, t, switch, dark, compact);
            footer && identity(ui, t, area)
        })
        .inner;
    if footer {
        about
    } else {
        super::status_bar(ui, t)
    }
}

fn header(ui: &Ui, t: Theme, toggle: bool, collapsed: &mut bool) {
    let area = ui.max_rect();
    let p = ui.painter();
    let compact = !toggle || *collapsed;
    let short = area.height() < 500.0;
    let top = area.top() + if short { 28.0 } else { 43.0 };
    if !compact {
        Symbol::Logo.draw(p, pos2(area.left() + 36.0, top), 32.0, t);
        p.text(
            pos2(area.left() + 61.0, top - 0.5),
            Align2::LEFT_CENTER,
            "RustPulse",
            strong(21.0),
            t.fg,
        );
    }
    let center = pos2(
        if compact {
            area.center().x
        } else {
            area.right() - 32.0
        },
        top,
    );
    let target = Rect::from_center_size(center, vec2(34.0, 34.0));
    let button = toggle.then(|| action(ui, target, "fold-sidebar"));
    let hover = button
        .as_ref()
        .is_some_and(|r| r.hovered() || r.has_focus());
    if compact && !hover {
        Symbol::Logo.draw(p, center, if short { 26.0 } else { 30.0 }, t);
    } else {
        if hover {
            p.rect_filled(target, 8, t.selected);
        }
        icon(
            p,
            center,
            icons::SIDEBAR_SIMPLE,
            21.0,
            if hover { t.fg } else { t.muted },
        );
    }
    if let Some(response) = button {
        let tip = if compact {
            "展开侧栏"
        } else {
            "收起侧栏"
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        if response.on_hover_text(format!("{tip}  Ctrl+B")).clicked() {
            *collapsed = !*collapsed;
        }
    }
}

pub(crate) fn page_id(page: Page) -> egui::Id {
    egui::Id::unique(("sidebar-page", page))
}

fn navigation(ui: &Ui, t: Theme, page: &mut Page, unread: u64, compact: bool, switch_y: f32) {
    let area = ui.max_rect();
    let p = ui.painter();
    let short = area.height() < 500.0;
    let grouped = !compact && area.height() >= 590.0;
    let first = area.top()
        + if grouped {
            124.0
        } else if short {
            66.0
        } else {
            93.0
        };
    let split = if grouped { 45.0 } else { 0.0 };
    // 最小窗口也给每个入口和主题按钮留下独立点击区。
    let step = ((switch_y - first - split - 54.0) / (Page::ALL.len() - 1) as f32).clamp(29.0, 43.0);
    for (index, item) in Page::ALL.into_iter().enumerate() {
        let y = first + index as f32 * step + if index >= 4 { split } else { 0.0 };
        if grouped && matches!(index, 0 | 4) {
            p.text(
                pos2(area.left() + 23.0, y - 35.0),
                Align2::LEFT_CENTER,
                if index == 0 {
                    "系统监控"
                } else {
                    "记录与分析"
                },
                FontId::proportional(12.5),
                t.muted,
            );
        }
        let width = if compact { 40.0 } else { area.width() - 24.0 };
        let rect = Rect::from_center_size(pos2(area.center().x, y), vec2(width, step - 4.0));
        let selected = *page == item;
        let unread_alerts = item == Page::Alerts && unread > 0;
        let unread_label = unread_alerts.then(|| format!("{} · {unread} 条未读", item.title()));
        let label = unread_label.as_deref().unwrap_or(item.title());
        let response = ui
            .interact(rect, page_id(item), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
        });
        let hover = response.hovered() || response.has_focus();
        if selected || hover {
            p.rect_filled(
                rect,
                9,
                if selected {
                    t.selected
                } else {
                    t.line.gamma_multiply(0.56)
                },
            );
        }
        let color = if selected || hover { t.fg } else { t.secondary };
        let at = if compact {
            rect.center()
        } else {
            rect.left_center() + vec2(21.0, 0.0)
        };
        if selected || hover {
            Symbol::Page(item).draw(p, at, 20.0, t);
        } else {
            Symbol::Page(item).paint(p, at, 20.0, color, color);
        }
        if !compact {
            p.text(
                at + vec2(22.0, 0.0),
                Align2::LEFT_CENTER,
                item.title(),
                if selected {
                    strong(14.5)
                } else {
                    FontId::proportional(14.5)
                },
                color,
            );
        }
        let shortcut = format!("Ctrl+{}", index + 1);
        if unread_alerts {
            if compact {
                // 未读状态覆盖铃铛右上角的方形采样点，紧凑侧栏中只显示一个标记。
                p.circle_filled(at + vec2(6.25, -6.25), 4.25, t.brand);
            } else {
                let badge = rect.right_center() - vec2(25.0, 0.0);
                let count = if unread > 99 {
                    "99+".to_owned()
                } else {
                    unread.to_string()
                };
                p.rect_filled(
                    Rect::from_center_size(badge, vec2(31.0, 21.0)),
                    10,
                    t.accent.gamma_multiply(0.14),
                );
                p.text(badge, Align2::CENTER_CENTER, count, strong(12.0), t.accent);
            }
        } else if !compact {
            p.text(
                rect.right_center() - vec2(13.0, 0.0),
                Align2::RIGHT_CENTER,
                &shortcut,
                FontId::monospace(11.0),
                t.muted,
            );
        }
        if response
            .on_hover_text(format!("{label}  {shortcut}"))
            .clicked()
        {
            *page = item;
        }
    }
}

fn appearance(ui: &Ui, t: Theme, rect: Rect, dark: &mut bool, compact: bool) {
    let p = ui.painter();
    if compact {
        let click = action(ui, rect, "switch");
        if click.hovered() || click.has_focus() {
            p.rect_filled(rect, 8, t.selected);
        }
        let (glyph, label) = if *dark {
            (icons::SUN, "切换到浅色")
        } else {
            (icons::MOON, "切换到深色")
        };
        icon(p, rect.center(), glyph, 20.0, t.secondary);
        if click.on_hover_text(label).clicked() {
            *dark = !*dark;
        }
        return;
    }
    p.rect_filled(rect, 10, t.selected);
    for (is_dark, label, glyph) in [(false, "浅色", icons::SUN), (true, "深色", icons::MOON)] {
        let at = rect.center() + vec2(rect.width() * if is_dark { 0.25 } else { -0.25 }, 0.0);
        let button = Rect::from_center_size(at, vec2(rect.width() / 2.0 - 6.0, 30.0));
        let response = action(ui, button, label);
        let active = *dark == is_dark;
        if active {
            p.rect_filled(button, 7, t.panel);
        }
        let color = if active || response.hovered() || response.has_focus() {
            t.fg
        } else {
            t.muted
        };
        icon(p, at - vec2(19.0, 0.0), glyph, 17.0, color);
        p.text(
            at + vec2(9.0, 0.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            color,
        );
        if response.clicked() {
            *dark = is_dark;
        }
    }
}

fn identity(ui: &Ui, t: Theme, area: Rect) -> bool {
    let p = ui.painter();
    let rect = Rect::from_center_size(
        area.center_bottom() - vec2(0.0, 39.0),
        vec2(area.width() - 20.0, 58.0),
    );
    let response = action(ui, rect, "about-button");
    p.hline(area.x_range(), area.bottom() - 74.0, t.border());
    if response.hovered() || response.has_focus() {
        p.rect(rect, 10, t.selected, t.border(), StrokeKind::Inside);
    }
    let at = rect.left_center() + vec2(13.0, -11.0);
    icon(
        p,
        rect.right_center() - vec2(48.0, 11.0),
        icons::INFO,
        15.0,
        t.secondary,
    );
    p.circle_filled(at + vec2(4.0, 0.0), 3.3, t.green);
    p.text(
        at + vec2(14.0, 0.0),
        Align2::LEFT_CENTER,
        "运行中",
        strong(13.0),
        t.fg,
    );
    p.text(
        rect.right_center() - vec2(13.0, 11.0),
        Align2::RIGHT_CENTER,
        "关于",
        FontId::proportional(12.5),
        t.secondary,
    );
    p.text(
        at + vec2(0.0, 23.0),
        Align2::LEFT_CENTER,
        format!("{VERSION} · PID {}", std::process::id()),
        FontId::monospace(11.0),
        t.muted,
    );
    response.on_hover_text("关于 RustPulse").clicked()
}
