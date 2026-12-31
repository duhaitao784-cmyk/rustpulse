use super::{Overview, icon, icon_tile};
use crate::{
    model::Metrics,
    ui::{
        LiveView,
        theme::{Theme, strong},
    },
};
use egui::{Align2, Color32, FontId, Mesh, Painter, Rect, Shape, Stroke, Ui, pos2, vec2};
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
            Self::Cpu => t.accent,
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
    let short = ui.available_height() < if selected.is_some() { 460.0 } else { 396.0 };
    let narrow = !short && ui.available_width() < 640.0;
    let strip = if short {
        Overview::new(ui, theme, 4, 1, 60.0)
    } else if narrow {
        Overview::new(ui, theme, 2, 2, 72.0)
    } else {
        Overview::new(ui, theme, 4, 1, 112.0)
    };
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
        let color = resource.color(theme);
        let response = strip.item(
            ui,
            index,
            ("metric", resource),
            (Some(resource) == selected).then_some(color),
        );
        let rect = response.rect;
        let current = resource.current(live);
        let (value, unit) = resource.formatted(current);
        if response.clicked() {
            clicked = Some(resource);
        }
        response.widget_info(|| {
            let label = format!("{}  {value} {unit}", resource.name());
            egui::WidgetInfo::selected(
                egui::Role::Button,
                ui.is_enabled(),
                Some(resource) == selected,
                label,
            )
        });
        let data = resource.series(live, 30.0);
        let peak = data.iter().map(|p| p.1).fold(0.0, f32::max);
        let peak_label = (data.len() >= 2 && live.error.is_none()).then(|| {
            let (value, unit) = resource.formatted(Some(peak));
            let space = if unit == "%" { "" } else { " " };
            format!("峰值 {value}{space}{unit}")
        });
        let mut tip = resource.description().to_owned();
        if let Some(label) = &peak_label {
            tip.push_str(&format!("\n近 30 秒{label}"));
        }
        if current.is_none() {
            tip.push_str("\n等待有效采样，无法读取的指标显示为 —");
        }
        if selected.is_none() {
            tip.push_str("\n点击查看性能曲线");
        }
        response.on_hover_text(tip);
        if short {
            // 高度有限时优先让主图和时间轴进入首屏。
            let at = rect.center() - vec2(0.0, 11.0);
            icon(p, at - vec2(16.0, 0.0), glyph, 16.0, color);
            p.text(
                at + vec2(10.0, 0.0),
                Align2::CENTER_CENTER,
                resource.name(),
                strong(13.0),
                theme.secondary,
            );
            p.text(
                rect.center() + vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                format!("{value} {unit}"),
                strong(14.0),
                theme.fg,
            );
            continue;
        }
        let left = if rect.width() < 192.0 || narrow {
            13.0
        } else {
            16.0
        };
        let at = rect.min + vec2(left, if narrow { 18.0 } else { 23.0 });
        let center = at + vec2(if narrow { 9.0 } else { 13.0 }, 0.0);
        if narrow {
            icon(p, center, glyph, 18.0, color);
        } else {
            icon_tile(p, center, glyph, 26.0, color);
        }
        let name = p.text(
            center + vec2(if narrow { 15.0 } else { 21.0 }, 0.0),
            Align2::LEFT_CENTER,
            resource.name(),
            strong(14.0),
            theme.secondary,
        );
        // 四项一起切换为精简样式，避免读数变长时标题栏反复跳动。
        if !narrow
            && rect.width() >= 188.0
            && let Some(label) = peak_label
        {
            let text = p.layout_no_wrap(label, FontId::proportional(12.0), theme.muted);
            let x = rect.right() - left - text.size().x;
            if x >= name.right() + 8.0 {
                p.galley(pos2(x, at.y - 0.5 * text.size().y), text, theme.muted);
            }
        }
        let size = if narrow {
            22.0
        } else if rect.width() < 192.0 {
            25.0
        } else {
            28.0
        };
        let number = p.text(
            at + vec2(0.0, if narrow { 26.0 } else { 30.0 }),
            Align2::LEFT_CENTER,
            value,
            strong(size),
            theme.fg,
        );
        let unit = p.text(
            number.right_center() + vec2(5.0, 3.0),
            Align2::LEFT_CENTER,
            unit,
            FontId::proportional(14.0),
            theme.secondary,
        );
        let plot = if narrow {
            let x = (rect.left() + 124.0).max(unit.right() + 10.0);
            Rect::from_min_max(pos2(x, rect.top() + 22.0), rect.max - vec2(left, 17.0))
        } else {
            Rect::from_min_max(rect.min + vec2(left, 72.0), rect.max - vec2(left, 10.0))
        };
        if plot.width() >= 40.0 {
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
    } else if rect.height() < 30.0 {
        1.5
    } else {
        1.8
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
        fill.colored_vertex(point, color.gamma_multiply(0.21));
        fill.colored_vertex(pos2(x, rect.bottom()), Color32::TRANSPARENT);
    }
    if let Some(&end) = points.last() {
        p.add(Shape::mesh(fill));
        p.line(points, stroke);
        if rect.height() >= 30.0 && samples.last().is_some_and(|pt| pt.0 == 0.0) {
            p.circle_filled(end, 5.0, color.gamma_multiply(0.15));
        }
        p.circle_filled(end, if rect.height() < 30.0 { 1.6 } else { 2.6 }, color);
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
                process_history: Default::default(),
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
