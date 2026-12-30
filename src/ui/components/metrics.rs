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

    pub fn scale(self, value: f32) -> (f32, &'static str) {
        let units = match self {
            Resource::Disk => ["B/s", "KB/s", "MB/s", "GB/s"],
            Resource::Network => ["bps", "Kbps", "Mbps", "Gbps"],
            _ => return (1.0, "%"),
        };
        if value >= 1000.0 {
            (0.001, units[3])
        } else if value >= 1.0 || value == 0.0 {
            (1.0, units[2])
        } else if value >= 0.001 {
            (1000.0, units[1])
        } else {
            (1_000_000.0, units[0])
        }
    }

    pub fn value(self, metrics: &Metrics) -> Option<f32> {
        match self {
            Self::Cpu => metrics.cpu_percent,
            Self::Memory => Some(metrics.memory?.percent()),
            Self::Disk => Some(metrics.disk_read_mb_sec? + metrics.disk_write_mb_sec?),
            Self::Network => Some(metrics.download_mbps? + metrics.upload_mbps?),
        }
    }

    pub fn current(self, live: &LiveView) -> Option<f32> {
        self.value(&live.latest()?.metrics)
    }

    /// 横轴使用实际经过的秒数。刚启动或暂停过的窗口不会补造数据。
    pub fn series(self, live: &LiveView, seconds: f32) -> Vec<(f32, f32)> {
        live.series(seconds, |m| self.value(m))
    }

    pub fn ceiling(self, peak: f32) -> f32 {
        match self {
            Self::Cpu | Self::Memory => 100.0,
            Self::Disk | Self::Network => {
                if peak <= 0.0 {
                    return 1.0;
                }
                // 为峰值留出少量余白，使用整齐的刻度，避免低流量全挤在基线上。
                let step = peak * 1.05 / 4.0;
                let unit = 10.0_f32.powf(step.log10().floor());
                let tick = if step < 2.0 * unit {
                    unit / 4.0
                } else {
                    unit / 2.0
                };
                (step / tick).ceil() * tick * 4.0
            }
        }
    }

    pub fn formatted(self, value: Option<f32>) -> (String, &'static str) {
        let (factor, unit) = self.scale(value.unwrap_or_default());
        let number = match value.map(|v| v * factor) {
            Some(v) if v > 0.0 && v < 0.1 => "<0.1".into(),
            Some(v) if v >= 1000.0 => format!("{v:.0}"),
            Some(v) => format!("{v:.1}"),
            None => "—".into(),
        };
        (number, unit)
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
        let (value, unit) = resource.formatted(current);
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
            unit,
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
                _ => (peak * 0.12).max(0.000_001),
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

/// 折线与其下方的渐变共用采样点。漏采时断开折线。
pub fn chart(
    p: &Painter,
    rect: Rect,
    samples: &[(f32, f32)],
    seconds: f32,
    bounds: std::ops::RangeInclusive<f32>,
    color: Color32,
) {
    let (low, high) = bounds.into_inner();
    let width = if rect.height() > 80.0 {
        2.3
    } else if rect.height() < 32.0 {
        1.25
    } else {
        1.65
    };
    let stroke = Stroke::new(width, color);
    let mut points = Vec::with_capacity(samples.len());
    let mut fill = Mesh::default();
    for (i, &(age, value)) in samples.iter().enumerate() {
        let x = rect.right() - rect.width() * age / seconds;
        let height = ((value - low) / (high - low)).clamp(0.0, 1.0);
        let point = pos2(x, rect.bottom() - height * rect.height());
        if i > 0 && samples[i - 1].0 - age > crate::ui::live::MAX_GAP_SECONDS {
            if points.len() == 1 {
                p.circle_filled(points[0], width, color);
            } else {
                p.line(std::mem::take(&mut points), stroke);
            }
            points.clear();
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
        p.circle_filled(end, if rect.height() < 32.0 { 1.5 } else { 2.5 }, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Sample;
    use std::time::{Duration, Instant};

    #[test]
    fn cards_sum_only_complete_pairs_and_keep_low_rates_legible() {
        let mut metrics = Metrics {
            disk_read_mb_sec: Some(0.125),
            disk_write_mb_sec: Some(0.375),
            download_mbps: Some(0.0002),
            upload_mbps: Some(0.0003),
            ..Default::default()
        };
        let disk = Resource::Disk;
        let net = Resource::Network;
        assert_eq!(
            disk.formatted(disk.value(&metrics)),
            ("500.0".into(), "KB/s")
        );
        assert_eq!(net.formatted(net.value(&metrics)), ("500.0".into(), "bps"));
        assert_eq!(disk.formatted(Some(2500.0)), ("2.5".into(), "GB/s"));
        assert_eq!(net.formatted(Some(1200.0)), ("1.2".into(), "Gbps"));
        for peak in [0.000_002, 0.0075, 0.38, 2.2, 8.0, 158.0, 2580.0] {
            assert!((peak..=1.35 * peak).contains(&net.ceiling(peak)));
        }
        assert!(net.ceiling(0.0) > 0.0);
        metrics.download_mbps = None;
        metrics.disk_write_mb_sec = None;
        assert!(net.value(&metrics).is_none());
        assert!(disk.value(&metrics).is_none());
    }

    #[test]
    fn history_expires_by_elapsed_time_and_ignores_missing_values() {
        let mut live = LiveView::default();
        let start = Instant::now();
        for (seconds, cpu) in [
            (0, Some(99.0)),
            (1, Some(1.0)),
            (541, Some(2.0)),
            (586, Some(3.0)),
            (600, None),
            (601, Some(4.0)),
        ] {
            live.push(Sample {
                rankings: Default::default(),
                at: start + Duration::from_secs(seconds),
                local_time: String::new(),
                metrics: Metrics {
                    cpu_percent: cpu,
                    ..Default::default()
                },
            });
        }
        assert_eq!(live.history.len(), 5);
        assert_eq!(
            Resource::Cpu.series(&live, 600.0).first(),
            Some(&(600.0, 1.0))
        );
        assert!(live.nearest(600.0, 130.0).is_none());
        assert_eq!(live.nearest(600.0, 59.6).unwrap().0, 60.0);
        assert_eq!(Resource::Cpu.series(&live, 15.0), [(15.0, 3.0), (0.0, 4.0)]);
        assert_eq!(
            Resource::Cpu.series(&live, 60.0),
            [(60.0, 2.0), (15.0, 3.0), (0.0, 4.0)]
        );
        assert!(Resource::Disk.series(&live, 60.0).is_empty());
        assert!(Resource::Disk.ceiling(258.0) >= 258.0);
    }
}
