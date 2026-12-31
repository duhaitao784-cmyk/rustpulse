//! 提醒历史是独立的查询视图。进入历史不确认新提醒，点击记录总是先打开原始快照。
mod dialog;
mod filters;

use super::{Alert, Page, Report, Theme, records};
use crate::{
    model::alerts::{Archive, ArchiveAction},
    ui::{
        brand::Symbol,
        components::{action, header_button, heading, icon, panel, row, segment, status_chip},
        theme::strong,
    },
};
use chrono::{Local, NaiveDate};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use filters::Filters;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct History {
    pub open: bool,
    pub confirm: Option<ArchiveAction>,
    pub request: Option<ArchiveAction>,
    filters: Filters,
    date: Option<NaiveDate>,
    rows: Vec<Arc<Alert>>,
    total: usize,
    muted: usize,
    reset: bool,
}

impl History {
    pub fn on_report(&mut self, previous: &Report, next: &Report) {
        // 历史未新增且没有活动提醒时，沿用上次的搜索结果，不必每秒重查五千条。
        if previous.archive.saving
            && next.archive.saving
            && Arc::ptr_eq(&previous.archive.finished, &next.archive.finished)
            && previous
                .events
                .iter()
                .chain(&next.events)
                .all(|e| e.status != super::Status::Active)
        {
            return;
        }
        self.invalidate();
    }

    pub(super) fn invalidate(&mut self) {
        self.date = None;
        self.rows.clear();
    }

    fn rebuild(&mut self, report: &Report, today: NaiveDate) {
        self.date = Some(today);
        let query = self.filters.query.trim().to_lowercase();
        let pid = query.parse::<u32>().ok();
        self.rows = report.archive.rows(report.events.iter(), today);
        self.total = self.rows.len();
        self.rows
            .retain(|event| self.filters.matches(today, event, &query, pid));
        self.muted = self.rows.iter().filter(|event| event.origin.muted).count();
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        report: &Report,
        shortcuts: bool,
    ) -> Option<Arc<Alert>> {
        let archive = &report.archive;
        let compact = ui.available_height() < 475.0;
        let gap = if compact { 6.0 } else { 14.0 };
        self.header(ui, t, archive);
        if shortcuts
            && self.filters.query.is_empty()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.open = false;
            ui.ctx().request_repaint();
        }
        ui.add_space(gap);
        if self.filters.show(ui, t, gap, shortcuts) {
            self.reset = true;
            self.invalidate();
            ui.ctx().request_repaint();
        }
        let today = Local::now().date_naive();
        if self.date != Some(today) {
            self.rebuild(report, today);
        }
        ui.add_space(gap);
        if let Some(reason) = archive.error {
            let bar = row(ui, 25.0);
            ui.painter().text(
                bar.left_center(),
                Align2::LEFT_CENTER,
                reason,
                FontId::proportional(13.0),
                t.amber,
            );
        }
        let area = row(ui, (ui.available_height() - 2.0).max(127.0));
        panel(ui.painter(), area, t);
        let head = Rect::from_min_size(
            area.min,
            vec2(area.width(), if compact { 38.0 } else { 52.0 }),
        );
        self.summary(ui, t, head, archive);
        let mut body = Rect::from_min_max(
            head.left_bottom() + vec2(1.0, 0.0),
            area.max - vec2(1.0, if compact { 1.0 } else { 38.0 }),
        );
        let narrow = area.width() < 900.0;
        if !compact {
            let p = ui.painter();
            let at = pos2(area.left() + 24.0, body.bottom() + 19.0);
            p.hline(
                area.left() + 16.0..=area.right() - 16.0,
                body.bottom(),
                t.border(),
            );
            icon(p, at, icons::INFO, 16.0, t.muted);
            let note = if !archive.saving {
                "仅显示本次运行的记录。开启保存后，重启也能查看快照。"
            } else if narrow {
                "保留近 30 天，最多 5,000 条。点击记录查看快照。"
            } else {
                "按触发日期保留近 30 天，最多 5,000 条。点击记录对比触发与峰值快照，跨重启不保留逐秒曲线。"
            };
            p.text(
                at + vec2(16.0, 0.0),
                Align2::LEFT_CENTER,
                note,
                FontId::proportional(12.5),
                t.muted,
            );
        }
        if !narrow && body.height() > 140.0 {
            records::table_header(ui, t, &mut body);
        } else {
            ui.painter().hline(body.x_range(), body.top(), t.border());
        }
        let mut selected = None;
        if self.rows.is_empty() {
            self.empty(ui, t, body, archive);
        } else {
            let mut table = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let mut scroll = egui::ScrollArea::vertical().id_salt("archive-log");
            if std::mem::take(&mut self.reset) {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            let height = if narrow { 94.0 } else { 72.0 };
            scroll
                .min_scrolled_height(0.0)
                .auto_shrink([false, false])
                .show_rows(&mut table, height, self.rows.len(), |ui, range| {
                    for i in range {
                        let event = &self.rows[i];
                        let rect = row(ui, height);
                        // 跨会话记录没有实时编号，使用稳定的提醒实例区分交互。
                        let key = (
                            "saved-alert",
                            event.key,
                            event.trigger.wall_at,
                            event.metric,
                            event.scope,
                            i,
                        );
                        let id_ui =
                            ui.new_child(egui::UiBuilder::new().id_salt(key).max_rect(rect));
                        if records::history_row(&id_ui, t, rect, event, narrow) {
                            selected = Some(event.clone());
                        }
                    }
                });
        }
        self.dialog(ui.ctx(), t);
        selected
    }

    fn header(&mut self, ui: &mut Ui, t: Theme, archive: &Archive) {
        let (top, title) = heading(ui, "提醒历史", Symbol::Page(Page::Alerts), t);
        if top.right() - title.right() >= 374.0 {
            let (label, color) = if archive.error.is_some() {
                ("保存异常", t.amber)
            } else if archive.saving {
                ("本地保存", t.green)
            } else {
                ("仅本次运行", t.muted)
            };
            status_chip(ui.painter(), title, label, None, color);
        }
        if header_button(
            ui,
            t,
            top.translate(vec2(-126.0, 0.0)),
            "return-alerts",
            icons::ARROW_LEFT,
            "返回提醒",
            Some(t.secondary),
        )
        .clicked()
        {
            self.open = false;
            ui.ctx().request_repaint();
        }
        let (label, icon, action) = if archive.saving {
            ("已开启保存", icons::CHECK_CIRCLE, ArchiveAction::Disable)
        } else {
            ("保存历史", icons::FLOPPY_DISK, ArchiveAction::Enable)
        };
        let ink = if archive.saving { t.green } else { t.accent };
        if header_button(
            ui,
            t,
            top,
            "archive-save",
            icon,
            if archive.busy { "处理中" } else { label },
            (!archive.busy).then_some(ink),
        )
        .on_hover_text(if archive.saving {
            "关闭保存并删除本地提醒历史"
        } else {
            "在本机保存快照，重启后继续查看"
        })
        .clicked()
            && !archive.busy
        {
            self.confirm = Some(action);
            ui.ctx().request_repaint();
        }
    }

    fn summary(&mut self, ui: &Ui, t: Theme, bar: Rect, archive: &Archive) {
        let p = ui.painter();
        let count = if self.rows.len() == self.total {
            format!("共 {} 条", self.total)
        } else {
            format!("匹配 {} / {} 条", self.rows.len(), self.total)
        };
        let label = p.text(
            bar.left_center() + vec2(17.0, 0.0),
            Align2::LEFT_CENTER,
            count,
            strong(15.0),
            t.fg,
        );
        if bar.width() >= 630.0 {
            p.text(
                label.right_center() + vec2(15.0, 0.0),
                Align2::LEFT_CENTER,
                format!("静音 {} 条", self.muted),
                FontId::proportional(13.0),
                t.muted,
            );
        }
        let link = |name: &str, x, color| {
            let rect = Rect::from_center_size(bar.right_center() - vec2(x, 0.0), vec2(86.0, 30.0));
            let click = action(ui, rect, ("archive-button", name));
            if click.hovered() || click.has_focus() {
                p.rect_filled(rect, 7, t.surface);
            }
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                name,
                strong(13.0),
                color,
            );
            click.clicked()
        };
        if archive.saving && !archive.busy && self.total > 0 && link("清空历史", 55.0, t.danger)
        {
            self.confirm = Some(ArchiveAction::Clear);
            ui.ctx().request_repaint();
        }
        if self.filters != Filters::default()
            && link(
                "重置筛选",
                if archive.saving && self.total > 0 {
                    146.0
                } else {
                    55.0
                },
                t.blue,
            )
        {
            self.filters = Filters::default();
            self.date = None;
            self.reset = true;
            ui.ctx().request_repaint();
        }
    }

    fn empty(&self, ui: &Ui, t: Theme, area: Rect, archive: &Archive) {
        let (title, hint) = if self.total != 0 {
            ("没有匹配的提醒", "请修改搜索内容、日期或筛选条件")
        } else if archive.saving {
            ("暂无提醒历史", "触发提醒后，快照将在本机保留 30 天")
        } else {
            ("暂无提醒记录", "点击「保存历史」，重启后仍可查看提醒快照")
        };
        let mid = area.center();
        let p = ui.painter();
        let shift = if area.height() > 146.0 {
            icon(
                p,
                mid - vec2(0.0, 33.0),
                icons::CLOCK_COUNTER_CLOCKWISE,
                31.0,
                t.accent,
            );
            10.0
        } else {
            -12.0
        };
        p.text(
            mid + vec2(0.0, shift),
            Align2::CENTER_CENTER,
            title,
            strong(16.0),
            t.fg,
        );
        p.text(
            mid + vec2(0.0, shift + 26.0),
            Align2::CENTER_CENTER,
            hint,
            FontId::proportional(13.0),
            t.muted,
        );
    }
}
