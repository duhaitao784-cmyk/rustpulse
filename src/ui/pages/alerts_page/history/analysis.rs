//! 有足够高度时同时展示每日趋势与排行，小窗口共用一块可切换的区域。
mod breakdown;
mod chart;
mod ranking;

use super::{Action, Focus, Scope, Theme, action, filters::tabs, icon, icons, panel, row, strong};
use crate::{
    model::alerts::{
        Metric,
        statistics::{Application, Counts, Sort, Statistics},
    },
    ui::{
        components::icon_tile,
        pages::{alerts_page::duration_label, process_page::process_icon},
    },
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};

pub(super) enum Selection {
    Records(Focus),
    Open(Action),
    Reset,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Section {
    #[default]
    Ranking,
    Trend,
    Quiet,
}

#[derive(Default)]
pub(super) struct Analysis {
    pub data: Statistics,
    pub sort: Sort,
    pub reset: bool,
    section: Section,
}

impl Analysis {
    pub fn show(&mut self, ui: &mut Ui, t: Theme, area: Rect, filtered: bool) -> Option<Selection> {
        let compact = area.height() < 350.0;
        let empty = self.data.ranking.is_empty();
        let top_h = if compact || empty {
            area.height()
        } else {
            (area.height() * 0.40 + 26.0).clamp(205.0, 292.0)
        };
        let top = Rect::from_min_size(area.min, vec2(area.width(), top_h));
        panel(ui.painter(), top, t);
        let overview_h = if compact {
            48.0
        } else if top_h < 215.0 {
            61.0
        } else {
            76.0
        };
        let overview = Rect::from_min_size(area.min, vec2(area.width(), overview_h));
        self.overview(ui, t, overview);
        let extra = if compact || empty { 0.0 } else { 37.0 };
        let line_h = if compact { 40.0 } else { 37.0 };
        let mut controls = Rect::from_min_size(
            overview.left_bottom() + vec2(0.0, extra),
            vec2(area.width(), line_h),
        );
        let plot = Rect::from_min_max(controls.left_bottom(), top.max);
        controls = controls.shrink2(vec2(if compact { 8.0 } else { 17.0 }, 0.0));
        if filtered {
            let reset =
                Rect::from_center_size(controls.right_center() - vec2(33.0, 0.0), vec2(66.0, 30.0));
            let resp = action(ui, reset, "reset-statistics");
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(reset, 6, t.surface);
            }
            ui.painter().text(
                reset.center(),
                Align2::CENTER_CENTER,
                "重置筛选",
                strong(13.0),
                t.blue,
            );
            controls.max.x -= 72.0;
            if resp.clicked() {
                return Some(Selection::Reset);
            }
        }
        if empty {
            let (title, hint) = if filtered {
                ("没有匹配的提醒", "请修改搜索内容、日期或筛选条件")
            } else {
                ("暂无提醒数据", "触发提醒后，这里会显示每日趋势和应用排行")
            };
            let mid = if filtered {
                plot.center()
            } else {
                Rect::from_min_max(overview.left_bottom(), area.max).center()
            };
            let p = ui.painter();
            if area.height() > 250.0 {
                icon(
                    p,
                    mid - vec2(0.0, 51.0),
                    icons::CHART_BAR_HORIZONTAL,
                    34.0,
                    t.muted,
                );
            }
            p.text(
                mid - vec2(0.0, 12.0),
                Align2::CENTER_CENTER,
                title,
                strong(16.0),
                t.fg,
            );
            p.text(
                mid + vec2(0.0, 14.0),
                Align2::CENTER_CENTER,
                hint,
                FontId::proportional(13.0),
                t.muted,
            );
            return None;
        }
        if compact {
            let width = if controls.width() < 365.0 {
                138.0
            } else {
                156.0
            };
            let switch = Rect::from_center_size(
                controls.left_center() + vec2(width / 2.0, 0.0),
                vec2(width, 32.0),
            );
            if tabs(
                ui,
                t,
                switch,
                "statistics-section",
                &mut self.section,
                [
                    (Section::Ranking, "排行"),
                    (Section::Trend, "趋势"),
                    (Section::Quiet, "降噪"),
                ],
            ) {
                ui.ctx().request_repaint();
            }
            controls.min.x = switch.right() + 8.0;
            if self.section == Section::Quiet {
                ui.painter().text(
                    controls.left_center() + vec2(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    "点击分类查看提醒",
                    FontId::proportional(12.5),
                    t.muted,
                );
                return self.breakdown(ui, t, plot, true);
            }
            if self.section == Section::Trend {
                chart::legend(ui, t, controls, self.data.counts);
                return chart::show(ui, t, plot, &self.data.days);
            }
            self.order(ui, t, controls);
            return self.ranking(ui, t, plot);
        }

        let breakdown = Rect::from_min_size(overview.left_bottom(), vec2(area.width(), extra));
        if let Some(choice) = self.breakdown(ui, t, breakdown, false) {
            return Some(choice);
        }
        let p = ui.painter();
        let title = p.text(
            controls.left_center(),
            Align2::LEFT_CENTER,
            "每日趋势",
            strong(15.0),
            t.fg,
        );
        controls.min.x = title.right() + 21.0;
        chart::legend(ui, t, controls, self.data.counts);
        let selected = chart::show(ui, t, plot, &self.data.days);
        let gap = if area.height() < 450.0 { 10.0 } else { 14.0 };
        let board = Rect::from_min_max(top.left_bottom() + vec2(0.0, gap), area.max);
        panel(ui.painter(), board, t);
        let line = Rect::from_min_size(
            board.min,
            vec2(
                board.width(),
                if board.height() < 205.0 { 43.0 } else { 52.0 },
            ),
        );
        let left = line.left_center() + vec2(17.0, 0.0);
        let title = ui.painter().text(
            left,
            Align2::LEFT_CENTER,
            "高频应用排行",
            strong(16.0),
            t.fg,
        );
        if board.width() > 650.0 {
            ui.painter().text(
                title.right_center() + vec2(13.0, 0.0),
                Align2::LEFT_CENTER,
                "同名应用按检测范围分别统计",
                FontId::proportional(12.5),
                t.muted,
            );
        }
        self.order(ui, t, line.shrink2(vec2(13.0, 0.0)));
        let mut body = Rect::from_min_max(line.left_bottom(), board.max);
        if board.height() > 248.0 {
            body.max.y -= 33.0;
            let p = ui.painter();
            let at = body.left_bottom() + vec2(22.0, 16.0);
            p.hline(
                body.left() + 15.0..=body.right() - 15.0,
                body.bottom(),
                t.border(),
            );
            icon(p, at, icons::INFO, 15.0, t.muted);
            let note = if body.width() >= 680.0 {
                "点击应用查看对应提醒，点击峰值打开快照。累计时长为各次超限时长之和，重叠时间会分别计入。"
            } else {
                "点击峰值查看快照。累计时长包含重叠的提醒。"
            };
            p.text(
                at + vec2(14.0, 0.0),
                Align2::LEFT_CENTER,
                note,
                FontId::proportional(12.0),
                t.muted,
            );
        }
        selected.or_else(|| self.ranking(ui, t, body))
    }

    fn order(&mut self, ui: &Ui, t: Theme, bar: Rect) {
        let width = bar
            .width()
            .min(if bar.height() <= 40.0 { 216.0 } else { 246.0 });
        let rail = Rect::from_center_size(
            bar.right_center() - vec2(width / 2.0, 0.0),
            vec2(width, 33.0),
        );
        if tabs(
            ui,
            t,
            rail,
            "history-sort",
            &mut self.sort,
            [
                (Sort::Count, "提醒次数"),
                (Sort::Total, "累计时长"),
                (Sort::Longest, "单次最长"),
            ],
        ) {
            self.data.sort(self.sort);
            self.reset = true;
            ui.ctx().request_repaint();
        }
    }

    fn overview(&self, ui: &Ui, t: Theme, area: Rect) {
        let p = ui.painter();
        let small = area.height() < 55.0;
        let show_icons = area.width() >= 735.0 && !small;
        let width = area.width() / 4.0;
        let longest = if self.data.counts.total() == 0 {
            "—".into()
        } else {
            duration_label(self.data.longest)
        };
        let fields = [
            (
                "提醒总数",
                format!("{} 次", self.data.counts.total()),
                icons::BELL_RINGING,
                t.accent,
                "按当前筛选统计留存的提醒，包括静音记录。未开启保存时仅统计本次运行的记录。",
            ),
            (
                "涉及应用",
                format!("{} 个", self.data.apps),
                icons::APP_WINDOW,
                t.blue,
                "按完整进程名去重，忽略大小写。同名的单进程和进程组算一个应用。",
            ),
            (
                "静音与冷却",
                format!("{} 次", self.data.muted),
                icons::BELL_SLASH,
                t.purple,
                "主动静音、限时静音与冷却抑制的总次数。统计依据为触发时的通知状态。",
            ),
            (
                "最长超限",
                longest,
                icons::TIMER,
                t.green,
                "单次最长持续时间。跨日提醒归入触发日，离线时间不计入。",
            ),
        ];
        for (i, (title, value, glyph, color, tip)) in fields.into_iter().enumerate() {
            let x = area.left() + i as f32 * width;
            let cell = Rect::from_min_size(pos2(x, area.top()), vec2(width, area.height()));
            if i > 0 {
                p.vline(
                    x,
                    cell.shrink(if small { 9.0 } else { 14.0 }).y_range(),
                    t.border(),
                );
            }
            let (at, align) = if show_icons {
                icon_tile(p, cell.left_center() + vec2(34.0, 0.0), glyph, 35.0, color);
                (cell.left_center() + vec2(63.0, 0.0), Align2::LEFT_CENTER)
            } else {
                (cell.center(), Align2::CENTER_CENTER)
            };
            let small_text = small || width < 144.0 || (show_icons && width < 206.0);
            let size = if small_text { 15.0 } else { 20.0 };
            p.text(
                at - vec2(0.0, if small { 10.0 } else { 12.5 }),
                align,
                title,
                FontId::proportional(if small { 11.5 } else { 13.0 }),
                t.muted,
            );
            let mut job = egui::text::LayoutJob::simple_singleline(value, strong(size), t.fg);
            job.wrap = egui::text::TextWrapping::truncate_at_width(
                width - if show_icons { 70.0 } else { 6.0 },
            );
            let label = p.layout_job(job);
            p.galley(
                align
                    .anchor_size(at + vec2(0.0, if small { 9.0 } else { 10.5 }), label.size())
                    .min,
                label,
                t.fg,
            );
            ui.interact(
                cell,
                ui.make_persistent_id(("summary-tip", i)),
                egui::Sense::hover(),
            )
            .on_hover_text(tip);
        }
        p.hline(
            area.left() + 12.0..=area.right() - 12.0,
            area.bottom(),
            t.border(),
        );
    }
}
