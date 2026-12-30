use super::super::{format_cpu, format_memory, format_rate};
use super::{Action, Intent, Panel, identity};
use crate::ui::{
    LiveView,
    components::{action, icon, row},
    theme::{Theme, strong},
};
use chrono::{DateTime, Local};
use egui::{
    Align2, Button, Color32, Context, FontId, Frame, Id, Label, Modal, Rect, RichText, ScrollArea,
    Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant};

fn modal(ctx: &Context, t: Theme, name: &str) -> Modal {
    Modal::new(Id::unique(name))
        .frame(
            Frame::popup(&ctx.global_style())
                .inner_margin(21)
                .corner_radius(15)
                .fill(t.panel)
                .stroke(t.border()),
        )
        .backdrop_color(Color32::from_black_alpha(143))
}

pub(super) fn confirm(ctx: &Context, t: Theme, target: &Panel) -> Option<Intent> {
    let response = modal(ctx, t, "terminate-confirmation").show(ctx, |ui| {
        ui.set_width(384.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let heading = row(ui, 30.0);
        icon(
            ui.painter(),
            heading.left_center() + vec2(12.0, 0.0),
            icons::WARNING,
            25.0,
            t.danger,
        );
        ui.painter().text(
            heading.left_center() + vec2(35.0, 0.0),
            Align2::LEFT_CENTER,
            "确认结束进程？",
            strong(20.0),
            t.fg,
        );
        ui.add_space(15.0);
        identity(ui, t, target, false);
        ui.add_space(14.0);
        let allowed = target.allowed(Action::Terminate);
        let hint = allowed
            .map(|_| "将强制结束此进程，未保存的工作可能会丢失。")
            .unwrap_or_else(|error| error.message());
        ui.label(RichText::new(hint).color(t.secondary).size(14.0));
        ui.add_space(22.0);
        let mut next = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let width = (ui.available_width() - 10.0) / 2.0;
            if ui.add_sized([width, 37.0], secondary(t, "取消")).clicked() {
                next = Some(Intent::Close);
            }
            let end = Button::new(
                RichText::new("确认结束")
                    .color(Color32::WHITE)
                    .font(strong(14.0)),
            )
            .fill(Color32::from_rgb(191, 51, 60))
            .corner_radius(8)
            .min_size(vec2(width, 37.0));
            if ui.add_enabled(allowed.is_ok(), end).clicked() && allowed.is_ok() {
                next = Some(Intent::Run(Action::Terminate));
            }
        });
        next
    });
    if response.should_close() {
        Some(Intent::Close)
    } else {
        response.inner
    }
}

fn secondary(t: Theme, text: &str) -> Button<'_> {
    Button::new(RichText::new(text).size(14.0).color(t.fg))
        .fill(t.surface)
        .stroke(t.border())
        .corner_radius(8)
}

pub(super) fn details(
    ctx: &Context,
    t: Theme,
    target: &mut Panel,
    live: &LiveView,
) -> Option<Intent> {
    let bounds = ctx.content_rect();
    let response = modal(ctx, t, "process-details").show(ctx, |ui| {
        ui.set_width((bounds.width() - 72.0).min(488.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        let heading = row(ui, 30.0);
        ui.painter().text(
            heading.left_center(),
            Align2::LEFT_CENTER,
            "进程详情",
            strong(21.0),
            t.fg,
        );
        let status = if target.gone {
            "最后一次采样".into()
        } else if live.paused {
            "已暂停刷新".into()
        } else if let Some(sample) = live.history.back() {
            format!("采样于 {}", sample.local_time)
        } else {
            "暂无新数据".into()
        };
        ui.painter().text(
            heading.right_center(),
            Align2::RIGHT_CENTER,
            status,
            FontId::proportional(13.0),
            t.muted,
        );
        ui.add_space(14.0);
        ScrollArea::vertical()
            .id_salt(target.process.key)
            .max_height((bounds.height() - 176.0).max(150.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                identity(ui, t, target, false);
                ui.add_space(13.0);
                metrics(ui, t, target);
                ui.add_space(8.0);
                information(ui, t, target);
                ui.add_space(8.0);
                executable(ui, t, target);
            });
        ui.add_space(18.0);
        let mut next = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let width = ui.available_width() - 110.0;
            let allowed = target.allowed(Action::Reveal);
            let mut show = ui.add_enabled(
                allowed.is_ok(),
                secondary(t, "打开文件所在位置").min_size(vec2(width, 37.0)),
            );
            if let Err(reason) = allowed {
                show = show.on_disabled_hover_text(reason.message());
            }
            if show.clicked() && allowed.is_ok() {
                next = Some(Intent::Run(Action::Reveal));
            }
            if ui.add_sized([100.0, 37.0], secondary(t, "关闭")).clicked() {
                next = Some(Intent::Close);
            }
        });
        next
    });
    if response.should_close() {
        Some(Intent::Close)
    } else {
        response.inner
    }
}

fn metrics(ui: &mut Ui, t: Theme, target: &Panel) {
    let p = &target.process;
    let values = [
        ("CPU", format_cpu(p.cpu_percent), t.blue),
        ("内存", format_memory(p.memory_bytes), t.purple),
        ("读取 I/O", format_rate(p.read_bytes_sec), t.green),
        ("写入 I/O", format_rate(p.write_bytes_sec), t.amber),
    ];
    let rect = row(ui, 67.0);
    let painter = ui.painter();
    for (index, (label, value, color)) in values.into_iter().enumerate() {
        let x = rect.left() + rect.width() * (index as f32 + 0.5) / 4.0;
        if index > 0 {
            painter.vline(
                x - rect.width() / 8.0,
                rect.top() + 12.0..=rect.bottom() - 12.0,
                t.border(),
            );
        }
        painter.text(
            pos2(x, rect.top() + 17.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            t.muted,
        );
        painter.text(
            pos2(x, rect.top() + 44.0),
            Align2::CENTER_CENTER,
            value,
            strong(16.0),
            color,
        );
    }
    painter.hline(rect.x_range(), rect.bottom(), t.border());
}

fn information(ui: &mut Ui, t: Theme, target: &Panel) {
    let p = &target.process;
    let start = p
        .key
        .started
        .map(DateTime::<Local>::from)
        .map(|time| time.format("%Y-%m-%d  %H:%M:%S").to_string());
    let seconds = p.run_seconds;
    let uptime = p.key.started.map(|_| {
        format!(
            "{} 小时 {} 分 {} 秒",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    });
    let cpu_time = p
        .key
        .started
        .map(|_| format!("{:.2} 秒", p.cpu_ms as f64 / 1000.0));
    for (label, value) in [
        ("父进程 PID", p.parent_pid.map(|pid| pid.to_string())),
        ("启动时间", start),
        ("运行时长", uptime),
        ("累计 CPU 时间", cpu_time),
    ] {
        let rect = row(ui, 30.0);
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(14.0),
            t.muted,
        );
        ui.painter().text(
            rect.right_center() - vec2(6.0, 0.0),
            Align2::RIGHT_CENTER,
            value.as_deref().unwrap_or("—"),
            FontId::proportional(14.0),
            t.fg,
        );
    }
}

fn executable(ui: &mut Ui, t: Theme, target: &mut Panel) {
    let rect = row(ui, 32.0);
    ui.painter().hline(rect.x_range(), rect.top(), t.border());
    ui.painter().text(
        rect.left_center() + vec2(0.0, 4.0),
        Align2::LEFT_CENTER,
        "可执行文件路径",
        FontId::proportional(14.0),
        t.muted,
    );
    match &target.access.path {
        Ok(path) => {
            let copy =
                Rect::from_center_size(rect.right_center() - vec2(18.0, -3.0), vec2(30.0, 26.0));
            let button = action(ui, copy, "copy-path").on_hover_text("复制完整路径");
            if button.hovered() || button.has_focus() {
                ui.painter().rect_filled(copy, 5, t.surface);
            }
            let text = path.to_string_lossy();
            let now = Instant::now();
            if button.clicked() {
                ui.ctx().copy_text(text.to_string());
                target.copied_until = Some(now + Duration::from_secs(2));
                ui.ctx().request_repaint();
            }
            if let Some(until) = target.copied_until
                && until > now
            {
                ui.ctx().request_repaint_after(until - now);
                ui.painter().text(
                    copy.left_center() - vec2(2.0, 0.0),
                    Align2::RIGHT_CENTER,
                    "已复制",
                    FontId::proportional(12.0),
                    t.green,
                );
                icon(
                    ui.painter(),
                    copy.center(),
                    icons::CHECK_CIRCLE,
                    17.0,
                    t.green,
                );
            } else {
                icon(ui.painter(), copy.center(), icons::COPY, 17.0, t.secondary);
            }
            ui.add(
                Label::new(RichText::new(text.as_ref()).size(14.0).color(t.fg))
                    .wrap()
                    .selectable(true),
            );
        }
        Err(reason) => {
            ui.label(RichText::new(reason.message()).size(14.0).color(t.muted));
        }
    }
}
