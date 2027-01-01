use super::*;
use crate::model::alerts::quiet::Category;

impl Analysis {
    pub(super) fn breakdown(
        &self,
        ui: &Ui,
        t: Theme,
        area: Rect,
        compact: bool,
    ) -> Option<Selection> {
        let p = ui.painter();
        let width = area.width() / 4.0;
        let detail = compact && area.height() >= 80.0;
        let total = self.data.counts.total();
        for (i, kind) in Category::ALL.into_iter().enumerate() {
            let count = self.data.categories[kind as usize];
            let (color, tip) = match kind {
                Category::Normal => (
                    t.green,
                    "正常进入通知流程，实际系统横幅还取决于窗口状态及系统设置。",
                ),
                Category::Manual => (t.purple, "应用规则已静音，含旧版的静音记录。"),
                Category::Temporary => (t.blue, "限时静音或静音至本次退出。"),
                Category::Cooldown => (t.amber, "同名应用、同一范围的该项资源在冷却期内再次触发。"),
            };
            let cell = Rect::from_min_size(
                area.min + vec2(i as f32 * width, 0.0),
                vec2(width, area.height()),
            );
            let id = ("alert-category", i);
            let hit = if count > 0 {
                action(ui, cell, id)
            } else {
                ui.interact(cell, ui.make_persistent_id(id), egui::Sense::hover())
            }
            .on_hover_text(format!(
                "{}  ·  {count} 次\n{tip}{}",
                kind.label(),
                if count > 0 {
                    "\n点击查看该类记录"
                } else {
                    ""
                }
            ));
            if count > 0 && (hit.hovered() || hit.has_focus()) {
                p.rect_filled(cell.shrink(3.0), 7, color.gamma_multiply(0.09));
            }
            let small = width < 148.0;
            let size = if small { 11.5 } else { 13.0 };
            let value = if detail {
                kind.label().to_string()
            } else {
                format!("{}  {count}", kind.label())
            };
            let fg = if count == 0 { t.muted } else { t.secondary };
            let label = p.layout_no_wrap(value, strong(size), fg);
            let at = cell.center() - vec2(0.0, if detail { 17.0 } else { 1.0 });
            let left = at.x - label.size().x / 2.0;
            let dot = if small { 3.5 } else { 4.0 };
            p.circle_filled(
                pos2(left - 6.0, at.y),
                dot,
                if count > 0 { color } else { t.line },
            );
            p.galley(pos2(left + 5.0, at.y - label.size().y / 2.0), label, fg);
            if detail {
                p.text(
                    cell.center() + vec2(0.0, 10.0),
                    Align2::CENTER_CENTER,
                    format!("{count} 次"),
                    strong(17.0),
                    fg,
                );
            }
            let w = width * if small { 0.85 } else { 0.73 };
            let line = Rect::from_center_size(
                pos2(
                    cell.center().x,
                    if detail {
                        cell.center().y + 30.0
                    } else {
                        cell.bottom() - 3.0
                    },
                ),
                vec2(w, 3.0),
            );
            p.rect_filled(line, 2, t.rail);
            if count > 0 {
                p.rect_filled(
                    Rect::from_min_size(
                        line.min,
                        vec2((w * count as f32 / total as f32).max(2.0), 3.0),
                    ),
                    2,
                    color,
                );
                if hit.clicked() {
                    return Some(Selection::Records(Focus::Category(kind)));
                }
            }
        }
        None
    }
}
