use crate::{
    model::Metrics,
    ui::{
        LiveView,
        components::{Resource, chart},
        theme::Theme,
    },
};
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Ui, pos2};

/// 数据保留原始单位，刻度与读数在绘制时按量级转换。
pub(super) struct Series {
    points: Vec<(f32, f32)>,
    pub current: Option<f32>,
    pub average: Option<f32>,
    pub peak: Option<f32>,
}

impl Series {
    pub fn new(live: &LiveView, seconds: usize, read: impl Fn(&Metrics) -> Option<f32>) -> Self {
        let points = live.series(seconds as f32, &read);
        Self {
            current: live.latest().and_then(|sample| read(&sample.metrics)),
            average: (!points.is_empty())
                .then(|| points.iter().map(|p| p.1).sum::<f32>() / points.len() as f32),
            peak: points.iter().map(|p| p.1).reduce(f32::max),
            points,
        }
    }
}

pub(super) fn reading(resource: Resource, value: Option<f32>) -> String {
    let (number, unit) = resource.formatted(value);
    format!("{number} {unit}")
}

pub(super) struct Plot<'a> {
    pub rect: Rect,
    pub label: &'a str,
    pub resource: Resource,
    pub color: Color32,
    pub data: &'a Series,
}

/// 同一鼠标位置对应同一帧采样，两条曲线各自计算纵轴范围。
pub(super) fn draw(
    ui: &Ui,
    t: Theme,
    live: &LiveView,
    seconds: usize,
    plots: &[Plot<'_>],
) -> Option<std::time::Instant> {
    let mut hovered = None;
    for (i, plot) in plots.iter().enumerate() {
        let rect = plot.rect;
        let response = ui.interact(
            rect.expand(3.0),
            ui.make_persistent_id(("plot", i)),
            Sense::click_and_drag(),
        );
        if let Some(pos) = response.hover_pos() {
            let target = ((rect.right() - pos.x) / rect.width()).clamp(0.0, 1.0) * seconds as f32;
            hovered = live
                .nearest(seconds as f32, target)
                .filter(|(age, _)| {
                    plots
                        .iter()
                        .any(|p| p.data.points.iter().any(|v| v.0 == *age))
                })
                .map(|(age, sample)| {
                    (
                        response.on_hover_cursor(egui::CursorIcon::Crosshair),
                        age,
                        sample,
                    )
                });
        }
    }
    for plot in plots {
        plot.paint(ui, t, live, seconds);
    }
    if let Some((response, age, sample)) = hovered {
        if response.clicked() || response.drag_stopped() {
            return Some(sample.at);
        }
        let mut readings = Vec::with_capacity(plots.len());
        for plot in plots {
            let x = plot.rect.right() - plot.rect.width() * age / seconds as f32;
            let value = plot.data.points.iter().find(|p| p.0 == age).map(|p| p.1);
            let p = ui.painter();
            p.vline(
                x,
                plot.rect.y_range(),
                Stroke::new(1.0, plot.color.gamma_multiply(0.8)),
            );
            if let Some(value) = value {
                let y = plot.rect.bottom() - plot.rect.height() * value / plot.ceiling();
                p.circle_filled(pos2(x, y), 5.0, t.panel);
                p.circle_filled(pos2(x, y), 3.5, plot.color);
            }
            readings.push((
                plot.color,
                format!("{}   {}", plot.label, reading(plot.resource, value)),
            ));
        }
        egui::Tooltip::for_widget(&response)
            .at_pointer()
            .gap(12.0)
            .show(|ui| {
                // 数值位数和单位实时变化时，让每个方向始终独占一行。
                ui.set_min_width(if plots.len() == 1 { 152.0 } else { 120.0 });
                ui.label(
                    egui::RichText::new(&sample.local_time)
                        .monospace()
                        .color(t.secondary),
                );
                for (color, label) in readings {
                    ui.add(egui::Label::new(egui::RichText::new(label).color(color)).extend());
                }
                ui.label(
                    egui::RichText::new("点击查看进程排行")
                        .size(12.0)
                        .color(t.muted),
                );
            });
    }
    None
}

pub(super) fn y_axis(
    p: &egui::Painter,
    t: Theme,
    rect: Rect,
    resource: Resource,
    peak: f32,
) -> f32 {
    let ceiling = resource.ceiling(peak);
    let (factor, unit) = resource.scale(peak);
    let steps = if rect.height() < 130.0 { 2 } else { 4 };
    for n in 0..=steps {
        let y = rect.bottom() - rect.height() * n as f32 / steps as f32;
        let value = ceiling * factor * n as f32 / steps as f32;
        p.hline(rect.x_range(), y, t.border());
        let label = if unit == "%" {
            format!("{value:.0}%")
        } else {
            let number = format!("{value:.2}");
            format!(
                "{} {unit}",
                number.trim_end_matches('0').trim_end_matches('.')
            )
        };
        p.text(
            pos2(rect.left() - 10.0, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(12.0),
            t.muted,
        );
    }
    ceiling
}

impl Plot<'_> {
    fn ceiling(&self) -> f32 {
        self.resource.ceiling(self.data.peak.unwrap_or_default())
    }

    fn paint(&self, ui: &Ui, t: Theme, live: &LiveView, seconds: usize) {
        let p = ui.painter();
        let rect = self.rect;
        let ceiling = y_axis(
            p,
            t,
            rect,
            self.resource,
            self.data.peak.unwrap_or_default(),
        );
        let divisions = if seconds <= 60 && rect.width() < 420.0 {
            3
        } else {
            5
        };
        for n in 0..=divisions {
            let x = rect.left() + rect.width() * n as f32 / divisions as f32;
            let age = seconds - n * seconds / divisions;
            let label = if n == divisions {
                if live.error.is_some() {
                    "中断前"
                } else if live.paused {
                    "暂停时"
                } else {
                    "现在"
                }
                .to_owned()
            } else if age >= 120 {
                format!("{} 分钟前", age / 60)
            } else {
                format!("{age} 秒前")
            };
            p.vline(x, rect.y_range(), t.border());
            p.text(
                pos2(x, rect.bottom() + 18.0),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.0),
                t.muted,
            );
        }
        chart(
            p,
            rect,
            &self.data.points,
            seconds as f32,
            0.0..=ceiling,
            self.color,
        );
        if self.data.points.is_empty() {
            let message = live.error.unwrap_or(if live.history.len() < 2 {
                "正在采集本机数据…"
            } else {
                "暂时无法获取这项指标"
            });
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(14.0),
                t.secondary,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Sample;
    use std::time::{Duration, Instant};

    #[test]
    fn stats_exclude_old_and_missing_samples_without_reusing_a_stale_current_rate() {
        let mut live = LiveView::default();
        let start = Instant::now();
        for (age, value) in [
            (18, Some(100.0)),
            (15, Some(6.0)),
            (3, None),
            (1, Some(0.0)),
            (0, None),
        ] {
            live.push(Sample {
                rankings: Default::default(),
                process_history: Default::default(),
                at: start + Duration::from_secs(18 - age),
                local_time: String::new(),
                metrics: Metrics {
                    disk_read_mb_sec: value,
                    ..Default::default()
                },
            });
        }
        let reads = Series::new(&live, 15, |m| m.disk_read_mb_sec);
        assert_eq!(reads.points, [(15.0, 6.0), (1.0, 0.0)]);
        assert_eq!(reads.current, None);
        assert_eq!(reads.average, Some(3.0));
        assert_eq!(reads.peak, Some(6.0));
        let writes = Series::new(&live, 15, |m| m.disk_write_mb_sec);
        assert!(writes.points.is_empty());
        assert_eq!(
            (writes.current, writes.average, writes.peak),
            (None, None, None)
        );
    }
}
