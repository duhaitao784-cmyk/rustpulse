use super::{Category, NetworkPage, icon, list::Scope, panel, row};
use crate::ui::{
    components::{action, search_box},
    theme::{Theme, strong},
};
use egui::{Align2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

impl NetworkPage {
    pub(super) fn categories(&mut self, ui: &mut Ui, t: Theme, small: bool) {
        let compact = ui.available_width() < 780.0 || small;
        let gap = if compact { 6.0 } else { 12.0 };
        let height = if small {
            32.0
        } else if compact {
            68.0
        } else {
            92.0
        };
        let area = row(ui, height);
        let width = (area.width() + gap) / Category::ALL.len() as f32 - gap;
        let p = ui.painter();
        for (i, category) in Category::ALL.into_iter().enumerate() {
            let (label, glyph, color) = match category {
                Category::All => ("全部记录", icons::STACK, t.accent),
                Category::Listeners => ("TCP 监听", icons::BROADCAST, t.blue),
                Category::Established => ("TCP 已建立", icons::ARROWS_LEFT_RIGHT, t.green),
                Category::OtherTcp => ("其他 TCP", icons::CLOCK_COUNTDOWN, t.amber),
                Category::Udp => ("UDP 绑定", icons::PLUGS_CONNECTED, t.purple),
            };
            let rect = Rect::from_min_size(
                area.min + vec2(i as f32 * (width + gap), 0.0),
                vec2(width, height),
            );
            let click = action(ui, rect, ("network-category", category));
            let active = self.list.category == category;
            panel(p, rect, t);
            if active || click.hovered() || click.has_focus() {
                p.rect_stroke(
                    rect,
                    12,
                    Stroke::new(if active { 1.5 } else { 1.0 }, color),
                    StrokeKind::Inside,
                );
            }
            if small {
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    strong(13.0),
                    if active { color } else { t.secondary },
                );
            } else {
                let (anchor, at) = if compact {
                    (Align2::CENTER_CENTER, rect.center())
                } else {
                    let center = rect.left_center() + vec2(37.0, 0.0);
                    p.rect_filled(
                        Rect::from_center_size(center, vec2(42.0, 42.0)),
                        11,
                        color.gamma_multiply(0.13),
                    );
                    icon(p, center, glyph, 24.0, color);
                    (Align2::LEFT_CENTER, rect.left_center() + vec2(73.0, 0.0))
                };
                p.text(
                    at - vec2(0.0, if compact { 14.0 } else { 16.0 }),
                    anchor,
                    label,
                    strong(13.0),
                    if active { color } else { t.secondary },
                );
                let count = if self.list.failures.len() == 4 {
                    "—".to_owned()
                } else {
                    self.list.counts[i].to_string()
                };
                p.text(
                    at + vec2(0.0, 13.0),
                    anchor,
                    count,
                    strong(if compact { 21.0 } else { 27.0 }),
                    t.fg,
                );
            }
            if click
                .on_hover_text(format!(
                    "本机{label} · {} 条，点击筛选",
                    self.list.counts[i]
                ))
                .clicked()
            {
                self.list.category = if active { Category::All } else { category };
                self.filter_changed();
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn search(&mut self, ui: &mut Ui, bar: Rect, t: Theme, shortcuts: bool) {
        let narrow = bar.width() < 690.0;
        let width = if narrow {
            bar.width()
        } else {
            (bar.width() * 0.52).clamp(384.0, 454.0)
        };
        let tabs = Rect::from_min_size(bar.min, vec2(width, if narrow { 34.0 } else { 38.0 }));
        let field = if narrow {
            Rect::from_min_size(bar.min + vec2(0.0, 42.0), vec2(bar.width(), 38.0))
        } else {
            Rect::from_min_max(tabs.right_top() + vec2(16.0, 0.0), bar.max)
        };
        let p = ui.painter();
        let id = ui.make_persistent_id("network-query");
        p.rect(tabs, 9, t.panel, t.border(), StrokeKind::Inside);
        let item_width = (width - 6.0) / Scope::ALL.len() as f32;
        for (i, scope) in Scope::ALL.into_iter().enumerate() {
            let center = pos2(
                tabs.left() + 3.0 + item_width * (i as f32 + 0.5),
                tabs.center().y,
            );
            let item = Rect::from_center_size(center, vec2(item_width, tabs.height() - 6.0));
            let click = action(ui, item, ("network-scope", scope));
            let active = self.list.scope == scope;
            let color = if active {
                p.rect_filled(item, 6, t.accent.gamma_multiply(0.14));
                t.accent
            } else if click.hovered() || click.has_focus() {
                p.rect_filled(item, 6, t.surface);
                t.fg
            } else {
                t.secondary
            };
            p.text(
                center,
                Align2::CENTER_CENTER,
                scope.label(),
                strong(14.0),
                color,
            );
            if click.clicked() {
                if !active {
                    if !(self.list.scope.port() && scope.port()) {
                        self.list.query.clear();
                    }
                    self.list.scope = scope;
                    self.filter_changed();
                }
                ui.memory_mut(|m| m.request_focus(id));
                ui.ctx().request_repaint();
            }
        }
        if search_box(
            ui,
            field,
            t,
            &mut self.list.query,
            id,
            self.list.scope.hint(),
            shortcuts,
        ) {
            self.filter_changed();
            ui.ctx().request_repaint();
        }
    }
}
