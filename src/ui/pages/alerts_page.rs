mod details;
mod editor;
mod history;
mod quiet;
mod records;
mod toast;

use super::{Page, ReplayRequest};
use crate::{
    model::alerts::{Alert, Leader, Limits, Metric, Report, Rules, Scope, Status},
    ui::{
        LiveView,
        components::{
            Resource, header_button, icon, icon_tile, page_title, panel, row, segment, status_chip,
        },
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
    seen_id: u64,
    toast: Option<toast::Toast>,
    quick: Option<quiet::Dialog>,
    feedback: Option<(String, Instant)>,
    editor: Option<Editor>,
    details: Option<details::Details>,
    replay: Option<ReplayRequest>,
    history: history::History,
    filter: records::Filter,
    scope: Scope,
    groups_only: bool,
    scroll_to: Option<records::ScrollTo>,
    scrolled: bool,
}

impl AlertsPage {
    pub fn update(&mut self, report: Report) {
        self.history.on_report(&self.report, &report);
        if let Some(details) = &mut self.details {
            details.update(&report);
        }
        if !report.rules.scope_enabled(Scope::Group) {
            self.scope = Scope::Single;
        } else if !report.rules.scope_enabled(Scope::Single) {
            self.scope = Scope::Group;
        }
        // 后台累积的已结束提醒可能已超过保留数量，使用仍能查看的最新记录。
        if let Some(event) = report.events.iter().find(|e| !e.origin.muted)
            && event.id > self.report.last_id
        {
            self.toast = Some(toast::Toast::new(event));
        }
        self.report = report;
    }

    pub fn unread(&self) -> u64 {
        self.report
            .last_id
            .saturating_sub(self.report.muted_count)
            .saturating_sub(self.seen)
    }

    pub fn modal_open(&self) -> bool {
        self.editor.is_some()
            || self.details.is_some()
            || self.history.confirm.is_some()
            || self.quick.is_some()
    }

    pub fn take_replay(&mut self) -> Option<ReplayRequest> {
        self.replay.take()
    }

    pub fn take_archive_action(&mut self) -> Option<crate::model::alerts::ArchiveAction> {
        self.history.request.take()
    }

    pub fn reveal_latest(&mut self) {
        self.history.open = false;
        self.filter = records::Filter::All;
        self.groups_only = false;
        if let Some(event) = self.report.events.iter().find(|e| !e.origin.muted)
            && self.report.rules.scope_enabled(event.scope)
        {
            self.scope = event.scope;
        }
        self.scroll_to = Some(records::ScrollTo::Notification);
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        live: &LiveView,
        unobscured: bool,
    ) -> Option<(Metric, Instant)> {
        let review = if self.history.open {
            let shortcuts = unobscured && !self.modal_open();
            if let Some(action) = self
                .history
                .show(ui, t, &self.report, shortcuts, self.issue)
            {
                match action {
                    history::Action::Snapshot(event) => {
                        self.details = Some(details::Details::new(&event))
                    }
                    history::Action::Rule(name, scope) => self.edit_application(name, scope),
                    history::Action::Quiet(name, scope) => {
                        self.quick = Some(quiet::Dialog::Application(name, scope))
                    }
                }
                ui.ctx().request_repaint();
            }
            None
        } else {
            self.live_alerts(ui, t, live, unobscured)
        };
        if unobscured && let Some(details) = &mut self.details {
            let end = self.report.at.unwrap_or_else(Instant::now);
            if details.show(ui.ctx(), t, end, live, &mut self.replay) {
                self.details = None;
                ui.ctx().request_repaint();
            }
        }
        review
    }

    fn live_alerts(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        live: &LiveView,
        unobscured: bool,
    ) -> Option<(Metric, Instant)> {
        let wide = ui.available_width() >= 738.0;
        let small = ui.available_height() < if wide { 420.0 } else { 610.0 };
        let (top, title) = page_title(ui, Page::Alerts, t);
        self.header(ui, t, top, title);
        let warning = self
            .report
            .error
            .or(self.issue)
            .or(self.report.archive.error);
        // 小窗口提示保存失败时，也要为一整条记录和底部的静音管理入口留出空间。
        let (height, gap) = match (small, warning.is_some()) {
            (true, true) => (35.0, 4.0),
            (true, false) => (40.0, 6.0),
            (false, _) => (157.0, 18.0),
        };
        if let Some(message) = warning {
            let info = row(ui, if small { 23.0 } else { 31.0 });
            ui.painter().text(
                info.left_center(),
                Align2::LEFT_CENTER,
                message,
                FontId::proportional(13.0),
                t.amber,
            );
        }
        ui.add_space(gap);
        let (cpu, memory) = if wide && !small {
            let both = row(ui, height);
            let mid = both.center().x;
            (
                Rect::from_min_max(both.min, pos2(mid - 8.0, both.bottom())),
                Rect::from_min_max(pos2(mid + 8.0, both.top()), both.max),
            )
        } else {
            let cpu = row(ui, height);
            ui.add_space(if small { gap } else { 8.0 });
            (cpu, row(ui, height))
        };
        for (area, metric) in [(cpu, Metric::Cpu), (memory, Metric::Memory)] {
            self.card(ui, t, area, metric, small);
        }
        ui.add_space(gap);
        let review = self.records(ui, t, live.paused);
        // 查看已结束的提醒或向下翻阅时，用浮层提示新消息，不代替用户切换筛选。
        if self.unread() > 0
            && unobscured
            && !self.modal_open()
            && !self.scrolled
            && ui.input(|i| i.focused)
            && self
                .report
                .events
                .iter()
                .take_while(|e| e.id > self.seen_id)
                .filter(|e| !e.origin.muted)
                .all(|e| self.includes(e))
        {
            self.seen_id = self.report.last_id;
            self.seen = self.report.last_id.saturating_sub(self.report.muted_count);
            self.toast = None;
        }
        review
    }

    fn header(&mut self, ui: &Ui, t: Theme, top: Rect, title: Rect) {
        let p = ui.painter();
        let rules = &self.report.rules;
        let (state, fg) = if self.report.error.is_some() {
            ("采集异常", t.danger)
        } else if !rules.enabled() {
            ("已关闭", t.muted)
        } else if self.report.at.is_none() {
            ("等待采样", t.muted)
        } else {
            ("检测中", t.green)
        };
        let both = rules.scope_enabled(Scope::Group) && rules.scope_enabled(Scope::Single);
        let compact = both && top.width() < 610.0;
        let buttons = if compact { 164.0 } else { 242.0 };
        let tab_width = if compact { 132.0 } else { 162.0 };
        let offset = buttons + if both { tab_width + 14.0 } else { 0.0 };
        if top.right() - title.right() >= offset + 123.0 {
            status_chip(p, title, state, None, fg);
        }
        if both {
            let tabs = Rect::from_center_size(
                top.right_center() - vec2(buttons + 12.0 + tab_width / 2.0, 0.0),
                vec2(tab_width, 34.0),
            );
            let width = (tab_width - 6.0) / 2.0;
            p.rect_filled(tabs, 9, t.rail);
            for (i, scope) in [Scope::Single, Scope::Group].into_iter().enumerate() {
                let area = Rect::from_min_size(
                    tabs.min + vec2(3.0 + width * i as f32, 3.0),
                    vec2(width, 28.0),
                );
                let selected = (self.scope == scope).then_some(t.accent);
                if segment(
                    ui,
                    t,
                    area,
                    ("alert-leader", scope),
                    scope.label(),
                    selected,
                )
                .on_hover_text("切换上方占用概览，两套规则仍同时检测")
                .clicked()
                {
                    self.scope = scope;
                    ui.ctx().request_repaint();
                }
            }
        }
        if top.width() >= 520.0 + offset {
            let mode = if rules.desktop {
                "后台系统通知已开启"
            } else {
                "仅应用内提醒"
            };
            let time = self.report.time.as_deref().unwrap_or("—");
            let details = p.text(
                top.right_center() - vec2(16.0 + offset, 0.0),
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
        let button = |id: &'static str, glyph: &str, label: &str, right: bool| {
            if compact {
                let area = Rect::from_center_size(
                    top.right_center() - vec2(if right { 39.0 } else { 125.0 }, 0.0),
                    vec2(78.0, 33.0),
                );
                p.rect_filled(area, 8, t.panel);
                segment(ui, t, area, id, label, None)
            } else {
                let area = top.translate(vec2(if right { 0.0 } else { -126.0 }, 0.0));
                header_button(ui, t, area, id, glyph, label, Some(t.secondary))
            }
        };
        if button(
            "alert-history",
            icons::CLOCK_COUNTER_CLOCKWISE,
            "提醒历史",
            false,
        )
        .on_hover_text("按日期和应用查询快照，管理跨重启保存")
        .clicked()
        {
            self.history.open = true;
            self.history.invalidate();
            ui.ctx().request_repaint();
        }
        if button("alert-rules", icons::SLIDERS_HORIZONTAL, "提醒设置", true).clicked() {
            self.editor = Some(Editor::new(rules.clone(), self.scope));
            ui.ctx().request_repaint();
        }
    }

    fn card(&self, ui: &Ui, t: Theme, area: Rect, metric: Metric, small: bool) {
        let p = ui.painter();
        panel(p, area, t);
        let group = self.scope == Scope::Group;
        let leaders = if group {
            &self.report.group_leaders
        } else {
            &self.report.leaders
        };
        let leader = leaders[metric as usize].as_ref();
        let effective = leader.map(|l| self.report.rules.effective(&l.name, self.scope));
        let rules =
            effective.map_or_else(|| self.report.rules.limits(self.scope), |rule| rule.limits);
        let mut origin = effective.map(|rule| rule.origin).unwrap_or_default();
        if !origin.muted
            && let Some(leader) = leader
            && let Some(snooze) =
                self.report
                    .rules
                    .snoozes
                    .find(&leader.name, self.scope, chrono::Utc::now())
        {
            origin.suppress(snooze.reason());
        }
        let limit = metric.limit(rules);
        let waiting = limit.is_none() && self.report.rules.has_custom_metric(self.scope, metric);
        let (glyph, color) = style(metric, t);
        let fg = if limit.is_some() { color } else { t.muted };
        let y = if small {
            area.center().y
        } else {
            area.top() + 28.0
        };
        let l = area.left() + 19.0;
        let r = area.right() - 19.0;
        let name = if group && (small || area.width() < 410.0) {
            format!("进程组 {}", metric.label())
        } else if group {
            format!("进程组 {} 最高占用", metric.label())
        } else if small {
            format!("{} 最高", metric.label())
        } else {
            format!("{} 最高占用", metric.label())
        };
        icon_tile(p, pos2(l + 11.0, y), glyph, 27.0, fg);
        p.text(
            pos2(l + 32.0, y),
            Align2::LEFT_CENTER,
            name,
            strong(15.0),
            t.fg,
        );
        let value = leader.map_or_else(|| "—".into(), |v| metric.display(v.value));
        let condition = limit.map_or_else(
            || {
                if waiting {
                    "等待匹配应用"
                } else {
                    "已关闭"
                }
                .into()
            },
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
                pos2(l + if group { 126.0 } else { 109.0 }, y),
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
        let (status, state_color) = if waiting {
            ("暂无读数".to_owned(), t.muted)
        } else {
            card_status(leader, rules, limit, t)
        };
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
            let id_font = FontId::monospace(12.0);
            let mut id = format!("PID {}", leader.pid);
            if group {
                let full = format!("{id}  ·  共 {} 个", leader.members);
                if p.layout_no_wrap(full.clone(), id_font.clone(), t.muted)
                    .size()
                    .x
                    <= bounds.width()
                {
                    id = full;
                }
            }
            p.text(
                bounds.right_bottom() - vec2(0.0, 13.0),
                Align2::RIGHT_CENTER,
                id,
                id_font,
                t.muted,
            );
            ui.interact(
                bounds,
                ui.make_persistent_id(("leader", metric)),
                egui::Sense::hover(),
            )
            .on_hover_text(format!(
                "{}当前最高占用\n{}  ·  PID {}{}",
                self.scope.label(),
                leader.name,
                leader.pid,
                if group {
                    let tip = if leader.covered {
                        "\n同一分支已有提醒，不再重复通知"
                    } else {
                        ""
                    };
                    format!("\n{} 个成员，包含主进程及其全部后代{tip}", leader.members)
                } else {
                    String::new()
                }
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
            if origin.custom || origin.muted {
                origin.label()
            } else if waiting {
                "应用规则"
            } else {
                "提醒条件"
            },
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
        Metric::Cpu => (icons::CPU, Resource::Cpu.color(t)),
        Metric::Memory => (icons::MEMORY, Resource::Memory.color(t)),
    }
}

fn card_status(
    leader: Option<&Leader>,
    rules: Limits,
    limit: Option<f64>,
    t: Theme,
) -> (String, Color32) {
    if limit.is_none() {
        return ("已关闭".into(), t.muted);
    }
    let Some(leader) = leader else {
        return ("暂无读数".into(), t.muted);
    };
    if leader.covered {
        return ("已合并提醒".into(), t.amber);
    }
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
