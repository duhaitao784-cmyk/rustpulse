use super::super::plot::{reading, y_axis};
use super::Review;
use crate::{
    model::{Metrics, Sample},
    ui::{
        LiveView,
        components::{Resource, action, chart, icon, panel},
        theme::{Theme, strong},
    },
};
use egui::{Align2, Color32, CursorIcon, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::Instant;

struct Trace {
    name: String,
    color: Color32,
    points: Vec<(f32, f32)>,
}

struct Timeline {
    rect: Rect,
    span: f32,
    end: Instant,
}

impl Timeline {
    fn x(&self, sample: &Sample) -> f32 {
        let age = self.end.saturating_duration_since(sample.at).as_secs_f32();
        self.rect.right() - self.rect.width() * age / self.span
    }

    fn pick<'a>(&self, live: &'a LiveView, x: f32) -> Option<&'a Sample> {
        let target = ((self.rect.right() - x) / self.rect.width()).clamp(0.0, 1.0) * self.span;
        live.nearest(self.span, target).map(|(_, s)| s)
    }

    fn axis(&self, ui: &Ui, t: Theme, live: &LiveView, selected: &Sample) {
        let p = ui.painter();
        let rect = self.rect;
        let divisions = ((rect.width() / 100.0).floor() as usize)
            .clamp(2, 8)
            .min(self.span.ceil() as usize);
        let active = self
            .x(selected)
            .clamp(rect.left() + 15.0, rect.right() - 15.0);
        let mut last = f32::NEG_INFINITY;
        for i in 0..=divisions {
            let x = rect.left() + rect.width() * i as f32 / divisions as f32;
            let Some(sample) = self.pick(live, x) else {
                continue;
            };
            let x = self.x(sample);
            if x - last < 65.0 {
                continue;
            }
            p.vline(x, rect.y_range(), t.border());
            if (x - active).abs() > 76.0 {
                p.text(
                    pos2(x, rect.bottom() + 21.0),
                    Align2::CENTER_CENTER,
                    &sample.local_time,
                    FontId::proportional(12.0),
                    t.muted,
                );
            }
            last = x;
        }
        let badge = Rect::from_center_size(pos2(active, rect.bottom() + 21.0), vec2(74.0, 23.0));
        p.rect_filled(badge, 6, t.accent.gamma_multiply(0.16));
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            &selected.local_time,
            strong(13.0),
            t.accent,
        );
    }
}

impl Review {
    fn value(&self, resource: Resource, m: &Metrics) -> Option<f32> {
        if resource == Resource::Cpu
            && let Some(i) = self.processor
        {
            *m.logical_cpus.get(i)?
        } else {
            resource.value(m)
        }
    }

    fn traces(&self, live: &LiveView, span: f32, t: Theme) -> Vec<Trace> {
        let color = self.resource.color(t);
        let trace = |name: &str, color, read: fn(&Metrics) -> Option<f32>| Trace {
            name: name.into(),
            color,
            points: live.series(span, read),
        };
        match self.resource {
            Resource::Disk => vec![
                trace("读取", color, |m| m.disk_read_mb_sec),
                trace("写入", t.blue, |m| m.disk_write_mb_sec),
            ],
            Resource::Network => vec![
                trace("下载", color, |m| m.download_mbps),
                trace("上传", t.blue, |m| m.upload_mbps),
            ],
            resource => vec![Trace {
                name: self.processor.map_or_else(
                    || format!("{} 使用率", resource.name()),
                    |i| format!("CPU {i} 使用率"),
                ),
                color,
                points: live.series(span, |m| self.value(resource, m)),
            }],
        }
    }

    pub(super) fn timeline(&mut self, ui: &Ui, t: Theme, card: Rect, live: &LiveView) {
        let p = ui.painter();
        panel(p, card, t);
        let narrow = card.width() < 690.0;
        let short = card.height() < 255.0;
        let header = if narrow && !short { 70.0 } else { 58.0 };
        let (above, below) = if short { (44.0, 36.0) } else { (52.0, 43.0) };
        let transfer = matches!(self.resource, Resource::Disk | Resource::Network);
        let rect = Rect::from_min_max(
            card.min + vec2(if transfer { 90.0 } else { 60.0 }, header + above),
            card.max - vec2(42.0, below),
        );
        let (first, last) = (live.history.front().unwrap(), live.history.back().unwrap());
        // 未积满十分钟时只铺开实际记录过的时间段，不补零、也不拉直漏采区间。
        let span = live.age(first.at).max(1.0);
        let scale = Timeline {
            rect,
            span,
            end: last.at,
        };
        let response = ui
            .interact(
                rect.expand(3.0),
                ui.make_persistent_id("history-plot"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Crosshair);
        let hovered = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos())
            .and_then(|pos| scale.pick(live, pos.x));
        if (response.clicked() || response.dragged() || response.drag_stopped())
            && let Some(target) = hovered
        {
            self.select(ui, target.at);
        }
        let tabs = Rect::from_min_size(card.min, vec2(card.width(), header));
        self.tabs(ui, t, tabs, live);
        let traces = self.traces(live, span, t);
        self.legend(ui, t, tabs, live, &traces);

        let selected = self.sample(live);
        let peak = traces
            .iter()
            .flat_map(|v| v.points.iter())
            .fold(0.0_f32, |v, p| v.max(p.1));
        let ceiling = y_axis(p, t, rect, self.resource, peak);
        scale.axis(ui, t, live, selected);
        for trace in &traces {
            chart(p, rect, &trace.points, span, 0.0..=ceiling, trace.color);
        }
        if traces.iter().all(|trace| trace.points.is_empty()) {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "这段时间没有有效读数",
                FontId::proportional(14.0),
                t.secondary,
            );
        }
        let x = scale.x(selected);
        p.vline(x, rect.y_range(), Stroke::new(1.5, t.accent));
        let age = live.age(selected.at);
        for trace in &traces {
            if let Some(&(_, value)) = trace.points.iter().find(|(a, _)| *a == age) {
                let at = pos2(x, rect.bottom() - rect.height() * value / ceiling);
                p.circle_filled(at, 6.0, t.panel);
                p.circle_filled(at, 4.0, trace.color);
            }
        }
        if let Some(sample) = hovered {
            if sample.at != selected.at && !response.dragged() {
                p.vline(scale.x(sample), rect.y_range(), Stroke::new(1.0, t.muted));
                response.on_hover_text(format!(
                    "{}    CPU {}    内存 {}\n点击或拖动查看当时的进程排行",
                    sample.local_time,
                    reading(Resource::Cpu, sample.metrics.cpu_percent),
                    reading(Resource::Memory, sample.metrics.memory.map(|m| m.percent()))
                ));
            }
        } else if response.hovered() {
            response.on_hover_text("此时段没有采样记录");
        }
    }

    fn tabs(&mut self, ui: &Ui, t: Theme, bounds: Rect, live: &LiveView) {
        let p = ui.painter();
        let compact = bounds.width() < 690.0;
        p.hline(bounds.x_range(), bounds.bottom(), t.border());
        let width = (bounds.width() - 16.0) / 4.0;
        let items = [
            (Resource::Cpu, icons::CPU),
            (Resource::Memory, icons::MEMORY),
            (Resource::Disk, icons::HARD_DRIVE),
            (Resource::Network, icons::WIFI_HIGH),
        ];
        for (i, (resource, glyph)) in items.into_iter().enumerate() {
            let rect = Rect::from_min_size(
                bounds.min + vec2(10.0 + i as f32 * width, 8.0),
                vec2(width - 4.0, bounds.height() - 16.0),
            );
            let color = resource.color(t);
            let active = self.resource == resource;
            let click = action(ui, rect, ("review-tab", resource));
            if active || click.hovered() || click.has_focus() {
                p.rect_filled(
                    rect,
                    8,
                    if active {
                        color.gamma_multiply(0.13)
                    } else {
                        t.surface
                    },
                );
            }
            let label = if resource == Resource::Cpu
                && let Some(i) = self.processor
            {
                format!("CPU {i}")
            } else {
                resource.name().to_owned()
            };
            let left = if compact {
                rect.center() - vec2(21.0, 11.0)
            } else {
                rect.left_center() + vec2(19.0, 0.0)
            };
            icon(p, left, glyph, 18.0, color);
            p.text(
                left + vec2(15.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                strong(14.0),
                if active { color } else { t.secondary },
            );
            let (at, anchor) = if compact {
                (rect.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER)
            } else {
                (rect.right_center() - vec2(13.0, 0.0), Align2::RIGHT_CENTER)
            };
            let value = self.value(resource, &self.sample(live).metrics);
            let text = reading(resource, value);
            let size = if compact {
                13.0
            } else if width < 205.0 {
                15.0
            } else {
                17.0
            };
            p.text(
                at,
                anchor,
                text,
                strong(size),
                if active { color } else { t.fg },
            );
            let tip = match resource {
                Resource::Cpu if self.processor.is_some() => "点击查看整机 CPU 曲线",
                Resource::Cpu => "整机 CPU 使用率",
                Resource::Memory => "物理内存使用率",
                Resource::Disk => "磁盘读写合计，曲线分方向显示",
                Resource::Network => "网络上下行合计，曲线分方向显示",
            };
            if click.on_hover_text(tip).clicked() {
                self.resource = resource;
                self.processor = None;
                ui.ctx().request_repaint();
            }
        }
    }

    fn legend(&mut self, ui: &Ui, t: Theme, tabs: Rect, live: &LiveView, traces: &[Trace]) {
        let p = ui.painter();
        let y = tabs.bottom() + 23.0;
        let mut left = tabs.left() + 24.0;
        let age = live.age(self.at);
        for trace in traces {
            p.circle_filled(pos2(left, y), 4.0, trace.color);
            let value = trace.points.iter().find(|v| v.0 == age).map(|v| v.1);
            let label = if traces.len() == 1 {
                trace.name.clone()
            } else {
                format!("{}  {}", trace.name, reading(self.resource, value))
            };
            let extent = p.text(
                pos2(left + 11.0, y),
                Align2::LEFT_CENTER,
                label,
                strong(13.0),
                t.secondary,
            );
            left = extent.right() + 23.0;
        }
        let best = live
            .history
            .iter()
            .filter_map(|s| Some((s.at, self.value(self.resource, &s.metrics)?)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let right = tabs.right() - 18.0;
        let mut edge = right;
        if let Some((at, peak)) = best {
            let bounds = Rect::from_center_size(pos2(right - 49.0, y), vec2(98.0, 28.0));
            let click = action(ui, bounds, "review-peak")
                .on_hover_text("跳到最高读数。磁盘和网络按两个方向的合计速率计算");
            let color = self.resource.color(t);
            p.rect_filled(
                bounds,
                7,
                if click.hovered() || click.has_focus() {
                    color.gamma_multiply(0.16)
                } else {
                    t.surface
                },
            );
            icon(
                p,
                bounds.left_center() + vec2(16.0, 0.0),
                icons::CHART_LINE_UP,
                17.0,
                color,
            );
            p.text(
                bounds.center() + vec2(10.0, 0.0),
                Align2::CENTER_CENTER,
                "定位峰值",
                strong(13.0),
                color,
            );
            if click.clicked() {
                self.select(ui, at);
            }
            edge = bounds.left() - 12.0;
            if edge - left >= 154.0 {
                let label = if traces.len() == 2 {
                    "合计峰值"
                } else {
                    "峰值"
                };
                let peak = p.text(
                    pos2(edge, y),
                    Align2::RIGHT_CENTER,
                    format!("{label}  {}", reading(self.resource, Some(peak))),
                    FontId::proportional(13.0),
                    t.secondary,
                );
                edge = peak.left() - 20.0;
            }
        }
        if edge - left > 250.0 {
            p.text(
                pos2((edge + left) / 2.0, y),
                Align2::CENTER_CENTER,
                "点击或拖动曲线  ·  ← → 逐点查看",
                FontId::proportional(13.0),
                t.muted,
            );
        }
    }
}
