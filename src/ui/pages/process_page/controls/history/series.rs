use super::{Point, Scope};
use crate::{
    model::process_history::Readings,
    ui::{
        components::{Resource, chart, format_memory},
        pages::process_page::{format_cpu, format_rate},
        theme::{Theme, strong},
    },
};
use egui::{Align2, Color32, Painter, Rect, vec2};

/// 无后代的时刻沿用本进程读数，单进程视图始终只读本进程。
pub(super) struct Reading {
    metric: Metric,
    pub value: Option<f64>,
    pub known: usize,
    members: usize,
}

impl Reading {
    pub fn partial(&self) -> bool {
        self.value.is_some() && self.known < self.members
    }

    pub fn formatted(&self) -> String {
        annotate(self.metric.format(self.value), self.partial())
    }
}

fn annotate(mut text: String, partial: bool) -> String {
    if partial {
        text.push('*');
    }
    text
}

// 顺序与 process_history::Group.known 的四列一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Metric {
    Cpu,
    Memory,
    Read,
    Write,
}

impl Metric {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Memory, Self::Read, Self::Write];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "内存",
            Self::Read => "读取 I/O",
            Self::Write => "写入 I/O",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Cpu => "CPU 使用率",
            Self::Memory => "内存工作集",
            Self::Read => "读取速率",
            Self::Write => "写入速率",
        }
    }

    pub fn hint(self, scope: Scope) -> &'static str {
        match self {
            Self::Cpu if scope == Scope::Group => "所选进程和当时所有后代占整机 CPU 的比例之和",
            Self::Memory if scope == Scope::Group => {
                "整组工作集之和，共享内存可能重复计算。成员增减也会影响工作集变化。"
            }
            Self::Cpu => "该进程占整机 CPU 的比例",
            Self::Memory => "该进程的物理内存工作集，纵轴随所选时段内的读数调整",
            Self::Read => "每秒读取的字节数，包括文件、网络和设备 I/O",
            Self::Write => "每秒写入的字节数，包括文件、网络和设备 I/O",
        }
    }

    pub fn color(self, t: Theme) -> Color32 {
        match self {
            Self::Cpu => t.accent,
            Self::Memory => t.purple,
            Self::Read => t.green,
            Self::Write => t.amber,
        }
    }

    pub(super) fn value(self, r: Readings) -> Option<f64> {
        match self {
            Self::Cpu => r.cpu_percent.map(f64::from),
            Self::Memory => r.memory_bytes.map(|b| b as f64),
            Self::Read => r.read_bytes_sec.map(f64::from),
            Self::Write => r.write_bytes_sec.map(f64::from),
        }
    }

    pub fn reading(self, point: &Point, scope: Scope) -> Reading {
        if scope == Scope::Group
            && let Some(group) = &point.group
        {
            Reading {
                metric: self,
                value: self.value(group.readings),
                known: group.known[self as usize],
                members: group.members,
            }
        } else {
            let value = self.value(point.readings);
            Reading {
                metric: self,
                value,
                known: usize::from(value.is_some()),
                members: 1,
            }
        }
    }

    pub fn format(self, value: Option<f64>) -> String {
        match self {
            Self::Cpu => format_cpu(value.map(|v| v as f32)),
            Self::Memory => format_memory(value.map(|v| v.round() as u64)),
            Self::Read | Self::Write => format_rate(value.map(|v| v as f32)),
        }
    }

    fn bounds(self, min: f64, peak: f64) -> (f64, f64) {
        match self {
            Self::Cpu => (
                0.0,
                [1., 2., 5., 10., 20., 40., 60., 80., 100.]
                    .into_iter()
                    .find(|&n| n >= peak)
                    .unwrap_or_else(|| (peak / 10.0).ceil() * 10.0),
            ),
            Self::Memory => {
                // 工作集可能只增长了几 MiB，缩小纵轴范围并明确标出起点。
                let margin = ((peak - min) * 0.1).max(1_048_576.0);
                ((min - margin).max(0.0), peak + margin)
            }
            Self::Read | Self::Write => {
                (0.0, f64::from(Resource::Disk.ceiling(peak as f32)).max(4.0))
            }
        }
    }
}

pub(super) struct Series<'a> {
    pub metric: Metric,
    pub scope: Scope,
    pub samples: &'a [Point],
    pub low: f64,
    pub high: f64,
    pub peak: Option<f64>,
    average: Option<f64>,
    change: Option<f64>,
    partial_average: bool,
    partial_peak: bool,
    partial_change: bool,
    count: usize,
}

impl<'a> Series<'a> {
    pub fn new(metric: Metric, samples: &'a [Point], scope: Scope) -> Self {
        let mut count = 0;
        let mut sum = 0.0;
        let mut first = None;
        let mut last = (0.0, false);
        let mut partial_average = false;
        let mut partial_peak = false;
        let mut min = f64::MAX;
        let mut max: f64 = 0.0;
        for sample in samples {
            let reading = metric.reading(sample, scope);
            let Some(value) = reading.value else { continue };
            let partial = reading.partial();
            first.get_or_insert((value, partial));
            last = (value, partial);
            partial_average |= partial;
            if value > max {
                partial_peak = partial;
            } else if value == max {
                partial_peak |= partial;
            }
            count += 1;
            sum += value;
            min = min.min(value);
            max = max.max(value);
        }
        let (low, high) = metric.bounds(min.min(max), max);
        Self {
            metric,
            scope,
            samples,
            low,
            high,
            count,
            average: (count > 0).then(|| sum / count as f64),
            peak: (count > 0).then_some(max),
            change: first.filter(|_| count >= 2).map(|(v, _)| last.0 - v),
            partial_average,
            partial_peak,
            partial_change: count >= 2 && (last.1 || first.is_some_and(|(_, partial)| partial)),
        }
    }

    pub fn age(&self, point: &Point) -> f32 {
        self.samples
            .last()
            .unwrap()
            .at
            .duration_since(point.at)
            .as_secs_f32()
    }

    pub fn fraction(&self, value: f64) -> f32 {
        ((value - self.low) / (self.high - self.low)) as f32
    }

    pub fn draw(&self, p: &Painter, area: Rect, seconds: u64, color: Color32) {
        let mut points = Vec::with_capacity(self.count);
        let draw = |points: &[(f32, f32)]| chart(p, area, points, seconds as f32, 0.0..=1.0, color);
        // 显式缺失与时间间隔过长都断开。渐变、单独的点和线条沿用整机图表的绘制规则。
        for sample in self.samples {
            if let Some(value) = self.metric.reading(sample, self.scope).value {
                points.push((self.age(sample), self.fraction(value)));
            } else if !points.is_empty() {
                draw(&points);
                points.clear();
            }
        }
        if !points.is_empty() {
            draw(&points);
        }
    }

    pub fn summary(&self, p: &Painter, area: Rect, t: Theme) {
        let note = if self.metric == Metric::Memory {
            let change = self.change.map_or_else(
                || "—".to_owned(),
                |v| {
                    let sign = if v > 0.0 {
                        "+"
                    } else if v < 0.0 {
                        "−"
                    } else {
                        ""
                    };
                    let bytes = v.abs();
                    let amount = if bytes > 0.0 && bytes < 1024.0 {
                        format!("{bytes:.0} B")
                    } else if bytes > 0.0 && bytes < 1_048_576.0 {
                        format!("{:.1} KiB", bytes / 1024.0)
                    } else {
                        self.metric.format(Some(bytes))
                    };
                    format!("{sign}{amount}")
                },
            );
            format!("变化  {}", annotate(change, self.partial_change))
        } else {
            format!("有效采样  {} 次", self.count)
        };
        for (at, align, text) in [
            (
                area.left_center(),
                Align2::LEFT_CENTER,
                format!(
                    "平均  {}",
                    annotate(self.metric.format(self.average), self.partial_average)
                ),
            ),
            (
                area.center(),
                Align2::CENTER_CENTER,
                format!(
                    "峰值  {}",
                    annotate(self.metric.format(self.peak), self.partial_peak)
                ),
            ),
            (area.right_center(), Align2::RIGHT_CENTER, note),
        ] {
            p.text(at - vec2(0.0, 1.0), align, text, strong(13.0), t.secondary);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::process_history::Group;
    use std::time::{Duration, Instant};

    #[test]
    fn partial_group_marks_only_statistics_using_incomplete_points() {
        let start = Instant::now();
        let point = |second, bytes, known| Point {
            at: start + Duration::from_secs(second),
            time: String::new(),
            readings: Readings::default(),
            group: Some(Group {
                members: 2,
                known: [0, known, 0, 0],
                readings: Readings {
                    memory_bytes: bytes,
                    ..Default::default()
                },
            }),
        };
        let points = [
            point(0, Some(0), 2),
            point(1, Some(40), 1),
            point(2, None, 0),
            point(3, Some(80), 2),
        ];
        let all = Series::new(Metric::Memory, &points, Scope::Group);
        assert_eq!(
            (all.count, all.average, all.change),
            (3, Some(40.0), Some(80.0))
        );
        assert!(all.partial_average && !all.partial_peak && !all.partial_change);
        let early = Series::new(Metric::Memory, &points[..3], Scope::Group);
        assert!(early.partial_peak && early.partial_change);
        assert_eq!(early.change, Some(40.0));
        let root = Series::new(Metric::Memory, &points, Scope::Single);
        assert_eq!(root.count, 0);
    }

    #[test]
    fn memory_change_uses_valid_endpoints_and_does_not_lose_small_increases() {
        let start = Instant::now();
        let mut points = Vec::new();
        let base = 8_u64 << 30;
        for (i, value) in [
            None,
            Some(base),
            Some(base + 8192),
            None,
            Some(base + 4096),
            None,
        ]
        .into_iter()
        .enumerate()
        {
            points.push(Point {
                at: start + Duration::from_secs(i as u64),
                time: String::new(),
                group: None,
                readings: Readings {
                    memory_bytes: value,
                    ..Default::default()
                },
            });
        }
        let data = Series::new(Metric::Memory, &points, Scope::Single);
        assert_eq!(data.count, 3);
        assert_eq!(data.change, Some(4096.0));
        assert_eq!(data.average, Some((base + 4096) as f64));
        assert_eq!(data.peak, Some((base + 8192) as f64));
        assert!(data.low < base as f64 && data.high > data.peak.unwrap());
        assert_eq!(
            Series::new(Metric::Memory, &points[..2], Scope::Single).change,
            None
        );
        let empty = Series::new(Metric::Cpu, &points, Scope::Single);
        assert_eq!((empty.average, empty.peak), (None, None));
    }
}
