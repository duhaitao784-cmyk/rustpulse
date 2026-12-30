mod editor;
mod records;
mod toast;

use super::Page;
use crate::{
    model::alerts::{Alert, Leader, Metric, Report, Rules, Status},
    ui::{
        components::{action, icon, page_title, panel, row},
        theme::{Theme, strong},
    },
};
use editor::Editor;
use egui::{Align2, Color32, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::Instant;

#[derive(Default)]
pub struct AlertsPage {
    pub report: Report,
    pub issue: Option<&'static str>,
    seen: u64,
    toast: Option<toast::Toast>,
    editor: Option<Editor>,
    filter: records::Filter,
    scroll_to_latest: bool,
    scrolled: bool,
}

impl AlertsPage {
    pub fn update(&mut self, report: Report) {
        // 后台累积的已结束提醒可能已超过保留数量，使用仍能查看的最新记录。
        if let Some(event) = report.events.first()
            && event.id > self.report.last_id
        {
            self.toast = Some(toast::Toast::new(event));
        }
        self.report = report;
    }

    pub fn unread(&self) -> u64 {
        self.report.last_id.saturating_sub(self.seen)
    }

    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn reveal_latest(&mut self) {
        self.filter = records::Filter::All;
        self.scroll_to_latest = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        paused: bool,
        unobscured: bool,
    ) -> Option<(Metric, Instant)> {
        let wide = ui.available_width() >= 738.0;
        let small = ui.available_height() < if wide { 420.0 } else { 610.0 };
        let gap = if small { 6.0 } else { 18.0 };
        let (top, title) = page_title(ui, Page::Alerts.title(), t);
        self.header(ui, t, top, title);
        if let Some(message) = self.report.error.or(self.issue) {
            let info = row(ui, 31.0);
            ui.painter().text(
                info.left_center(),
                Align2::LEFT_CENTER,
                message,
                FontId::proportional(13.0),
                t.amber,
            );
        }
        ui.add_space(gap);
        let height = if small { 40.0 } else { 157.0 };
        let (cpu, memory) = if wide && !small {
            let both = row(ui, height);
            let mid = both.center().x;
            (
                Rect::from_min_max(both.min, pos2(mid - 8.0, both.bottom())),
                Rect::from_min_max(pos2(mid + 8.0, both.top()), both.max),
            )
        } else {
            let cpu = row(ui, height);
            ui.add_space(if small { 6.0 } else { 8.0 });
            (cpu, row(ui, height))
        };
        for (area, metric) in [(cpu, Metric::Cpu), (memory, Metric::Memory)] {
            self.card(ui, t, area, metric, small);
        }
        ui.add_space(gap);
        let review = self.records(ui, t, paused);
        // 查看已结束的提醒或向下翻阅时，用浮层提示新消息，不代替用户切换筛选。
        if self.unread() > 0
            && unobscured
            && !self.editing()
            && !self.scrolled
            && ui.input(|i| i.focused)
            && self
                .report
                .events
                .iter()
                .take_while(|e| e.id > self.seen)
                .all(|e| self.filter.includes(e.status))
        {
            self.seen = self.report.last_id;
            self.toast = None;
        }
        review
    }

    fn header(&mut self, ui: &Ui, t: Theme, top: Rect, title: Rect) {
        let p = ui.painter();
        let rules = self.report.rules;
        let (state, fg) = if self.report.error.is_some() {
            ("采集异常", t.danger)
        } else if !rules.cpu_enabled && !rules.memory_enabled {
            ("已关闭", t.muted)
        } else if self.report.at.is_none() {
            ("等待采样", t.muted)
        } else {
            ("检测中", t.green)
        };
        let badge =
            Rect::from_center_size(title.right_center() + vec2(53.0, 1.0), vec2(84.0, 28.0));
        p.rect_filled(badge, 7, fg.gamma_multiply(0.1));
        p.circle_filled(badge.left_center() + vec2(13.0, 0.0), 3.0, fg);
        p.text(
            badge.center() + vec2(6.0, 0.0),
            Align2::CENTER_CENTER,
            state,
            strong(13.0),
            fg,
        );
        if top.width() >= 645.0 {
            let mode = if rules.desktop {
                "后台系统通知已开启"
            } else {
                "仅应用内提醒"
            };
            let time = self.report.time.as_deref().unwrap_or("—");
            let details = p.text(
                top.right_center() - vec2(132.0, 0.0),
                Align2::RIGHT_CENTER,
                format!("{mode}    ·    {time}"),
                FontId::proportional(13.0),
                t.muted,
            );
            let glyph = if rules.desktop {
                icons::DESKTOP
            } else {
                icons::BELL_SIMPLE
            };
            icon(
                p,
                details.left_center() - vec2(15.0, 0.0),
                glyph,
                17.0,
                t.muted,
            );
        }
        let button =
            Rect::from_center_size(top.right_center() - vec2(55.0, 0.0), vec2(110.0, 35.0));
        let click = action(ui, button, "alert-rules");
        p.rect_filled(
            button,
            8,
            t.accent
                .gamma_multiply(if click.hovered() || click.has_focus() {
                    0.23
                } else {
                    0.13
                }),
        );
        icon(
            p,
            button.left_center() + vec2(21.0, 0.0),
            icons::SLIDERS_HORIZONTAL,
            19.0,
            t.accent,
        );
        p.text(
            button.center() + vec2(11.0, 0.0),
            Align2::CENTER_CENTER,
            "提醒设置",
            strong(14.0),
            t.accent,
        );
        if click.clicked() {
            self.editor = Some(Editor::new(rules));
            ui.ctx().request_repaint();
        }
    }

    fn card(&self, ui: &Ui, t: Theme, area: Rect, metric: Metric, small: bool) {
        let p = ui.painter();
        panel(p, area, t);
        let rules = self.report.rules;
        let limit = metric.limit(rules);
        let leader = self.report.leaders[metric as usize].as_ref();
        let (glyph, color) = style(metric, t);
        let fg = if limit.is_some() { color } else { t.muted };
        let y = if small {
            area.center().y
        } else {
            area.top() + 28.0
        };
        let l = area.left() + 19.0;
        let r = area.right() - 19.0;
        let name = if small {
            format!("{} 最高", metric.label())
        } else {
            format!("{} 最高占用", metric.label())
        };
        icon(p, pos2(l + 10.0, y), glyph, 20.0, fg);
        p.text(
            pos2(l + 28.0, y),
            Align2::LEFT_CENTER,
            name,
            strong(15.0),
            t.fg,
        );
        let value = leader.map_or_else(|| "—".into(), |v| metric.display(v.value));
        let condition = limit.map_or_else(
            || "已关闭".into(),
            |n| {
                if small {
                    format!("≥ {}  ·  {} 秒", metric.threshold(n), rules.seconds)
                } else {
                    format!("≥ {}  ·  持续 {} 秒", metric.threshold(n), rules.seconds)
                }
            },
        );
        if small {
            p.text(
                pos2(l + 109.0, y),
                Align2::LEFT_CENTER,
                value,
                strong(14.0),
                fg,
            );
            p.text(
                pos2(r, y),
                Align2::RIGHT_CENTER,
                condition,
                FontId::proportional(12.0),
                t.secondary,
            );
            return;
        }
        let (status, state_color) = card_status(leader, rules, limit, t);
        p.circle_filled(
            pos2(
                r - p
                    .layout_no_wrap(status.clone(), FontId::proportional(13.0), state_color)
                    .size()
                    .x
                    - 10.0,
                y,
            ),
            3.0,
            state_color,
        );
        p.text(
            pos2(r, y),
            Align2::RIGHT_CENTER,
            status,
            FontId::proportional(13.0),
            state_color,
        );
        let amount = p.text(
            pos2(l, area.top() + 70.0),
            Align2::LEFT_CENTER,
            value,
            strong(if area.width() < 415.0 { 23.0 } else { 27.0 }),
            t.fg,
        );
        if let Some(leader) = leader {
            let bounds = Rect::from_min_max(
                pos2(amount.right() + 12.0, area.top() + 45.0),
                pos2(r, area.top() + 98.0),
            );
            let mut job = egui::text::LayoutJob::simple_singleline(
                leader.name.clone(),
                strong(14.0),
                t.secondary,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(bounds.width().max(1.0));
            let label = p.layout_job(job);
            p.galley(
                bounds.right_top() - vec2(label.size().x, -5.0),
                label,
                t.secondary,
            );
            p.text(
                bounds.right_bottom() - vec2(0.0, 13.0),
                Align2::RIGHT_CENTER,
                format!("PID {}", leader.pid),
                FontId::monospace(12.0),
                t.muted,
            );
            ui.interact(
                bounds,
                ui.make_persistent_id(("leader", metric)),
                egui::Sense::hover(),
            )
            .on_hover_text(format!(
                "单进程当前最高占用\n{}  ·  PID {}",
                leader.name, leader.pid
            ));
        }
        let track = Rect::from_min_size(pos2(l, area.top() + 104.0), vec2(r - l, 5.0));
        p.rect_filled(track, 3, t.line);
        if let (Some(limit), Some(leader)) = (limit, leader) {
            let fraction = (leader.value / limit).clamp(0.0, 1.0) as f32;
            let bar = Rect::from_min_size(track.min, vec2(fraction * track.width(), 5.0));
            p.rect_filled(bar, 3, if fraction >= 1.0 { state_color } else { fg });
        }
        let bottom = area.bottom() - 24.0;
        icon(p, pos2(l + 8.0, bottom), icons::TIMER, 16.0, t.muted);
        p.text(
            pos2(l + 22.0, bottom),
            Align2::LEFT_CENTER,
            "提醒条件",
            FontId::proportional(13.0),
            t.muted,
        );
        p.text(
            pos2(r, bottom),
            Align2::RIGHT_CENTER,
            condition,
            strong(13.0),
            t.secondary,
        );
    }
}

fn style(metric: Metric, t: Theme) -> (&'static str, Color32) {
    match metric {
        Metric::Cpu => (icons::CPU, t.blue),
        Metric::Memory => (icons::MEMORY, t.purple),
    }
}

fn card_status(
    leader: Option<&Leader>,
    rules: Rules,
    limit: Option<f64>,
    t: Theme,
) -> (String, Color32) {
    if limit.is_none() {
        return ("已关闭".into(), t.muted);
    }
    let Some(leader) = leader else {
        return ("暂无读数".into(), t.muted);
    };
    match leader.duration {
        Some(d) if d.as_secs() >= u64::from(rules.seconds) => {
            (format!("持续超标  {}", duration_label(d)), t.danger)
        }
        Some(d) => (
            format!("计时中  {} / {} 秒", d.as_secs(), rules.seconds),
            t.amber,
        ),
        None => ("低于阈值".to_owned(), t.green),
    }
}

fn duration_label(d: std::time::Duration) -> String {
    let s = d.as_secs();
    if s < 60 {
        format!("{s} 秒")
    } else if s < 3600 {
        format!("{} 分 {} 秒", s / 60, s % 60)
    } else {
        format!("{} 时 {} 分", s / 3600, s % 3600 / 60)
    }
}
