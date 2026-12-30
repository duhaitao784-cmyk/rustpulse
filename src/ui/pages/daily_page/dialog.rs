use super::{
    DailyPage, Day, Entry, Metric, Theme, action, clock, cpu_percent, cpu_time, icon, memory, row,
    strong,
};
use crate::ui::pages::process_page::process_icon;
use chrono::{DateTime, Local};
use egui::{Align2, Context, FontId, Frame, Modal, Rect, Ui, pos2, vec2};

pub(super) struct Detail {
    name: String,
    caption: String,
    values: Vec<(&'static str, String)>,
}

impl Detail {
    /// 固定点击时的数据和名次，下一次刷新或 PID 复用不会改变正在阅读的详情。
    pub(super) fn capture(day: &Day, entry: &Entry, rank: usize, metric: Metric) -> Self {
        let title = match metric {
            Metric::Cpu => "CPU 消耗",
            Metric::Memory => "平均内存",
            Metric::Peak => "内存峰值",
        };
        let mut values = Vec::new();
        if let Some(key) = entry.key {
            let birth = key
                .started
                .map(|s| {
                    DateTime::<Local>::from(s)
                        .format("%Y-%m-%d %H:%M:%S%.3f")
                        .to_string()
                })
                .unwrap_or_else(|| "未知".into());
            values.push(("进程实例", format!("PID {}  ·  {}", key.pid, birth)));
        } else {
            values.push(("统计范围", "同名进程合计，包含已退出的进程".into()));
        }
        values.extend([
            ("有效统计", clock(day.covered_us)),
            ("累计 CPU 时间", cpu_time(entry.cpu_us)),
            ("平均 CPU", cpu_percent(entry, day)),
            ("平均内存", memory(entry.average_memory(day))),
            (
                "内存峰值",
                memory((entry.peak_bytes > 0).then_some(entry.peak_bytes)),
            ),
            ("累计内存占用", integral(entry.byte_us)),
        ]);
        Self {
            name: entry.name.clone(),
            caption: format!("{}   ·   {title}第 {rank} 名", day.date),
            values,
        }
    }
}

fn integral(byte_us: u128) -> String {
    let amount = byte_us as f64 / 1_048_576.0 / 1_000_000.0;
    if byte_us == 0 {
        "—".into()
    } else if amount < 0.01 {
        "<0.01 MiB·秒".into()
    } else if amount < 36_000.0 {
        format!("{amount:.2} MiB·秒")
    } else {
        format!("{:.2} GiB·时", amount / (1024.0 * 3600.0))
    }
}

fn modal(ctx: &Context, t: Theme, id: &'static str) -> Modal {
    Modal::new(egui::Id::unique(id)).frame(
        Frame::popup(&ctx.global_style())
            .inner_margin(18)
            .corner_radius(14)
            .fill(t.panel)
            .stroke(t.border()),
    )
}

impl DailyPage {
    pub(super) fn dialog(&mut self, ctx: &Context, t: Theme) -> Option<bool> {
        if self.confirm_save {
            let active = self.report.saving;
            let (heading, note, label) = if active {
                (
                    "关闭本机保存？",
                    "关闭后会删除本机的日报汇总文件。当前窗口仍会在内存中继续统计，退出后不再保留。提醒设置不受影响。",
                    "关闭并清除",
                )
            } else {
                (
                    "在本机保留日报？",
                    "开启后，将今天和昨天的进程名、PID、启动时间和资源汇总写入本机。每分钟和正常退出时更新，重启后继续累计。不会保存逐秒采样或上传数据。",
                    "开启保存",
                )
            };
            let dialog = modal(ctx, t, "daily-retention").show(ctx, |ui| {
                ui.set_width(416.0_f32.min(ctx.content_rect().width() - 70.0));
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.label(egui::RichText::new(heading).font(strong(19.0)).color(t.fg));
                ui.label(egui::RichText::new(note).size(14.0).color(t.secondary));
                ui.label(
                    egui::RichText::new(r"%LOCALAPPDATA%\RustPulse\daily-v1.json")
                        .monospace()
                        .size(12.0)
                        .color(t.muted),
                );
                let area = row(ui, 36.0);
                let cancel = button(ui, t, area, 1, "取消", t.secondary);
                let confirm = button(
                    ui,
                    t,
                    area,
                    0,
                    label,
                    if active { t.danger } else { t.accent },
                );
                (cancel, confirm)
            });
            if dialog.inner.1 {
                self.confirm_save = false;
                return Some(!active);
            }
            if dialog.inner.0 || dialog.should_close() {
                self.confirm_save = false;
            }
        } else if let Some(detail) = &self.detail {
            let compact = ctx.content_rect().height() < 450.0;
            let dialog = modal(ctx, t, "daily-detail").show(ctx, |ui| {
                ui.set_width(484.0_f32.min(ctx.content_rect().width() - 70.0));
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let top = row(ui, if compact { 54.0 } else { 70.0 });
                let (glyph, tint) = process_icon(&detail.name, t);
                let logo = top.left_center() + vec2(19.0, -3.0);
                ui.painter().rect_filled(
                    Rect::from_center_size(logo, vec2(38.0, 38.0)),
                    9,
                    tint.gamma_multiply(0.12),
                );
                icon(ui.painter(), logo, glyph, 23.0, tint);
                let mut job = egui::text::LayoutJob::simple_singleline(
                    detail.name.clone(),
                    strong(18.0),
                    t.fg,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(top.width() - 56.0);
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(
                    logo + vec2(32.0, -10.0 - galley.size().y * 0.5),
                    galley,
                    t.fg,
                );
                ui.interact(top, ui.scope_id().with("daily-name"), egui::Sense::hover())
                    .on_hover_text(&detail.name);
                ui.painter().text(
                    logo + vec2(32.0, 12.0),
                    Align2::LEFT_CENTER,
                    &detail.caption,
                    FontId::proportional(13.0),
                    t.muted,
                );
                ui.painter().hline(top.x_range(), top.bottom(), t.border());
                ui.add_space(if compact { 5.0 } else { 10.0 });
                for (label, value) in &detail.values {
                    let cell = row(ui, if compact { 28.0 } else { 36.0 });
                    ui.painter().text(
                        cell.left_center(),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(14.0),
                        t.muted,
                    );
                    ui.painter().text(
                        cell.left_center() + vec2(136.0, 0.0),
                        Align2::LEFT_CENTER,
                        value,
                        FontId::proportional(14.0),
                        t.fg,
                    );
                }
                ui.add_space(if compact { 6.0 } else { 15.0 });
                let area = row(ui, 35.0);
                if button(ui, t, area, 1, "复制详情", t.secondary) {
                    let mut text = format!("{}\n{}", detail.name, detail.caption);
                    for (key, value) in &detail.values {
                        text.push_str(&format!("\n{key}  {value}"));
                    }
                    ctx.copy_text(text);
                }
                button(ui, t, area, 0, "关闭", t.accent)
            });
            if dialog.inner || dialog.should_close() {
                self.detail = None;
            }
        }
        None
    }
}

fn button(ui: &Ui, t: Theme, area: Rect, offset: u8, label: &str, color: egui::Color32) -> bool {
    let at = pos2(
        area.right() - 54.0 - f32::from(offset) * 120.0,
        area.center().y,
    );
    let rect = Rect::from_center_size(at, vec2(108.0, 34.0));
    let click = action(ui, rect, ("daily-button", label));
    let hover = click.hovered() || click.has_focus();
    ui.painter().rect_filled(
        rect,
        8,
        if color == t.secondary && !hover {
            t.surface
        } else {
            color.gamma_multiply(if hover { 0.23 } else { 0.14 })
        },
    );
    ui.painter()
        .text(at, Align2::CENTER_CENTER, label, strong(14.0), color);
    click.clicked()
}
