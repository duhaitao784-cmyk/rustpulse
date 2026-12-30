use super::{Category, NetworkPage, list::Scope};
use crate::ui::{
    components::{Overview, search_box, segment},
    theme::Theme,
};
use egui::{Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

impl NetworkPage {
    pub(super) fn categories(&mut self, ui: &mut Ui, t: Theme, small: bool) {
        let height = if small {
            32.0
        } else if ui.available_width() < 700.0 {
            64.0
        } else {
            82.0
        };
        let strip = Overview::new(ui, t, Category::ALL.len(), 1, height);
        let p = ui.painter();
        for (i, category) in Category::ALL.into_iter().enumerate() {
            let (label, glyph, color) = match category {
                Category::All => ("全部记录", icons::STACK, t.accent),
                Category::Listeners => ("TCP 监听", icons::BROADCAST, t.blue),
                Category::Established => ("TCP 已建立", icons::ARROWS_LEFT_RIGHT, t.green),
                Category::OtherTcp => ("其他 TCP", icons::CLOCK_COUNTDOWN, t.amber),
                Category::Udp => ("UDP 绑定", icons::PLUGS_CONNECTED, t.purple),
            };
            let active = self.list.category == category;
            let click = strip.item(
                ui,
                i,
                ("network-category", category),
                active.then_some(color),
            );
            let count = if self.list.failures.len() == 4 {
                "—".to_owned()
            } else {
                self.list.counts[i].to_string()
            };
            let hint = format!("本机{label} · {count} 条，点击筛选");
            strip.count(p, click.rect, label, count, glyph, color);
            if click.on_hover_text(hint).clicked() {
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
        let short = narrow && bar.height() < 80.0;
        let tabs = Rect::from_min_size(
            bar.min,
            vec2(
                width,
                if short {
                    32.0
                } else if narrow {
                    34.0
                } else {
                    38.0
                },
            ),
        );
        let field = if narrow {
            Rect::from_min_max(
                bar.min + vec2(0.0, if short { 36.0 } else { 42.0 }),
                bar.max,
            )
        } else {
            Rect::from_min_max(tabs.right_top() + vec2(16.0, 0.0), bar.max)
        };
        let p = ui.painter();
        let id = ui.make_persistent_id("network-query");
        p.rect_filled(tabs, 9, t.rail);
        let item_width = (width - 6.0) / Scope::ALL.len() as f32;
        for (i, scope) in Scope::ALL.into_iter().enumerate() {
            let center = pos2(
                tabs.left() + 3.0 + item_width * (i as f32 + 0.5),
                tabs.center().y,
            );
            let item = Rect::from_center_size(center, vec2(item_width, tabs.height() - 6.0));
            let active = self.list.scope == scope;
            let click = segment(
                ui,
                t,
                item,
                ("network-scope", scope),
                scope.label(),
                active.then_some(t.accent),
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
