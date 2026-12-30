use super::{ProcessPage, action, icon, strong};
use crate::ui::{LiveView, theme::Theme};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

impl ProcessPage {
    pub(super) fn toolbar(&mut self, ui: &Ui, bar: Rect, t: Theme, live: &LiveView) {
        let p = ui.painter();
        let compact = bar.width() < 580.0;
        let y = bar.center().y;
        let left = self.view_switch(ui, t, bar.left(), y, compact);
        let mut right = bar.right() - 2.0;
        let tree = self.list.tree_mode;
        let total = self.list.data.len();
        let count = if tree && !self.list.query.trim().is_empty() {
            format!("匹配 {} 个进程", self.list.matched)
        } else if self.list.visible.len() < total || !self.list.query.trim().is_empty() {
            format!("{} / {total} 个进程", self.list.visible.len())
        } else {
            format!("{total} 个进程")
        };
        let count = p.text(
            pos2(left + 14.0, y),
            Align2::LEFT_CENTER,
            count,
            FontId::proportional(13.0),
            t.muted,
        );
        if (!tree || !compact)
            && let Some(sample) = live.latest()
        {
            let time = p.text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                format!("采样于 {}", sample.local_time),
                FontId::proportional(13.0),
                t.muted,
            );
            icon(
                p,
                time.left_center() - vec2(12.0, 0.0),
                icons::CLOCK,
                15.0,
                t.muted,
            );
            right = time.left() - 40.0;
        }
        if tree {
            let labels = right - count.right() >= 204.0;
            right = self.fold_buttons(ui, t, right, y, labels) - 12.0;
        }
        let space = right - count.right();
        if space >= 150.0
            && let Some(row) = self.list.selected_row()
        {
            p.text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                format!("已选中 PID {}", self.list.data[row.index].key.pid),
                FontId::proportional(13.0),
                t.secondary,
            );
        } else if !tree && space >= 188.0 {
            let hint = p.text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                "右键操作  ·  双击查看详情",
                FontId::proportional(12.0),
                t.muted,
            );
            icon(
                p,
                hint.left_center() - vec2(12.0, 0.0),
                icons::MOUSE_RIGHT_CLICK,
                15.0,
                t.muted,
            );
        }
    }

    fn view_switch(&mut self, ui: &Ui, t: Theme, mut left: f32, y: f32, compact: bool) -> f32 {
        let p = ui.painter();
        let tabs = if compact { [74.0, 60.0] } else { [98.0, 84.0] };
        let switch = Rect::from_center_size(
            pos2(left + (tabs[0] + tabs[1]) * 0.5, y),
            vec2(tabs[0] + tabs[1], 30.0),
        );
        p.rect_filled(switch.expand(2.0), 9, t.rail);
        for (tree, label, glyph, width) in [
            (false, "进程列表", icons::LIST_DASHES, tabs[0]),
            (true, "进程树", icons::TREE_STRUCTURE, tabs[1]),
        ] {
            let rect = Rect::from_center_size(pos2(left + width / 2.0, y), vec2(width, 30.0));
            let click = action(ui, rect, ("process-view", tree));
            if click.clicked() && self.list.tree_mode != tree {
                self.list.tree_mode = tree;
                self.list.rebuild();
                self.reset_scroll = true;
                ui.ctx().request_repaint();
            }
            let selected = self.list.tree_mode == tree;
            let color = if selected {
                p.rect(rect, 7, t.panel, t.border(), egui::StrokeKind::Inside);
                t.fg
            } else if click.hovered() || click.has_focus() {
                p.rect_filled(rect, 6, t.surface);
                t.fg
            } else {
                t.secondary
            };
            if !compact {
                icon(
                    p,
                    pos2(left + 17.0, y),
                    glyph,
                    17.0,
                    if selected { t.accent } else { color },
                );
            }
            p.text(
                rect.center() + vec2(if compact { 0.0 } else { 11.0 }, 0.0),
                Align2::CENTER_CENTER,
                label,
                if selected {
                    strong(14.0)
                } else {
                    FontId::proportional(14.0)
                },
                color,
            );
            click.on_hover_text(if tree {
                "按父子关系展示进程，数字表示直接子进程数\n选中父进程后，按 ← 折叠，按 → 展开"
            } else {
                "将所有进程放在一起排序"
            });
            left = rect.right();
        }
        left
    }

    fn fold_buttons(&mut self, ui: &Ui, t: Theme, mut right: f32, y: f32, labels: bool) -> f32 {
        let p = ui.painter();
        let width = if labels { 88.0 } else { 32.0 };
        for (collapsed, label, glyph) in [
            (true, "全部折叠", icons::MINUS_SQUARE),
            (false, "全部展开", icons::PLUS_SQUARE),
        ] {
            let rect = Rect::from_center_size(pos2(right - width / 2.0, y), vec2(width, 30.0));
            let click = action(ui, rect, ("all-branches", collapsed)).on_hover_text(label);
            let color = if click.hovered() || click.has_focus() {
                p.rect_filled(rect, 6, t.surface);
                t.accent
            } else {
                t.secondary
            };
            icon(p, rect.left_center() + vec2(16.0, 0.0), glyph, 17.0, color);
            if labels {
                p.text(
                    rect.left_center() + vec2(29.0, 0.0),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(13.0),
                    color,
                );
            }
            if click.clicked() {
                self.list.fold_all(collapsed);
                self.reset_scroll = true;
                ui.ctx().request_repaint();
            }
            right = rect.left() - 4.0;
        }
        right
    }
}
