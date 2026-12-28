use super::{action, icon, panel, row};
use crate::{
    model::Metrics,
    ui::{
        LiveView,
        theme::{Theme, strong},
    },
};
use egui::{
    Align2, Color32, FontId, Mesh, Painter, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Resource {
    #[default]
    Cpu,
    Memory,
    Disk,
    Network,
}

impl Resource {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "内存",
            Self::Disk => "磁盘",
            Self::Network => "网络",
        }
    }

    pub fn color(self, t: Theme) -> Color32 {
        match self {
            Self::Cpu => t.blue,
            Self::Memory => t.purple,
            Self::Disk => t.green,
            Self::Network => t.amber,
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Cpu | Self::Memory => "%",
            Self::Disk => "MB/s",
            Self::Network => "Mbps",
        }
    }

    fn value(self, metrics: Metrics) -> Option<f32> {
        match self {
            Self::Cpu => metrics.cpu_percent,
            Self::Memory => metrics.memory_percent,
            Self::Disk => metrics.disk_mb_sec,
            Self::Network => metrics.network_mbps,
        }
    }

    pub fn current(self, live: &LiveView) -> Option<f32> {
        self.value(live.history.back()?.metrics)
    }

    /// 横轴使用实际经过的秒数。刚启动或暂停过的窗口不会补造数据。
    pub fn series(self, live: &LiveView, seconds: f32) -> Vec<(f32, f32)> {
        let Some(last) = live.history.back() else {
            return Vec::new();
        };
        live.history
            .iter()
            .filter_map(|sample| {
                let age = last.at.duration_since(sample.at).as_secs_f32();
                let value = self.value(sample.metrics)?;
                (age <= seconds).then_some((age, value))
            })
            .collect()
    }

    pub fn ceiling(self, peak: f32) -> f32 {
        match self {
            Self::Cpu | Self::Memory => 100.0,
            Self::Disk | Self::Network => {
                let step = (peak / 4.0).max(0.25);
                let unit = 10.0_f32.powf(step.log10().floor());
                (step / unit).ceil() * unit * 4.0
            }
        }
    }

    pub fn format(self, value: Option<f32>) -> String {
        match value {
            Some(v) if v > 0.0 && v < 0.1 => "<0.1".into(),
            Some(v) if v >= 1000.0 => format!("{v:.0}"),
            Some(v) => format!("{v:.1}"),
            None => "—".into(),
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Cpu => "整机 CPU 使用率",
            Self::Memory => "已使用的物理内存占比",
            Self::Disk => "本机磁盘读取和写入的合计速率",
            Self::Network => "网络接口接收和发送的合计速率",
        }
    }
}

pub fn metric_cards(
    ui: &mut Ui,
    theme: Theme,
    live: &LiveView,
    selected: Option<Resource>,
) -> Option<Resource> {
    let columns = if ui.available_width() >= 660.0 { 4 } else { 2 };
    let height = if columns == 4 { 122.0 } else { 82.0 };
    let gap = 12.0;
    let bounds = row(
        ui,
        if columns == 4 {
            height
        } else {
            height * 2.0 + gap
        },
    );
    let width = (bounds.width() + gap) / columns as f32 - gap;
    let mut clicked = None;
    let p = ui.painter();
    for (index, (resource, glyph)) in [
        (Resource::Cpu, icons::CPU),
        (Resource::Memory, icons::MEMORY),
        (Resource::Disk, icons::HARD_DRIVE),
        (Resource::Network, icons::WIFI_HIGH),
    ]
    .into_iter()
    .enumerate()
    {
        let at = bounds.min
            + vec2(
                (index % columns) as f32 * (width + gap),
                (index / columns) as f32 * (height + gap),
            );
        let rect = Rect::from_min_size(at, vec2(width, height));
        let color = resource.color(theme);
        let response = action(ui, rect, ("metric", resource));
        panel(p, rect, theme);
        if Some(resource) == selected || response.hovered() || response.has_focus() {
            p.rect_stroke(rect, 12, Stroke::new(1.5, color), StrokeKind::Inside);
        }
        let y = if columns == 4 { 26.0 } else { 22.0 };
        icon(p, at + vec2(25.0, y), glyph, 20.0, color);
        p.text(
            at + vec2(43.0, y),
            Align2::LEFT_CENTER,
            resource.name(),
            strong(14.0),
            theme.secondary,
        );
        let current = resource.current(live);
        let value = resource.format(current);
        let number = p.text(
            at + vec2(16.0, y + 31.0),
            Align2::LEFT_CENTER,
            value,
            strong(if columns == 4 { 29.0 } else { 22.0 }),
            theme.fg,
        );
        p.text(
            number.right_center() + vec2(5.0, 4.0),
            Align2::LEFT_CENTER,
            resource.unit(),
            FontId::proportional(14.0),
            theme.secondary,
        );
        let plot = if columns == 4 {
            Rect::from_min_max(at + vec2(14.0, 72.0), rect.max - vec2(14.0, 10.0))
        } else {
            Rect::from_min_max(at + vec2(128.0, 27.0), rect.max - vec2(12.0, 15.0))
        };
        if plot.width() >= 50.0 {
            let data = resource.series(live, 30.0);
            let peak = data.iter().map(|p| p.1).fold(0.0, f32::max);
            let low = data.iter().map(|p| p.1).fold(peak, f32::min);
            let margin = match resource {
                Resource::Cpu | Resource::Memory => 3.0,
                _ => (peak * 0.12).max(0.05),
            };
            let span = data.first().map_or(1.0, |point| point.0.max(1.0));
            chart(
                p,
                plot,
                &data,
                span,
                (low - margin).max(0.0)..=peak + margin,
                color,
            );
        }
        if response.clicked() {
            clicked = Some(resource);
        }
        let mut tip = resource.description().to_owned();
        if current.is_none() {
            tip.push_str("\n等待有效采样，无法读取的指标显示为 —");
        }
        if selected.is_none() {
            tip.push_str("\n点击查看性能曲线");
        }
        response.on_hover_text(tip);
    }
    clicked
}

/// 折线与其下方的渐变共用采样点。暂停或漏采时断开折线。
pub fn chart(
    p: &Painter,
    rect: Rect,
    samples: &[(f32, f32)],
    seconds: f32,
    bounds: std::ops::RangeInclusive<f32>,
    color: Color32,
) {
    let (low, high) = bounds.into_inner();
    let stroke = Stroke::new(if rect.height() > 80.0 { 2.3 } else { 1.65 }, color);
    let mut points = Vec::with_capacity(samples.len());
    let mut fill = Mesh::default();
    for (i, &(age, value)) in samples.iter().enumerate() {
        let x = rect.right() - rect.width() * age / seconds;
        let height = ((value - low) / (high - low)).clamp(0.0, 1.0);
        let point = pos2(x, rect.bottom() - height * rect.height());
        if i > 0 && samples[i - 1].0 - age > 1.8 {
            p.line(std::mem::take(&mut points), stroke);
        }
        if !points.is_empty() {
            let n = 2 * i as u32;
            fill.add_triangle(n - 2, n - 1, n);
            fill.add_triangle(n, n - 1, n + 1);
        }
        points.push(point);
        fill.colored_vertex(point, color.gamma_multiply(0.25));
        fill.colored_vertex(pos2(x, rect.bottom()), Color32::TRANSPARENT);
    }
    if let Some(&end) = points.last() {
        p.add(Shape::mesh(fill));
        p.line(points, stroke);
        p.circle_filled(end, 2.5, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Sample;
    use std::time::{Duration, Instant};

    #[test]
    fn history_expires_by_elapsed_time_and_ignores_missing_values() {
        let mut live = LiveView::default();
        let start = Instant::now();
        for (seconds, cpu) in [
            (0, Some(1.0)),
            (1, Some(2.0)),
            (46, Some(3.0)),
            (60, None),
            (61, Some(4.0)),
        ] {
            live.push(Sample {
                at: start + Duration::from_secs(seconds),
                local_time: String::new(),
                metrics: Metrics {
                    cpu_percent: cpu,
                    ..Default::default()
                },
            });
        }
        assert_eq!(live.history.len(), 4);
        assert_eq!(Resource::Cpu.series(&live, 15.0), [(15.0, 3.0), (0.0, 4.0)]);
        assert_eq!(
            Resource::Cpu.series(&live, 60.0),
            [(60.0, 2.0), (15.0, 3.0), (0.0, 4.0)]
        );
        assert!(Resource::Disk.series(&live, 60.0).is_empty());
        assert!(Resource::Disk.ceiling(258.0) >= 258.0);
    }
}
