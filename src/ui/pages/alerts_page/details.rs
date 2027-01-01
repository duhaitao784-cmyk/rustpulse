//! 提醒详情跟随原事件，触发点和峰值点独立于十分钟曲线缓存。
mod body;
mod report;

use super::{Alert, ReplayRequest, Report, Scope, Status, Theme, duration_label, records};
use crate::{
    model::{alerts::AlertSnapshot, history::WINDOW},
    ui::{
        LiveView,
        components::{action, header_button, icon, modal, row},
        pages::process_page::process_icon,
        theme::strong,
    },
};
use egui::{Align2, Context, FontId, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant};

pub(super) struct Details {
    event: Alert,
    peak: bool,
    copied: Option<Instant>,
    retained: bool,
}

impl ReplayRequest {
    pub(super) fn from_alert(event: &Alert, at: Instant) -> Self {
        Self {
            key: event.key,
            name: event.name.to_string(),
            scope: event.scope,
            metric: event.metric,
            at: Some(at),
        }
    }
}

impl Details {
    pub(super) fn new(event: &Alert) -> Self {
        Self {
            event: event.clone(),
            peak: true,
            copied: None,
            retained: true,
        }
    }

    pub(super) fn update(&mut self, report: &Report) {
        // 不依赖行号或筛选结果。打开期间原记录被淘汰时保留最后可见的快照。
        if self.event.trigger.at.is_none() {
            return;
        }
        if let Some(event) = report.events.iter().find(|e| e.id == self.event.id) {
            self.event = event.clone();
        } else if let Some(event) = report
            .archive
            .finished
            .iter()
            .find(|e| e.id == self.event.id)
        {
            self.event = (**event).clone();
        } else {
            self.retained = false;
        }
    }

    pub(super) fn show(
        &mut self,
        ctx: &Context,
        t: Theme,
        end: Instant,
        live: &LiveView,
        replay: &mut Option<ReplayRequest>,
    ) -> bool {
        let compact = ctx.content_rect().height() < 580.0;
        let event = &self.event;
        let (state, color) = if self.retained {
            records::status(t, event.status)
        } else {
            ("已定格", t.muted)
        };
        let response =
            modal(ctx, t, "alert-details", if compact { 12 } else { 22 }).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 68.0).min(628.0));
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                heading(ui, t, event, state, color, compact);
                times(ui, t, event, compact);
                let cards = row(ui, if compact { 56.0 } else { 86.0 });
                for (peak, point) in [(false, &event.trigger), (true, &event.peak)] {
                    let mut rect = cards;
                    if peak {
                        rect.min.x = cards.center().x + 5.0;
                    } else {
                        rect.max.x = cards.center().x - 5.0;
                    }
                    if card(ui, t, rect, point, event, peak, self.peak == peak) {
                        self.peak = peak;
                        ctx.request_repaint();
                    }
                }
                let point = if self.peak {
                    &event.peak
                } else {
                    &event.trigger
                };
                // 提醒与界面分别取样。暂停时新帧在后台队列中，打开曲线会先补齐。
                let latest = live.history.back().map(|s| s.at);
                let expired = point.at.is_some_and(|at| {
                    latest.unwrap_or(end).max(end).saturating_duration_since(at) > WINDOW
                });
                let available = !expired
                    && point.at.is_some_and(|at| {
                        (live.paused && latest.is_none_or(|last| last < at))
                            || live
                                .history
                                .binary_search_by_key(&at, |s| s.at)
                                .is_ok_and(|i| {
                                    live.history[i].process_history.get(event.key).is_some()
                                })
                    });
                if event.scope == Scope::Group {
                    if let Some(member) = body::ranking(ui, t, event, point, compact, available) {
                        *replay = Some(member);
                    }
                } else {
                    body::readings(ui, t, point, compact);
                }
                ui.add_space(if compact { 6.0 } else { 15.0 });
                let buttons = row(ui, if compact { 35.0 } else { 38.0 });
                let copied = self
                    .copied
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(2));
                let mut copy = buttons;
                copy.max.x = copy.left() + 116.0;
                if header_button(
                    ui,
                    t,
                    copy,
                    "copy-alert",
                    if copied { icons::CHECK } else { icons::COPY },
                    if copied { "已复制" } else { "复制报告" },
                    Some(t.secondary),
                )
                .on_hover_text("复制两份快照和完整的提醒时间信息")
                .clicked()
                {
                    ctx.copy_text(report::summary(event, state));
                    self.copied = Some(Instant::now());
                    ctx.request_repaint_after(Duration::from_secs(2));
                }
                let link = buttons.translate(vec2(-100.0, 0.0));
                let label = if point.at.is_none() {
                    "仅存快照"
                } else if expired {
                    "曲线已过期"
                } else if !available {
                    "暂无曲线"
                } else if self.peak {
                    "定位峰值"
                } else {
                    "定位触发点"
                };
                let tip = if point.at.is_none() {
                    "上次运行只保存了触发和峰值快照，未保存逐秒曲线"
                } else if expired {
                    "这个时刻的曲线已超出 10 分钟，仍可查看和复制快照"
                } else if !available {
                    "缓存中缺少原进程在这一时刻的采样，仍可查看和复制快照"
                } else if live.paused {
                    "恢复刷新，在只读曲线上标记此时刻"
                } else {
                    "在只读曲线上标记此时刻，按 Esc 返回快照"
                };
                if header_button(
                    ui,
                    t,
                    link,
                    "alert-curve",
                    icons::CHART_LINE_UP,
                    label,
                    available.then_some(t.blue),
                )
                .on_hover_text(tip)
                .clicked()
                    && available
                    && let Some(at) = point.at
                {
                    *replay = Some(ReplayRequest::from_alert(event, at));
                }
                let close = Rect::from_center_size(
                    buttons.right_center() - vec2(44.0, 0.0),
                    vec2(88.0, 35.0),
                );
                let click = action(ui, close, "close-alert");
                let hover = click.hovered() || click.has_focus();
                ui.painter().rect_filled(
                    close,
                    9,
                    t.accent.gamma_multiply(if hover { 0.24 } else { 0.15 }),
                );
                ui.painter().text(
                    close.center(),
                    Align2::CENTER_CENTER,
                    "关闭",
                    strong(14.0),
                    t.accent,
                );
                click.clicked()
            });
        response.inner || response.should_close()
    }
}

fn heading(ui: &mut Ui, t: Theme, event: &Alert, state: &str, color: egui::Color32, compact: bool) {
    let area = row(ui, if compact { 43.0 } else { 60.0 });
    let p = ui.painter();
    let at = area.left_center() - vec2(0.0, if compact { 2.0 } else { 5.0 });
    process_icon(p, at + vec2(18.0, 0.0), &event.name, t, Some(36.0));
    let mut name = egui::text::LayoutJob::simple_singleline(
        event.name.to_string(),
        strong(if compact { 15.0 } else { 18.0 }),
        t.fg,
    );
    let mut name_width = area.width() - 147.0;
    if event.origin.custom || event.origin.muted {
        let fg = if event.origin.muted { t.amber } else { t.blue };
        let badge = p.text(
            pos2(area.right() - 88.0, at.y - 10.0),
            Align2::RIGHT_CENTER,
            event.origin.label(),
            strong(12.0),
            fg,
        );
        name_width -= badge.width();
    }
    name.wrap = egui::text::TextWrapping::truncate_at_width(name_width);
    let name = p.layout_job(name);
    p.galley(at + vec2(48.0, -10.0 - name.size().y * 0.5), name, t.fg);
    let rule = format!(
        "{}  ·  {} ≥ {}  ·  持续 {} 秒",
        event.scope.label(),
        event.metric.label(),
        event.metric.threshold(event.limit),
        event.seconds
    );
    let line = format!("PID {}  ·  {rule}", event.key.pid);
    let size = if compact || area.width() < 520.0 {
        12.0
    } else {
        13.0
    };
    p.text(
        at + vec2(48.0, 11.0),
        Align2::LEFT_CENTER,
        line,
        FontId::proportional(size),
        t.secondary,
    );
    let tag = Rect::from_center_size(
        pos2(
            area.right() - 36.0,
            at.y - if area.width() < 520.0 { 9.0 } else { 0.0 },
        ),
        vec2(72.0, 24.0),
    );
    p.rect_filled(tag, 6, color.gamma_multiply(0.11));
    p.text(
        tag.center(),
        Align2::CENTER_CENTER,
        state,
        strong(12.5),
        color,
    );
    p.hline(area.x_range(), area.bottom(), t.border());
    let note = if state == "已定格" {
        "\n记录已移出列表，保留最后看到的快照"
    } else {
        ""
    };
    ui.interact(
        area,
        ui.make_persistent_id("snapshot-heading"),
        egui::Sense::hover(),
    )
    .on_hover_text(format!(
        "{}  ·  PID {}\n{}  ·  {rule}{note}",
        event.name,
        event.key.pid,
        event.origin_details()
    ));
}

fn times(ui: &mut Ui, t: Theme, event: &Alert, compact: bool) {
    let area = row(ui, if compact { 30.0 } else { 69.0 });
    let p = ui.painter();
    let stamp = if compact
        && event.trigger.at.is_some()
        && event.start.date_naive() == event.last_high.date_naive()
    {
        "%T"
    } else if compact || area.width() < 540.0 {
        "%m-%d  %T"
    } else {
        "%Y-%m-%d  %T"
    };
    let info = [
        ("开始超限", event.start.format(stamp).to_string()),
        (
            report::end_label(event),
            event.last_high.format(stamp).to_string(),
        ),
        ("持续时长", duration_label(event.duration)),
    ];
    for (i, (title, value)) in info.into_iter().enumerate() {
        let x = area.left() + area.width() * [0.0, 0.365, 0.73][i];
        if compact {
            let label = [
                "开始",
                match event.status {
                    Status::Active => "最近",
                    Status::Stopped => "末次",
                    _ => "结束",
                },
                "持续",
            ][i];
            p.text(
                pos2(x, area.center().y),
                Align2::LEFT_CENTER,
                format!("{label}  {value}"),
                strong(12.0),
                t.secondary,
            );
        } else {
            p.text(
                pos2(x, area.center().y - 13.0),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(12.5),
                t.muted,
            );
            p.text(
                pos2(x, area.center().y + 10.0),
                Align2::LEFT_CENTER,
                value,
                strong(14.0),
                t.fg,
            );
        }
    }
    ui.interact(
        area,
        ui.make_persistent_id("snapshot-times"),
        egui::Sense::hover(),
    )
    .on_hover_text(format!(
        "{} – {}\n截至最后一次确认超限的采样，持续时长按实际经过的时间计算",
        event.start.format("%Y-%m-%d %T %:z"),
        event.last_high.format("%Y-%m-%d %T %:z")
    ));
}

fn card(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    point: &AlertSnapshot,
    event: &Alert,
    peak: bool,
    active: bool,
) -> bool {
    let compact = rect.height() < 70.0;
    let p = ui.painter();
    let click = action(ui, rect, ("snapshot-card", peak));
    let hover = click.hovered() || click.has_focus();
    let accent = if peak { t.accent } else { t.blue };
    let stroke = if active || hover {
        Stroke::new(if active { 1.5 } else { 1.0 }, accent)
    } else {
        t.border()
    };
    p.rect(
        rect,
        10,
        if active {
            accent.gamma_multiply(0.065)
        } else {
            t.panel
        },
        stroke,
        StrokeKind::Inside,
    );
    let left = rect.left() + if compact { 10.0 } else { 14.0 };
    let right = rect.right() - if compact { 10.0 } else { 14.0 };
    let y = rect.center().y - if compact { 11.0 } else { 18.0 };
    let color = if active { accent } else { t.secondary };
    icon(
        p,
        pos2(left + 8.0, y),
        if peak {
            icons::CHART_LINE_UP
        } else {
            icons::BELL
        },
        16.0,
        color,
    );
    p.text(
        pos2(left + 22.0, y),
        Align2::LEFT_CENTER,
        if peak { "峰值快照" } else { "触发快照" },
        strong(13.5),
        color,
    );
    let clock = if event.start.date_naive() != event.last_high.date_naive() {
        point.wall_at.format("%m-%d %T").to_string()
    } else {
        point.time()
    };
    p.text(
        pos2(right, y),
        Align2::RIGHT_CENTER,
        clock,
        FontId::monospace(12.5),
        t.muted,
    );
    let y = rect.center().y + if compact { 10.0 } else { 14.0 };
    let small = compact || rect.width() < 245.0;
    let value = p.text(
        pos2(left, y),
        Align2::LEFT_CENTER,
        event.metric.display(point.value),
        strong(if small { 17.0 } else { 23.0 }),
        if active { accent } else { t.fg },
    );
    if event.scope == Scope::Group {
        let label = format!("{} 个进程", point.members);
        let galley = p.layout_no_wrap(label, FontId::proportional(12.0), t.secondary);
        if value.right() + 4.0 + galley.size().x <= right {
            p.galley(
                pos2(right - galley.size().x, y - galley.size().y * 0.5),
                galley,
                t.secondary,
            );
        }
    }
    let mut tip = format!(
        "{}  ·  {} 个进程",
        point.wall_at.format("%Y-%m-%d %T %:z"),
        point.members
    );
    for (key, value) in report::fields(point.readings) {
        tip.push_str(&format!("\n{key}  {value}"));
    }
    if peak {
        tip.push_str("\n从开始超限算起，相同峰值保留首次采样");
    }
    click.on_hover_text(tip).clicked()
}
