mod appearance;
pub(crate) use appearance::warning as appearance_warning;

use super::{
    VERSION,
    brand::Symbol,
    components::{action, heading_layout, icon, keycap},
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
    collapsed: &mut bool,
    t: Theme,
    unread: u64,
) -> (bool, Option<egui::ThemePreference>) {
    let toggle = can_toggle(ui.available_width());
    let compact = !toggle || *collapsed;
    let footer = !compact && ui.available_height() >= 500.0;
    let width = if compact { 60.0 } else { 216.0 };
    // 小窗口先预留通栏底部空间，外观开关与运行状态共用一行。
    let mut preference = None;
    let mut about = !footer
        && super::status_bar(ui, t, width, |ui, side| {
            let inset = if compact { 10.0 } else { 12.0 };
            preference = appearance::show(ui, t, side.shrink2(vec2(inset, 2.0)), compact);
        });
    let content = ui.available_size() - vec2(width, 0.0);
    let margin = super::content_margin(content);
    let (heading, _) = heading_layout(content.x - margin.sum().x);
    egui::Panel::left("sidebar")
        .exact_size(width)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(t.bg))
        .show(ui, |ui| {
            let area = ui.max_rect();
            let header_y = area.top() + margin.topf() + heading / 2.0;
            header(ui, t, toggle, collapsed, header_y);
            let switch_y = area.bottom() - 108.0;
            let last = if footer {
                switch_y - 54.0
            } else {
                area.bottom() - 38.0
            };
            navigation(ui, t, page, unread, compact, header_y, last);
            if footer {
                let switch = Rect::from_center_size(
                    pos2(area.center().x, switch_y),
                    vec2(area.width() - 24.0, 36.0),
                );
                preference = appearance::show(ui, t, switch, false);
                about = identity(ui, t, area);
            }
        });
    (about, preference)
}

fn header(ui: &Ui, t: Theme, toggle: bool, collapsed: &mut bool, top: f32) {
    let area = ui.max_rect();
    let p = ui.painter();
    let compact = !toggle || *collapsed;
    let short = area.height() < 500.0;
    if !compact {
        Symbol::Logo.draw(p, pos2(area.left() + 36.0, top), 32.0, t);
        p.text(
            pos2(area.left() + 61.0, top - 0.5),
            Align2::LEFT_CENTER,
            "RustPulse",
            strong(21.0),
            t.symbol,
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
            ui.ctx().request_discard("按新的侧栏宽度重新布局");
        }
    }
}

pub(crate) fn page_id(page: Page) -> egui::Id {
    egui::Id::unique(("sidebar-page", page))
}

fn navigation(ui: &Ui, t: Theme, page: &mut Page, unread: u64, compact: bool, top: f32, last: f32) {
    let area = ui.max_rect();
    let p = ui.painter();
    let grouped = !compact && area.height() >= 590.0;
    let first = top + if grouped { 78.0 } else { 56.0 };
    let split = if grouped { 45.0 } else { 0.0 };
    let show_keys = ui.input(|i| i.modifiers.ctrl);
    // 最小窗口也给每个入口和主题按钮留下独立点击区。
    let step = ((last - first - split) / (Page::ALL.len() - 1) as f32).clamp(29.0, 43.0);
    for (index, item) in Page::ALL.into_iter().enumerate() {
        let y = first + index as f32 * step + if index >= 4 { split } else { 0.0 };
        if grouped && matches!(index, 0 | 4) {
            let title = p.text(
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
            p.hline(
                title.right() + 12.0..=area.right() - 23.0,
                title.center().y,
                t.border(),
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
        if selected {
            p.rect_filled(rect, 10, t.nav);
            let marker =
                Rect::from_center_size(rect.left_center() + vec2(2.0, 0.0), vec2(3.0, 18.0));
            p.rect_filled(marker, 2, t.symbol);
        } else if hover {
            p.rect_filled(rect, 10, t.selected);
        }
        if response.has_focus() {
            p.rect_stroke(
                rect.expand(1.0),
                10,
                egui::Stroke::new(1.5, t.brand),
                StrokeKind::Outside,
            );
        }
        let color = if selected {
            t.symbol
        } else if hover {
            t.fg
        } else {
            t.secondary
        };
        let at = if compact {
            rect.center()
        } else {
            rect.left_center() + vec2(21.0, 0.0)
        };
        Symbol::Page(item).paint(
            p,
            at,
            20.0,
            color,
            if selected || hover { t.brand } else { color },
        );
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
        if unread_alerts && (compact || !show_keys) {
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
                    if selected {
                        t.panel
                    } else {
                        t.accent.gamma_multiply(0.12)
                    },
                );
                p.text(badge, Align2::CENTER_CENTER, count, strong(12.0), t.accent);
            }
        } else if !compact && (selected || hover || show_keys) {
            let key =
                Rect::from_center_size(rect.right_center() - vec2(34.0, 0.0), vec2(48.0, 21.0));
            keycap(p, key, &shortcut, t, selected);
        }
        if response
            .on_hover_text(format!("{label}  {shortcut}"))
            .clicked()
            && !selected
        {
            *page = item;
            // 当前帧可能已绘制上一个页面的选中标记。
            ui.ctx().request_discard("同步导航选中状态和页面");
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
    p.hline(
        area.left() + 18.0..=area.right() - 18.0,
        area.bottom() - 74.0,
        t.divider(),
    );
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
