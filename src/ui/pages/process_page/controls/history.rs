mod plot;
mod series;

use super::{ActionError, Intent, Panel, dialogs::secondary};
use crate::{
    model::{ProcessKey, history::WINDOW, process_history::Readings},
    ui::{
        LiveView,
        components::{Overview, modal, row, segment},
        theme::{Theme, serif, strong},
    },
};
use egui::{Align2, Context, FontId, Rect, Ui, pos2, vec2};
use series::{Metric, Series};
use std::time::Instant;

struct Point {
    at: Instant,
    time: String,
    readings: Readings,
}

pub(super) struct History {
    samples: Vec<Point>,
    checked: Option<Instant>,
    metric: Metric,
    seconds: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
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
        let start = live.history.partition_point(|s| Some(s.at) <= self.checked);
        self.checked = Some(last.at);
        for sample in live.history.range(start..) {
            if let Some(readings) = sample.process_history.get(key) {
                self.samples.push(Point {
                    at: sample.at,
                    time: sample.local_time.clone(),
                    readings,
                });
            }
        }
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

    fn tabs(&mut self, ui: &mut Ui, t: Theme, compact: bool) {
        let strip = Overview::new(ui, t, 4, 1, if compact { 55.0 } else { 99.0 });
        let p = ui.painter();
        for (i, metric) in Metric::ALL.into_iter().enumerate() {
            let color = metric.color(t);
            let active = self.metric == metric;
            let click = strip.item(ui, i, ("process-metric", metric), active.then_some(color));
            let rect = click.rect;
            let current = self.samples.last().and_then(|s| metric.value(s.readings));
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
                metric.format(current),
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
                let data = Series::new(metric, self.window());
                data.draw(p, area, self.seconds, color);
            }
            if click.on_hover_text(metric.hint()).clicked() {
                self.metric = metric;
                ui.ctx().request_repaint();
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, t: Theme) {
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
            (WINDOW.as_secs(), "10 分钟"),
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
    let bounds = ctx.content_rect();
    let compact = bounds.height() < 540.0;
    let response =
        modal(ctx, t, "process-history", if compact { 13 } else { 22 }).show(ctx, |ui| {
            ui.set_width((bounds.width() - 64.0).min(696.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            let gap = if compact { 6.0 } else { 14.0 };
            heading(ui, t, target, live);
            let history = &mut target.history;
            ui.add_space(gap);
            history.tabs(ui, t, compact);
            ui.add_space(gap);
            history.toolbar(ui, t);
            let height = if compact {
                (bounds.height() - 235.0).clamp(106.0, 204.0)
            } else {
                (bounds.height() - 352.0).clamp(156.0, 265.0)
            };
            let area = row(ui, height);
            let data = Series::new(history.metric, history.window());
            plot::show(
                ui,
                t,
                area,
                &data,
                history.seconds,
                target.process.key.started.is_some(),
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
                let hint = if target.process.key.started.is_none() {
                    "未记录此进程的历史"
                } else if target.unavailable == Some(ActionError::Gone) {
                    "已保留退出前的采样"
                } else if target.unavailable.is_some() {
                    "等待核实进程启动时间"
                } else if live.error.is_some() {
                    "采集中断，等待恢复"
                } else {
                    "悬停曲线查看四项读数"
                };
                let rect = ui
                    .allocate_space(vec2(ui.available_width() - 224.0, height))
                    .1;
                ui.painter().text(
                    rect.left_center(),
                    Align2::LEFT_CENTER,
                    hint,
                    FontId::proportional(13.0),
                    t.muted,
                );
                if ui
                    .add_enabled(
                        live.error.is_none(),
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

fn heading(ui: &mut Ui, t: Theme, target: &Panel, live: &LiveView) {
    let head = row(ui, 31.0);
    let p = ui.painter();
    let title = p.text(
        head.left_center(),
        Align2::LEFT_CENTER,
        "性能历史",
        serif(21.0),
        t.fg,
    );
    let (status, color) = if target.process.key.started.is_none() {
        ("未记录", t.muted)
    } else if target.unavailable == Some(ActionError::Gone) {
        ("已退出", t.muted)
    } else if target.unavailable.is_some() {
        ("身份待核实", t.amber)
    } else if live.error.is_some() {
        ("采集中断", t.amber)
    } else if live.paused {
        ("已暂停刷新", t.amber)
    } else {
        ("实时", t.green)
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
    let pid = format!("PID {}", target.process.key.pid);
    let pid = p.layout_no_wrap(pid, FontId::monospace(12.5), t.muted);
    let mut name =
        egui::text::LayoutJob::simple_singleline(target.process.name.clone(), strong(14.0), t.fg);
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
        .on_hover_text(&target.process.name);
    }
    p.galley(
        start + vec2(name.size().x + 12.0, -pid.size().y / 2.0),
        pid,
        t.muted,
    );
    p.galley(start - vec2(0.0, name.size().y / 2.0), name, t.fg);
}
