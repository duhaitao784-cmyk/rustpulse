use super::{
    LifecyclePage, Record, Theme, action, duration, icon, parent_text, row, strong,
    table::{clipped, status},
    time,
};
use crate::ui::{components::modal, pages::process_page::process_icon};
use egui::{Align2, Context, FontId, Rect, Ui, vec2};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant, SystemTime};

fn fields(r: &Record, now: SystemTime) -> [(&'static str, String); 6] {
    let stamp = |at| time(at, "%Y-%m-%d  %H:%M:%S%.3f");
    let started = r.started.map_or_else(|| "未知（系统未提供）".into(), stamp);
    let exited = match r.exited {
        None => "尚未退出".into(),
        Some(e) if e.exact => stamp(e.at),
        Some(e) => format!("约 {}（观测值）", stamp(e.at)),
    };
    let origin = if r.initial {
        "追踪开始时已在运行"
    } else {
        "追踪期间新发现"
    };
    [
        ("父进程", parent_text(r)),
        ("启动时间", started),
        ("退出时间", exited),
        ("运行时长", duration(r, now)),
        ("首次发现", stamp(r.first_seen)),
        ("记录来源", origin.into()),
    ]
}

impl LifecyclePage {
    pub(super) fn details(&mut self, ctx: &Context, t: Theme, live: &crate::ui::LiveView) {
        let Some(record) = self.trail.last().cloned() else {
            return;
        };
        let parent = record
            .parent
            .as_ref()
            .and_then(|p| p.instance.as_ref())
            .and_then(|(id, _)| self.report.rows.iter().find(|r| r.id == *id))
            .filter(|r| !self.trail.iter().any(|old| old.id == r.id))
            .cloned();
        let compact = ctx.content_rect().height() < 540.0;
        let key = record.key();
        self.resources.update(live, key, self.cutoff());
        let values = fields(&record, self.at());
        let source = self.hold.as_ref().map_or_else(
            || "进程生命周期".into(),
            |h| format!("定格于 {}", time(h.at, "%H:%M:%S")),
        );
        let dismiss =
            modal(ctx, t, "lifecycle-details", if compact { 14 } else { 22 }).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 72.0).min(576.0));
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let title = row(ui, if compact { 49.0 } else { 68.0 });
                let p = ui.painter();
                let at = title.left_center() - vec2(0.0, 3.0);
                let logo = at + vec2(19.0, 0.0);
                process_icon(p, logo, &record.name, t, Some(38.0));
                clipped(
                    p,
                    at + vec2(52.0, -11.0),
                    title.width() - 145.0,
                    &record.name,
                    strong(18.0),
                    t.fg,
                );
                ui.interact(
                    title,
                    ui.scope_id().with("lifetime-name"),
                    egui::Sense::hover(),
                )
                .on_hover_text(record.name.as_ref());
                p.text(
                    at + vec2(52.0, 12.0),
                    Align2::LEFT_CENTER,
                    format!("PID {}   ·   {source}", record.pid),
                    FontId::proportional(13.0),
                    t.muted,
                );
                status(p, t, title.right_center() - vec2(36.0, 3.0), &record);
                p.hline(title.x_range(), title.bottom(), t.border());
                ui.add_space(if compact { 3.0 } else { 8.0 });
                for (label, value) in &values {
                    let cell = row(ui, if compact { 22.0 } else { 35.0 });
                    let p = ui.painter();
                    p.text(
                        cell.left_center(),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(14.0),
                        t.muted,
                    );
                    let jump = *label == "父进程" && parent.is_some();
                    let max = cell.width() - if jump { 205.0 } else { 103.0 };
                    let color = if *label == "退出时间" && record.exited.is_some_and(|e| !e.exact)
                    {
                        t.amber
                    } else {
                        t.fg
                    };
                    clipped(
                        p,
                        cell.left_center() + vec2(100.0, 0.0),
                        max,
                        value,
                        FontId::proportional(14.0),
                        color,
                    );
                    if *label == "父进程" {
                        let detail = Rect::from_center_size(
                            cell.left_center() + vec2(100.0 + max * 0.5, 0.0),
                            vec2(max, cell.height()),
                        );
                        ui.interact(
                            detail,
                            ui.scope_id().with("full-parent"),
                            egui::Sense::hover(),
                        )
                        .on_hover_text(value);
                    }
                    if jump {
                        let link = Rect::from_center_size(
                            cell.right_center() - vec2(47.0, 0.0),
                            vec2(94.0, cell.height().min(30.0)),
                        );
                        let click = action(ui, link, "lifetime-parent");
                        if click.hovered() || click.has_focus() {
                            p.rect_filled(link, 7, t.blue.gamma_multiply(0.11));
                        }
                        p.text(
                            link.center() - vec2(8.0, 0.0),
                            Align2::CENTER_CENTER,
                            "查看父进程",
                            strong(13.0),
                            t.blue,
                        );
                        icon(
                            p,
                            link.right_center() - vec2(11.0, 0.0),
                            icons::ARROW_UP_RIGHT,
                            15.0,
                            t.blue,
                        );
                        if click.clicked()
                            && let Some(parent) = &parent
                        {
                            self.trail.push(parent.clone());
                            self.copied = None;
                        }
                    }
                }
                ui.add_space(if compact { 3.0 } else { 8.0 });
                if self.resources.show(ui, t, &record, live.paused, compact) {
                    self.replay = Some(super::ReplayRequest {
                        key,
                        scope: crate::model::process_group::Scope::Single,
                        name: record.name.to_string(),
                        metric: crate::model::alerts::Metric::Cpu,
                        at: None,
                    });
                }
                ui.add_space(if compact { 6.0 } else { 14.0 });
                let buttons = row(ui, 36.0);
                if self.trail.len() > 1
                    && button(
                        ui,
                        t,
                        buttons.left_center().x + 54.0,
                        buttons,
                        "返回子进程",
                        false,
                    )
                {
                    self.trail.pop();
                    self.copied = None;
                }
                let copied = self
                    .copied
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(2));
                if button(
                    ui,
                    t,
                    buttons.right() - 171.0,
                    buttons,
                    if copied { "已复制" } else { "复制记录" },
                    false,
                ) {
                    let mut text = format!("{}  ·  PID {}", record.name, record.pid);
                    if let Some(hold) = &self.hold {
                        text.push_str(&format!(
                            "\n定格时间  {}",
                            time(hold.at, "%Y-%m-%d  %H:%M:%S%.3f")
                        ));
                    }
                    for (label, value) in values {
                        text.push_str(&format!("\n{label}  {value}"));
                    }
                    self.resources.append_to(&mut text);
                    ctx.copy_text(text);
                    self.copied = Some(Instant::now());
                }
                button(ui, t, buttons.right() - 54.0, buttons, "关闭", true)
            });
        if dismiss.inner || dismiss.should_close() {
            self.trail.clear();
            self.copied = None;
            self.resources = Default::default();
        }
    }
}

fn button(ui: &Ui, t: Theme, x: f32, bar: Rect, label: &str, primary: bool) -> bool {
    let center = egui::pos2(x, bar.center().y);
    let rect = Rect::from_center_size(center, vec2(108.0, 34.0));
    let click = action(ui, rect, ("lifecycle-details-button", label));
    let hover = click.hovered() || click.has_focus();
    let (fill, fg) = if primary {
        (
            t.accent.gamma_multiply(if hover { 0.24 } else { 0.15 }),
            t.accent,
        )
    } else {
        (if hover { t.line } else { t.surface }, t.fg)
    };
    ui.painter().rect_filled(rect, 8, fill);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, label, strong(14.0), fg);
    click.clicked()
}
