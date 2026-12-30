use super::{Alert, AlertsPage, Metric, Status, Theme, duration_label, style};
use crate::{
    model::{alerts::NotificationResult, history::WINDOW},
    ui::{
        components::{action, icon, panel, row},
        pages::process_page::process_icon,
        theme::strong,
    },
};
use egui::{Align2, Color32, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Filter {
    #[default]
    All,
    Active,
    Finished,
}

impl Filter {
    pub(super) fn includes(self, status: Status) -> bool {
        match self {
            Self::All => true,
            Self::Active => status == Status::Active,
            Self::Finished => status != Status::Active,
        }
    }
}

impl AlertsPage {
    pub(super) fn records(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        paused: bool,
    ) -> Option<(Metric, Instant)> {
        let narrow = ui.available_width() < 810.0;
        let header = if ui.available_height() < 250.0 {
            48.0
        } else {
            58.0
        };
        let minimum = if narrow { 185.0 } else { 200.0 };
        let area = row(ui, (ui.available_height() - 2.0).max(minimum));
        let p = ui.painter();
        panel(p, area, t);
        let l = area.left() + 18.0;
        let r = area.right() - 18.0;
        let y = area.top() + header * 0.5;
        let title = p.text(
            pos2(l, y),
            Align2::LEFT_CENTER,
            "提醒记录",
            strong(17.0),
            t.fg,
        );
        let total = self.report.events.len();
        let active = self
            .report
            .events
            .iter()
            .filter(|e| e.status == Status::Active)
            .count();
        if area.width() >= 575.0 {
            p.text(
                title.right_center() + vec2(15.0, 0.0),
                Align2::LEFT_CENTER,
                format!("共 {total} 条   ·   {active} 条持续中"),
                FontId::proportional(13.0),
                if active > 0 { t.amber } else { t.muted },
            );
        }
        let tabs = Rect::from_center_size(pos2(r - 101.0, y), vec2(202.0, 34.0));
        p.rect_filled(tabs, 8, t.bg);
        for (index, (kind, label)) in [
            (Filter::All, "全部"),
            (Filter::Active, "持续中"),
            (Filter::Finished, "已结束"),
        ]
        .into_iter()
        .enumerate()
        {
            let at = tabs.left_center() + vec2(35.0 + index as f32 * 66.0, 0.0);
            let tab = Rect::from_center_size(at, vec2(64.0, 28.0));
            let click = action(ui, tab, ("alerts-filter", kind));
            let color = if kind == self.filter {
                p.rect_filled(tab, 6, t.accent.gamma_multiply(0.15));
                t.accent
            } else if click.hovered() || click.has_focus() {
                t.fg
            } else {
                t.muted
            };
            p.text(at, Align2::CENTER_CENTER, label, strong(13.0), color);
            if click.clicked() {
                self.filter = kind;
                self.scroll_to_latest = true;
                ui.ctx().request_repaint();
            }
        }
        let entries: Vec<_> = self
            .report
            .events
            .iter()
            .filter(|e| self.filter.includes(e.status))
            .collect();
        let mut body = Rect::from_min_max(area.min + vec2(1.0, header), area.max - vec2(1.0, 39.0));
        p.hline(l..=r, body.bottom(), t.border());
        let footer = if paused {
            "检测仍在继续，回溯时将恢复实时刷新"
        } else if narrow {
            "保留本次运行中最近 100 条已结束的提醒"
        } else {
            "同一次持续超标只提醒一次。已结束的提醒保留最近 100 条，退出后清除。"
        };
        icon(
            p,
            pos2(l + 8.0, body.bottom() + 19.0),
            icons::INFO,
            16.0,
            t.muted,
        );
        p.text(
            pos2(l + 24.0, body.bottom() + 19.0),
            Align2::LEFT_CENTER,
            footer,
            FontId::proportional(12.5),
            t.muted,
        );

        if entries.is_empty() {
            self.scrolled = false;
            let disabled = !self.report.rules.cpu_enabled && !self.report.rules.memory_enabled;
            let (message, tip) = if self.report.error.is_some() {
                ("采集暂时中断", "等待读数恢复后重新计时")
            } else if disabled {
                ("资源检测已关闭", "点击「提醒设置」开启 CPU 或内存检测")
            } else if self.filter == Filter::Finished {
                ("暂无已结束的提醒", "超标结束后，对应记录会出现在这里")
            } else {
                (
                    "暂无持续高占用提醒",
                    "单个进程达到阈值并持续足够长时，会在这里提醒你",
                )
            };
            let center = body.center();
            let fg = if disabled || self.report.error.is_some() {
                t.muted
            } else {
                t.green
            };
            let compact = body.height() < 128.0;
            let at = center - vec2(0.0, if compact { 26.0 } else { 33.0 });
            p.circle_filled(
                at,
                if compact { 17.0 } else { 26.0 },
                fg.gamma_multiply(0.11),
            );
            icon(
                p,
                at,
                if disabled {
                    icons::BELL_SLASH
                } else {
                    icons::PULSE
                },
                if compact { 20.0 } else { 28.0 },
                fg,
            );
            p.text(
                center + vec2(0.0, if compact { 7.0 } else { 16.0 }),
                Align2::CENTER_CENTER,
                message,
                strong(16.0),
                t.fg,
            );
            p.text(
                center + vec2(0.0, if compact { 32.0 } else { 43.0 }),
                Align2::CENTER_CENTER,
                tip,
                FontId::proportional(13.0),
                t.muted,
            );
            return None;
        }
        if !narrow {
            let head = Rect::from_min_size(body.min, vec2(body.width(), 34.0));
            p.rect_filled(head, 0, t.surface);
            let right = head.right();
            for (x, label) in [
                (l, "进程名称"),
                (right - 598.0, "触发时间"),
                (right - 509.0, "资源"),
                (right - 414.0, "触发值"),
                (right - 304.0, "峰值"),
                (right - 206.0, "持续时间"),
                (right - 120.0, "状态"),
                (right - 46.0, "历史"),
            ] {
                p.text(
                    pos2(x, head.center().y),
                    if x == l {
                        Align2::LEFT_CENTER
                    } else {
                        Align2::CENTER_CENTER
                    },
                    label,
                    strong(12.5),
                    t.muted,
                );
            }
            body.min.y += head.height();
        } else {
            p.hline(l..=r, body.top(), t.border());
        }
        let mut table = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut open = None;
        let height = if narrow { 94.0 } else { 72.0 };
        let end = self.report.at.unwrap_or_else(Instant::now);
        let mut scroll = egui::ScrollArea::vertical().id_salt(("alert-log", self.filter));
        if std::mem::take(&mut self.scroll_to_latest) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let output = scroll
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show_rows(&mut table, height, entries.len(), |ui, range| {
                for i in range {
                    let event = entries[i];
                    let rect = row(ui, height);
                    let available = end.saturating_duration_since(event.triggered) <= WINDOW;
                    if draw_event(ui, t, rect, event, narrow, available) {
                        open = Some((event.metric, event.triggered));
                    }
                }
            });
        self.scrolled = output.state.clamped_offset().y > 1.0;
        open
    }
}

pub(super) fn status(t: Theme, state: Status) -> (&'static str, Color32) {
    match state {
        Status::Active => ("持续中", t.danger),
        Status::Recovered => ("已恢复", t.green),
        Status::Exited => ("已退出", t.muted),
        Status::Interrupted => ("采集中断", t.amber),
        Status::RuleChanged => ("规则变更", t.muted),
    }
}

fn draw_event(ui: &Ui, t: Theme, rect: Rect, event: &Alert, narrow: bool, available: bool) -> bool {
    let p = ui.painter();
    let l = rect.left() + 18.0;
    let r = rect.right();
    let y = rect.center().y;
    let (state, fg) = status(t, event.status);
    let metric = event.metric;
    let value = metric.display(event.value);
    let peak = metric.display(event.peak);
    let threshold = metric.threshold(event.limit);
    let duration = duration_label(event.duration);
    let hover = ui.interact(
        Rect::from_min_max(rect.min, rect.max - vec2(83.0, 0.0)),
        ui.make_persistent_id(("alert-event", event.id)),
        egui::Sense::hover(),
    );
    if hover.hovered() {
        p.rect_filled(rect, 0, t.surface);
    }
    let delivery = match event.notification.get() {
        Some(NotificationResult::Submitted) => {
            "\nWindows 已接收后台通知请求，横幅显示取决于系统设置。"
        }
        Some(NotificationResult::Failed) => "\n未能提交后台通知，提醒记录已保留。",
        None => "",
    };
    hover.on_hover_text(format!(
        "{}  ·  PID {}  ·  {}\n{} 触发值 {}    阈值 {}\n峰值 {}    持续 {}    {}{delivery}",
        event.name,
        event.key.pid,
        event.time,
        metric.label(),
        value,
        threshold,
        peak,
        duration,
        state
    ));
    p.hline(l..=r - 18.0, rect.bottom(), t.border());
    let (glyph, color) = process_icon(&event.name, t);
    let at = pos2(l + 16.0, if narrow { y - 22.0 } else { y });
    p.rect_filled(
        Rect::from_center_size(at, vec2(32.0, 32.0)),
        8,
        color.gamma_multiply(0.13),
    );
    icon(p, at, glyph, 20.0, color);
    let mut name =
        egui::text::LayoutJob::simple_singleline(event.name.to_string(), strong(14.0), t.fg);
    let end = r - if narrow { 170.0 } else { 649.0 };
    let start = l + 43.0;
    name.wrap = egui::text::TextWrapping::truncate_at_width((end - start).max(1.0));
    let name = p.layout_job(name);
    p.galley(pos2(start, at.y - 11.0 - name.size().y / 2.0), name, t.fg);
    let pid = if narrow {
        format!("PID {}   ·   {}", event.key.pid, event.time)
    } else {
        format!("PID {}", event.key.pid)
    };
    p.text(
        pos2(start, at.y + 11.0),
        Align2::LEFT_CENTER,
        pid,
        FontId::proportional(12.0),
        t.muted,
    );
    let (symbol, color) = style(metric, t);
    let tag = Rect::from_center_size(pos2(r - 120.0, at.y), vec2(68.0, 25.0));
    p.rect_filled(tag, 6, fg.gamma_multiply(0.12));
    p.text(tag.center(), Align2::CENTER_CENTER, state, strong(12.0), fg);
    if narrow {
        let bottom = y + 19.0;
        icon(p, pos2(l + 9.0, bottom), symbol, 17.0, color);
        p.text(
            pos2(l + 24.0, bottom),
            Align2::LEFT_CENTER,
            format!("{}  {}", metric.label(), value),
            strong(13.0),
            color,
        );
        p.text(
            pos2(l + 165.0, bottom),
            Align2::LEFT_CENTER,
            format!("阈值 {threshold}"),
            FontId::proportional(12.0),
            t.muted,
        );
        p.text(
            pos2(r - 18.0, bottom),
            Align2::RIGHT_CENTER,
            duration,
            strong(12.0),
            t.secondary,
        );
    } else {
        p.text(
            pos2(r - 598.0, y),
            Align2::CENTER_CENTER,
            &event.time,
            FontId::proportional(14.0),
            t.secondary,
        );
        icon(p, pos2(r - 530.0, y), symbol, 18.0, color);
        p.text(
            pos2(r - 502.0, y),
            Align2::CENTER_CENTER,
            metric.label(),
            strong(13.0),
            color,
        );
        p.text(
            pos2(r - 414.0, y - 10.0),
            Align2::CENTER_CENTER,
            value,
            strong(14.0),
            t.fg,
        );
        p.text(
            pos2(r - 414.0, y + 11.0),
            Align2::CENTER_CENTER,
            format!("阈值 {threshold}"),
            FontId::proportional(12.0),
            t.muted,
        );
        p.text(
            pos2(r - 304.0, y),
            Align2::CENTER_CENTER,
            peak,
            strong(14.0),
            color,
        );
        p.text(
            pos2(r - 206.0, y),
            Align2::CENTER_CENTER,
            duration,
            FontId::proportional(13.0),
            t.secondary,
        );
    }
    let button = Rect::from_center_size(pos2(r - 46.0, at.y), vec2(60.0, 29.0));
    if !available {
        p.text(
            button.center(),
            Align2::CENTER_CENTER,
            "已过期",
            FontId::proportional(12.0),
            t.muted,
        );
        return false;
    }
    let click = action(ui, button, ("alert-history", event.id))
        .on_hover_text("查看触发时刻的整机曲线与进程排行");
    if click.hovered() || click.has_focus() {
        p.rect_filled(button, 6, t.accent.gamma_multiply(0.14));
    }
    icon(
        p,
        button.center() - vec2(15.0, 0.0),
        icons::CLOCK_COUNTER_CLOCKWISE,
        16.0,
        t.accent,
    );
    p.text(
        button.center() + vec2(9.0, 0.0),
        Align2::CENTER_CENTER,
        "回溯",
        strong(13.0),
        t.accent,
    );
    click.clicked()
}
