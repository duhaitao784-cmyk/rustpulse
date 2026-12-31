mod plot;
mod ranking;
mod replay;
mod review;
pub use replay::Replay;
mod scope;
mod series;

use super::{ActionError, Intent, Panel, dialogs::secondary};
use crate::{
    model::{
        ProcessKey,
        history::WINDOW,
        process_history::{self, SamplePoint as Point},
    },
    ui::{
        LiveView,
        components::{Overview, modal, row, segment},
        theme::{Theme, serif, strong},
    },
};
use egui::{Align2, Context, FontId, Rect, Ui, pos2, vec2};
use series::{Metric, Series};
use std::{collections::VecDeque, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Single,
    Group,
}

/// 只读回溯和实时窗口共用曲线与读数，历史记录没有实时进程的操作入口。
struct Dialog<'a> {
    key: ProcessKey,
    name: &'a str,
    status: (&'static str, egui::Color32),
    source: Source<'a>,
}

enum Source<'a> {
    Live {
        hint: &'a str,
        details_enabled: bool,
    },
    Replay {
        mark: Option<Instant>,
    },
    Member {
        at: Instant,
    },
}

pub(super) struct History {
    pub(super) scope: Scope,
    samples: Vec<Point>,
    checked: Option<Instant>,
    metric: Metric,
    seconds: u64,
    frames: VecDeque<review::Recorded>,
    review: Option<review::Review>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            scope: Scope::Single,
            samples: Vec::new(),
            checked: None,
            metric: Metric::Cpu,
            seconds: 60,
            frames: VecDeque::new(),
            review: None,
        }
    }
}

impl History {
    /// 打开时回填已有历史，之后只查询新帧。进程退出后保留弹窗中最后一段数据。
    pub(super) fn sync(&mut self, live: &LiveView, key: ProcessKey) {
        let Some(last) = live.history.back() else {
            return;
        };
        if key.started.is_none() || self.checked == Some(last.at) || self.review.is_some() {
            return;
        }
        self.samples
            .extend(process_history::points(&live.history, key, self.checked));
        if let Some(latest) = self.samples.last().map(|s| s.at)
            && Some(latest) > self.checked
        {
            let expired = self
                .samples
                .partition_point(|s| latest.duration_since(s.at) > WINDOW);
            self.samples.drain(..expired);
            self.retain_frames(live, Some(latest));
        }
        self.checked = Some(last.at);
    }

    fn window(&self) -> &[Point] {
        let Some(last) = self.samples.last() else {
            return &[];
        };
        let span = std::time::Duration::from_secs(self.seconds);
        let start = self
            .samples
            .partition_point(|s| last.at.duration_since(s.at) > span);
        &self.samples[start..]
    }

    fn tabs(&mut self, ui: &mut Ui, t: Theme, compact: bool, seconds: u64, mark: Option<Instant>) {
        let tiny = self.review.is_some() && ui.ctx().content_rect().height() < 440.0;
        let strip = Overview::new(
            ui,
            t,
            4,
            1,
            if tiny {
                32.0
            } else if compact {
                55.0
            } else {
                99.0
            },
        );
        let p = ui.painter();
        let point = mark
            .and_then(|at| self.window().iter().find(|s| s.at == at))
            .or_else(|| self.samples.last());
        let mut selected = self.metric;
        for (i, metric) in Metric::ALL.into_iter().enumerate() {
            let color = metric.color(t);
            let active = self.metric == metric;
            let click = strip.item(ui, i, ("process-metric", metric), active.then_some(color));
            let rect = click.rect;
            let x = rect.center().x;
            p.text(
                pos2(x, rect.top() + if compact { 16.0 } else { 21.0 }),
                Align2::CENTER_CENTER,
                metric.label(),
                strong(13.0),
                if active { color } else { t.secondary },
            );
            if !tiny {
                let current = point.map_or_else(
                    || metric.format(None),
                    |s| metric.reading(s, self.scope).formatted(),
                );
                p.text(
                    pos2(x, rect.top() + if compact { 36.0 } else { 45.0 }),
                    Align2::CENTER_CENTER,
                    current,
                    strong(if compact || rect.width() < 138.0 {
                        14.0
                    } else {
                        17.0
                    }),
                    color,
                );
            }
            if !compact {
                let area =
                    Rect::from_min_max(rect.min + vec2(15.0, 64.0), rect.max - vec2(15.0, 13.0));
                let data = Series::new(metric, self.window(), self.scope);
                data.draw(p, area, seconds, color);
            }
            if click.on_hover_text(metric.hint(self.scope)).clicked() {
                selected = metric;
                ui.ctx().request_repaint();
            }
        }
        self.metric = selected;
    }

    fn toolbar(&mut self, ui: &mut Ui, t: Theme, replay: bool) -> Option<Instant> {
        let bar = row(ui, 34.0);
        let p = ui.painter();
        let color = self.metric.color(t);
        p.circle_filled(bar.left_center() + vec2(5.0, 0.0), 4.0, color);
        p.text(
            bar.left_center() + vec2(17.0, 0.0),
            Align2::LEFT_CENTER,
            self.metric.title(),
            strong(16.0),
            t.fg,
        );
        let mut right = bar.right() - 3.0;
        p.rect_filled(
            Rect::from_min_size(
                bar.right_top() - vec2(244.0, 0.0),
                vec2(244.0, bar.height()),
            ),
            9,
            t.rail,
        );
        for (duration, label) in [
            (WINDOW.as_secs(), if replay { "全部" } else { "10 分钟" }),
            (60, "60 秒"),
            (30, "30 秒"),
            (15, "15 秒"),
        ] {
            let width = if duration > 60 { 70.0 } else { 56.0 };
            let rect = Rect::from_center_size(
                pos2(right - width / 2.0, bar.center().y),
                vec2(width, 28.0),
            );
            let click = segment(
                ui,
                t,
                rect,
                ("process-duration", duration),
                label,
                (duration == self.seconds).then_some(color),
            );
            if click.clicked() {
                self.seconds = duration;
                ui.ctx().request_repaint();
            }
            right -= width;
        }
        if self.scope == Scope::Group {
            let peak = review::peak(self.window(), self.metric);
            let area =
                Rect::from_center_size(bar.left_center() + vec2(154.0, 0.0), vec2(94.0, 28.0));
            let hint = if peak.is_some() {
                "查看当前时段的整组最高读数和成员排行，同值定位到最近一次"
            } else {
                "当前时段没有有效读数，可单击曲线查看成员"
            };
            if ranking::button(
                ui,
                t,
                area,
                egui_phosphor::regular::CHART_LINE_UP,
                "定位峰值",
                peak.map(|_| color),
            )
            .on_hover_text(hint)
            .clicked()
            {
                return peak;
            }
        }
        None
    }
}

pub(super) fn show(ctx: &Context, t: Theme, target: &mut Panel, live: &LiveView) -> Option<Intent> {
    let (label, color, hint) = if target.process.key.started.is_none() {
        ("未记录", t.muted, "未记录此进程的历史")
    } else if target.unavailable == Some(ActionError::Gone) {
        ("已退出", t.muted, "已保留退出前的采样")
    } else if target.unavailable.is_some() {
        ("身份待核实", t.amber, "等待核实进程启动时间")
    } else if live.error.is_some() {
        ("采集中断", t.amber, "采集中断，等待恢复")
    } else if live.paused {
        ("已暂停刷新", t.amber, "悬停曲线查看四项读数")
    } else {
        ("实时", t.green, "悬停曲线查看四项读数")
    };
    let dialog = Dialog {
        key: target.process.key,
        name: &target.process.name,
        status: (label, color),
        source: Source::Live {
            hint,
            details_enabled: live.error.is_none(),
        },
    };
    dialog.show(ctx, t, &mut target.history)
}

impl Dialog<'_> {
    fn show(&self, ctx: &Context, t: Theme, history: &mut History) -> Option<Intent> {
        if let Some(review) = &mut history.review
            && review.showing_detail(ctx, t)
        {
            return None;
        }
        let next = self.draw(ctx, t, history);
        if matches!(next, Some(Intent::Close)) && history.back_to_curve() {
            ctx.request_repaint();
            return None;
        }
        next
    }

    fn draw(&self, ctx: &Context, t: Theme, history: &mut History) -> Option<Intent> {
        let bounds = ctx.content_rect();
        let compact = bounds.height() < 540.0;
        let reviewing = history.review.is_some();
        let margin = if compact { 13 } else { 22 };
        let response = modal(ctx, t, "process-history", margin).show(ctx, |ui| {
            ui.set_width((bounds.width() - 64.0).min(696.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            let gap = if compact { 4.0 } else { 12.0 };
            let top = ui.cursor().top();
            self.heading(ui, t, reviewing);
            ui.add_space(gap);
            let mark = match self.source {
                Source::Replay { mark } => mark,
                Source::Member { at } => Some(at),
                Source::Live { .. } => None,
            };
            let mut pick = None;
            if !reviewing
                && self.key.started.is_some()
                && !matches!(self.source, Source::Member { .. })
            {
                pick = history.scope_switch(ui, t, compact, mark);
                ui.add_space(gap);
            }
            let replay = !matches!(self.source, Source::Live { .. });
            history.tabs(
                ui,
                t,
                compact || reviewing,
                history.plot_seconds(replay),
                history.review.as_ref().map(|r| r.at).or(mark),
            );
            ui.add_space(gap);
            pick = history.toolbar(ui, t, replay).or(pick);
            if reviewing {
                if let Some(at) = pick.take() {
                    history.select(ctx, self.key, at);
                }
                history.navigate(ctx, self.key);
            }
            let footer = if compact { 31.0 } else { 36.0 };
            let room = bounds.height().min(890.0)
                - 2.0 * (f32::from(margin) + 1.0)
                - (ui.cursor().top() - top)
                - footer
                - gap
                - if compact { 12.0 } else { 24.0 };
            let height = if reviewing {
                (room * 0.43).clamp(78.0, 275.0)
            } else if compact {
                (bounds.height() - 263.0).clamp(96.0, 226.0)
            } else {
                (bounds.height() - 384.0).clamp(156.0, 318.0)
            };
            let area = row(ui, height);
            let data = Series::new(history.metric, history.window(), history.scope);
            let selected = history.review.as_ref().map(|r| r.at).or(mark);
            pick = plot::show(
                ui,
                t,
                area,
                &data,
                history.plot_seconds(replay),
                plot::Cursor {
                    verified: self.key.started.is_some(),
                    mark: selected,
                    reviewing,
                },
            )
            .or(pick);
            if reviewing {
                history.table(ui, t, room - height, self.key);
            } else {
                let stats = row(ui, if compact { 29.0 } else { 40.0 });
                data.summary(ui.painter(), stats, t);
                ui.painter()
                    .hline(stats.x_range(), stats.bottom(), t.border());
            }
            ui.add_space(gap);
            let next = self.footer(ui, t, history, footer);
            if let Some(at) = pick {
                history.select(ctx, self.key, at);
            }
            next
        });
        if response.should_close() {
            Some(Intent::Close)
        } else {
            response.inner
        }
    }

    fn footer(&self, ui: &mut Ui, t: Theme, history: &History, height: f32) -> Option<Intent> {
        let mut next = None;
        let mut details = None;
        let (hint, back) = if history.review.is_some() {
            (
                "← → 逐点查看  ·  单击成员查看性能历史".to_owned(),
                "返回曲线",
            )
        } else {
            match self.source {
                Source::Live {
                    hint,
                    details_enabled,
                } => {
                    details = Some(details_enabled);
                    let hint = if history.scope == Scope::Group
                        && !history.samples.is_empty()
                        && details_enabled
                    {
                        "单击曲线查看成员排行"
                    } else {
                        hint
                    };
                    (hint.to_owned(), "关闭")
                }
                Source::Replay { mark } => (history.replay_hint(mark), "关闭"),
                Source::Member { at } => (history.replay_hint(Some(at)), "返回排行"),
            }
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let width = if details.is_some() { 224.0 } else { 112.0 };
            let rect = ui
                .allocate_space(vec2(ui.available_width() - width, height))
                .1;
            ui.painter().text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                hint,
                FontId::proportional(13.0),
                t.muted,
            );
            if let Some(enabled) = details
                && ui
                    .add_enabled(
                        enabled,
                        secondary(t, "进程详情").min_size(vec2(104.0, height)),
                    )
                    .clicked()
            {
                next = Some(Intent::Details);
            }
            if ui.add_sized([100.0, height], secondary(t, back)).clicked() {
                next = Some(Intent::Close);
            }
        });
        next
    }

    fn heading(&self, ui: &mut Ui, t: Theme, reviewing: bool) {
        let head = row(ui, 31.0);
        let p = ui.painter();
        let title = p.text(
            head.left_center(),
            Align2::LEFT_CENTER,
            if reviewing {
                "进程组回溯"
            } else {
                match self.source {
                    Source::Live { .. } => "性能历史",
                    Source::Replay { .. } | Source::Member { .. } => "进程回溯",
                }
            },
            serif(21.0),
            t.fg,
        );
        let (status, color) = if reviewing {
            ("已定格", t.blue)
        } else {
            self.status
        };
        let status_label = p.text(
            head.right_center(),
            Align2::RIGHT_CENTER,
            status,
            strong(13.0),
            t.secondary,
        );
        p.circle_filled(status_label.left_center() - vec2(9.0, 0.0), 3.0, color);
        let start = title.right_center() + vec2(23.0, 0.0);
        p.vline(start.x - 12.0, start.y - 9.0..=start.y + 9.0, t.border());
        let pid = format!("PID {}", self.key.pid);
        let pid = p.layout_no_wrap(pid, FontId::monospace(12.5), t.muted);
        let mut name =
            egui::text::LayoutJob::simple_singleline(self.name.to_owned(), strong(14.0), t.fg);
        name.wrap = egui::text::TextWrapping::truncate_at_width(
            status_label.left() - start.x - pid.size().x - 44.0,
        );
        let name = p.layout_job(name);
        if name.elided {
            ui.interact(
                head,
                ui.make_persistent_id("history-name"),
                egui::Sense::hover(),
            )
            .on_hover_text(self.name);
        }
        p.galley(
            start + vec2(name.size().x + 12.0, -pid.size().y / 2.0),
            pid,
            t.muted,
        );
        p.galley(start - vec2(0.0, name.size().y / 2.0), name, t.fg);
    }
}
