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
        let searching = !self.list.query.trim().is_empty();
        let count = if tree && searching {
            format!("匹配 {} 个进程", self.list.matched)
        } else if self.list.visible.len() < total || searching {
            format!("{} / {total} 个进程", self.list.visible.len())
        } else {
            format!("{total} 个进程")
        };
        // 小窗口也给汇总开关和两个折叠按钮留足空间。
        let count_left = left + if compact && tree { 8.0 } else { 14.0 };
        let count_width = right - count_left - if tree { 176.0 } else { 0.0 };
        let count = p.layout_no_wrap(count, FontId::proportional(13.0), t.muted);
        let count = if count.size().x > count_width {
            let short = if searching {
                format!("匹配 {}", self.list.matched)
            } else {
                format!("{} / {total}", self.list.visible.len())
            };
            p.layout_no_wrap(short, FontId::proportional(13.0), t.muted)
        } else {
            count
        };
        let count_right = count_left + count.size().x;
        p.galley(pos2(count_left, y - count.size().y / 2.0), count, t.muted);
        if (!tree || right - count_right >= 325.0)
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
            let labels = right - count_right >= 294.0;
            right = self.fold_buttons(ui, t, right, y, labels);
            right = self.group_toggle(ui, t, right, y) - 12.0;
        }
        let space = right - count_right;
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
                "按父子关系展示进程，可按组汇总资源占用\n选中父进程后，按 ← 折叠，按 → 展开"
            } else {
                "将所有进程放在一起排序"
            });
            left = rect.right();
        }
        left
    }

    fn group_toggle(&mut self, ui: &Ui, t: Theme, right: f32, y: f32) -> f32 {
        let rect = Rect::from_center_size(pos2(right - 44.0, y), vec2(88.0, 30.0));
        let click = action(ui, rect, "group-usage").on_hover_text(
            "汇总本进程及全部后代的 CPU、内存和读写 I/O\n折叠和搜索不影响总量。取消勾选可查看各进程自身占用。",
        );
        if click.clicked() {
            self.list.grouped = !self.list.grouped;
            self.list.rebuild();
            ui.ctx().request_repaint();
        }
        let grouped = self.list.grouped;
        click.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), grouped, "按组汇总")
        });
        let p = ui.painter();
        let color = if grouped || click.hovered() || click.has_focus() {
            p.rect_filled(rect, 6, t.brand.gamma_multiply(0.10));
            t.accent
        } else {
            t.secondary
        };
        let glyph = if grouped {
            icons::CHECK_SQUARE
        } else {
            icons::SQUARE
        };
        icon(p, rect.left_center() + vec2(16.0, 0.0), glyph, 17.0, color);
        p.text(
            rect.left_center() + vec2(29.0, 0.0),
            Align2::LEFT_CENTER,
            "按组汇总",
            FontId::proportional(13.0),
            color,
        );
        rect.left()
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
