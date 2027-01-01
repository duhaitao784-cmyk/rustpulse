use super::*;
use crate::ui::{components::modal, theme::serif};

impl History {
    pub(super) fn dialog(&mut self, ctx: &egui::Context, t: Theme) {
        let Some(choice) = self.confirm else { return };
        let (title, note, label, color) = match choice {
            ArchiveAction::Enable => (
                "开启提醒历史保存？",
                "在本机保存当前留存的提醒和后续记录，包括静音项、进程名、PID、启动时间、触发规则、两份快照和成员排行。保留近 30 天，最多 5,000 条。不会保存逐秒曲线或上传数据。",
                "开启保存",
                t.accent,
            ),
            ArchiveAction::Clear => (
                "清空全部提醒历史？",
                "这会清除所有日期和应用的已存提醒，包括筛选外的记录。自动保存保持开启，仅保存此后新触发的提醒。实时列表、提醒规则和日报不受影响。",
                "确认清空",
                t.danger,
            ),
            ArchiveAction::Disable => (
                "关闭提醒历史保存？",
                "关闭后将删除本机的提醒历史文件。本次运行的实时记录仍可查看，退出后不再保留。提醒规则、静音名单和日报不受影响。",
                "关闭并清除",
                t.danger,
            ),
        };
        let dialog = modal(ctx, t, "archive-confirm", 18).show(ctx, |ui| {
            ui.set_width(428.0_f32.min(ctx.content_rect().width() - 72.0));
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.label(egui::RichText::new(title).font(serif(20.0)).color(t.fg));
            ui.label(egui::RichText::new(note).size(14.0).color(t.secondary));
            ui.label(
                egui::RichText::new(r"data\alerts-v1.json")
                    .monospace()
                    .size(12.0)
                    .color(t.muted),
            );
            let line = row(ui, 36.0);
            let button = |x, text: &str, fg: egui::Color32| {
                let area =
                    Rect::from_center_size(line.right_center() - vec2(x, 0.0), vec2(108.0, 35.0));
                let response = action(ui, area, ("archive-confirm", text));
                let hover = response.hovered() || response.has_focus();
                ui.painter().rect_filled(
                    area,
                    8,
                    if fg == t.secondary && !hover {
                        t.surface
                    } else {
                        fg.gamma_multiply(if hover { 0.24 } else { 0.14 })
                    },
                );
                ui.painter()
                    .text(area.center(), Align2::CENTER_CENTER, text, strong(14.0), fg);
                response.clicked()
            };
            (
                button(174.0, "取消", t.secondary),
                button(54.0, label, color),
            )
        });
        if dialog.inner.1 {
            self.request = Some(choice);
            self.reset = true;
            self.analysis.reset = true;
        }
        if dialog.inner.0 || dialog.inner.1 || dialog.should_close() {
            self.confirm = None;
            ctx.request_repaint();
        }
    }
}
