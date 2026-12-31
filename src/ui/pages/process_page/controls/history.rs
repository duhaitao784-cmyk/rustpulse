mod plot;
mod replay;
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
use std::time::Instant;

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
}

pub(super) struct History {
    pub(super) scope: Scope,
    samples: Vec<Point>,
    checked: Option<Instant>,
    metric: Metric,
    seconds: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            scope: Scope::Single,
            samples: Vec::new(),
            checked: None,
            metric: Metric::Cpu,
            seconds: 60,
        }
    }
}

impl History {
    /// 打开时回填已有历史，之后只查询新帧。进程退出后保留弹窗中最后一段数据。
    pub(super) fn sync(&mut self, live: &LiveView, key: ProcessKey) {
        let Some(last) = live.history.back() else {
            return;
        };
        if key.started.is_none() || self.checked == Some(last.at) {
            return;
        }
        self.samples
            .extend(process_history::points(&live.history, key, self.checked));
        self.checked = Some(last.at);
        if let Some(latest) = self.samples.last() {
            let expired = self
                .samples
                .partition_point(|s| latest.at.duration_since(s.at) > WINDOW);
            self.samples.drain(..expired);
        }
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

    fn tabs(&mut self, ui: &mut Ui, t: Theme, compact: bool, seconds: u64) {
        let strip = Overview::new(ui, t, 4, 1, if compact { 55.0 } else { 99.0 });
        let p = ui.painter();
        for (i, metric) in Metric::ALL.into_iter().enumerate() {
            let color = metric.color(t);
            let active = self.metric == metric;
            let click = strip.item(ui, i, ("process-metric", metric), active.then_some(color));
            let rect = click.rect;
            let current = self.samples.last().map_or_else(
                || metric.format(None),
                |s| metric.reading(s, self.scope).formatted(),
            );
            let x = rect.center().x;
            p.text(
                pos2(x, rect.top() + if compact { 16.0 } else { 21.0 }),
                Align2::CENTER_CENTER,
                metric.label(),
                strong(13.0),
                if active { color } else { t.secondary },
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
            if !compact {
                let area =
                    Rect::from_min_max(rect.min + vec2(15.0, 64.0), rect.max - vec2(15.0, 13.0));
                let data = Series::new(metric, self.window(), self.scope);
                data.draw(p, area, seconds, color);
            }
            if click.on_hover_text(metric.hint(self.scope)).clicked() {
                self.metric = metric;
                ui.ctx().request_repaint();
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, t: Theme, replay: bool) {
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
        let bounds = ctx.content_rect();
        let compact = bounds.height() < 540.0;
        let response =
            modal(ctx, t, "process-history", if compact { 13 } else { 22 }).show(ctx, |ui| {
                ui.set_width((bounds.width() - 64.0).min(696.0));
                ui.spacing_mut().item_spacing.y = 0.0;
                let gap = if compact { 4.0 } else { 12.0 };
                self.heading(ui, t);
                ui.add_space(gap);
                if self.key.started.is_some() {
                    history.scope_switch(ui, t, compact);
                    ui.add_space(gap);
                }
                let replay = matches!(self.source, Source::Replay { .. });
                history.tabs(ui, t, compact, history.plot_seconds(replay));
                ui.add_space(gap);
                history.toolbar(ui, t, replay);
                let height = if compact {
                    (bounds.height() - 263.0).clamp(96.0, 226.0)
                } else {
                    (bounds.height() - 384.0).clamp(156.0, 318.0)
                };
                let area = row(ui, height);
                let data = Series::new(history.metric, history.window(), history.scope);
                plot::show(
                    ui,
                    t,
                    area,
                    &data,
                    history.plot_seconds(replay),
                    self.key.started.is_some(),
                    match self.source {
                        Source::Replay { mark } => mark,
                        Source::Live { .. } => None,
                    },
                );
                let stats = row(ui, if compact { 29.0 } else { 40.0 });
                data.summary(ui.painter(), stats, t);
                ui.painter()
                    .hline(stats.x_range(), stats.bottom(), t.border());
                ui.add_space(gap);
                let mut next = None;
                ui.horizontal(|ui| {
                    let height = if compact { 31.0 } else { 36.0 };
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (hint, width) = match self.source {
                        Source::Live { hint, .. } => (hint.to_owned(), 224.0),
                        Source::Replay { mark } => (history.replay_hint(mark), 112.0),
                    };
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
                    if let Source::Live {
                        details_enabled, ..
                    } = self.source
                        && ui
                            .add_enabled(
                                details_enabled,
                                secondary(t, "进程详情").min_size(vec2(104.0, height)),
                            )
                            .clicked()
                    {
                        next = Some(Intent::Details);
                    }
                    if ui
                        .add_sized([100.0, height], secondary(t, "关闭"))
                        .clicked()
                    {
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

    fn heading(&self, ui: &mut Ui, t: Theme) {
        let head = row(ui, 31.0);
        let p = ui.painter();
        let title = p.text(
            head.left_center(),
            Align2::LEFT_CENTER,
            match self.source {
                Source::Live { .. } => "性能历史",
                Source::Replay { .. } => "进程回溯",
            },
            serif(21.0),
            t.fg,
        );
        let (status, color) = self.status;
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
