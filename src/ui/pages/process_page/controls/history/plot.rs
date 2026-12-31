use super::{Metric, Scope, Series, scope::members};
use crate::{model::MAX_SAMPLE_GAP, ui::theme::Theme};
use egui::{Align2, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};

pub(super) struct Cursor {
    pub verified: bool,
    pub mark: Option<std::time::Instant>,
    pub reviewing: bool,
}

pub(super) fn show(
    ui: &Ui,
    t: Theme,
    area: Rect,
    data: &Series<'_>,
    seconds: u64,
    cursor: Cursor,
) -> Option<std::time::Instant> {
    let p = ui.painter();
    let color = data.metric.color(t);
    let show_count =
        data.scope == Scope::Group && area.height() >= 205.0 && !data.samples.is_empty();
    let chart = Rect::from_min_max(
        area.min
            + vec2(
                if data.metric == Metric::Cpu {
                    55.0
                } else {
                    92.0
                },
                16.0,
            ),
        area.max - vec2(34.0, if show_count { 80.0 } else { 27.0 }),
    );
    let axis = area.bottom() - 27.0;
    let timeline = Rect::from_min_max(chart.min, pos2(chart.right(), axis));
    if show_count {
        let strip = Rect::from_min_max(chart.left_bottom() + vec2(0.0, 13.0), timeline.max);
        member_chart(p, t, strip, data, seconds);
    }
    let steps = if chart.height() >= 130.0 { 4 } else { 2 };
    for i in 0..=steps {
        let ratio = i as f64 / steps as f64;
        let y = chart.bottom() - chart.height() * ratio as f32;
        let value = data.low + (data.high - data.low) * ratio;
        let label = if data.metric == Metric::Cpu && (value * 10.0).fract() != 0.0 {
            format!("{value:.2}%")
        } else if data.metric == Metric::Memory && data.high - data.low < 64.0 * 1_048_576.0 {
            format!("{:.1} MiB", value / 1_048_576.0)
        } else {
            data.metric.format(Some(value))
        };
        p.hline(chart.x_range(), y, t.border());
        p.text(
            pos2(chart.left() - 9.0, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(12.0),
            t.muted,
        );
    }
    let divisions = if chart.width() < 450.0 && seconds < 600 {
        3
    } else {
        5
    };
    for i in 0..=divisions {
        let x = chart.left() + chart.width() * i as f32 / divisions as f32;
        let age = seconds - seconds * i / divisions;
        let label = if age == 0 {
            data.samples
                .last()
                .map_or_else(|| "—".to_owned(), |s| s.time.clone())
        } else if seconds >= 600 {
            format!("{} 分钟前", age / 60)
        } else if seconds >= 120 {
            format!("−{}:{:02}", age / 60, age % 60)
        } else {
            format!("{age} 秒前")
        };
        p.vline(x, chart.y_range(), t.border());
        p.text(
            pos2(x, axis + 15.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            t.muted,
        );
    }
    data.draw(p, chart, seconds, color);
    if let Some(mark) = cursor.mark
        && let Some(sample) = data.samples.iter().find(|s| s.at == mark)
    {
        let x = chart.right() - chart.width() * data.age(sample) / seconds as f32;
        p.vline(x, timeline.y_range(), Stroke::new(1.5, t.blue));
        if let Some(value) = data.metric.reading(sample, data.scope).value {
            let point = pos2(x, chart.bottom() - data.fraction(value) * chart.height());
            p.circle_filled(point, 5.5, t.panel);
            p.circle_filled(point, 4.0, t.blue);
        }
    }
    if data.peak.is_none() {
        let label = if !cursor.verified {
            "无法核实进程启动时间，未记录历史"
        } else {
            "所选时段暂无有效读数"
        };
        let text = p.layout_no_wrap(label.into(), FontId::proportional(14.0), t.secondary);
        p.rect_filled(
            Rect::from_center_size(chart.center(), text.size() + vec2(16.0, 8.0)),
            5,
            t.panel,
        );
        p.galley(chart.center() - text.size() * 0.5, text, t.secondary);
        if data.scope == Scope::Single {
            return None;
        }
    }
    let group = data.scope == Scope::Group;
    let response = ui.interact(
        timeline.expand(3.0),
        ui.make_persistent_id("process-plot"),
        if group {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let pos = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos())?;
    let target = ((chart.right() - pos.x) / chart.width()).clamp(0.0, 1.0) * seconds as f32;
    let sample = data.samples.iter().min_by(|a, b| {
        (data.age(a) - target)
            .abs()
            .total_cmp(&(data.age(b) - target).abs())
    })?;
    let age = data.age(sample);
    if (age - target).abs() > MAX_SAMPLE_GAP.as_secs_f32() / 2.0 {
        return None;
    }
    let response = response.on_hover_cursor(egui::CursorIcon::Crosshair);
    if group && (response.clicked() || response.dragged() || response.drag_stopped()) {
        return Some(sample.at);
    }
    if cursor.reviewing && cursor.mark == Some(sample.at) {
        return None;
    }
    let x = chart.right() - chart.width() * age / seconds as f32;
    p.vline(x, timeline.y_range(), Stroke::new(1.0, color));
    if let Some(value) = data.metric.reading(sample, data.scope).value {
        let point = pos2(x, chart.bottom() - data.fraction(value) * chart.height());
        p.circle_filled(point, 5.0, t.panel);
        p.circle_filled(point, 3.5, color);
    }
    // 定格后四项读数已显示在顶部。简短提示避免遮挡下方成员排行。
    if cursor.reviewing {
        let value = data.metric.reading(sample, data.scope).formatted();
        response.on_hover_text(format!(
            "{}  ·  {}  {value}",
            sample.time,
            data.metric.label()
        ));
        return None;
    }
    egui::Tooltip::for_widget(&response)
        .at_pointer()
        .gap(12.0)
        .show(|ui| {
            ui.set_min_width(156.0);
            if data.scope == Scope::Group {
                ui.strong(format!("{}  ·  共 {} 个进程", sample.time, members(sample)));
                egui::Grid::new("group-readings")
                    .spacing(vec2(14.0, 4.0))
                    .show(ui, |ui| {
                        for label in ["指标", "整组合计", "本进程", "有效数"] {
                            ui.weak(label);
                        }
                        ui.end_row();
                        for metric in Metric::ALL {
                            let group = metric.reading(sample, Scope::Group);
                            ui.label(metric.label());
                            ui.colored_label(metric.color(t), group.formatted());
                            ui.label(metric.reading(sample, Scope::Single).formatted());
                            ui.label(format!("{}/{}", group.known, members(sample)));
                            ui.end_row();
                        }
                    });
                ui.weak("单击曲线查看成员排行");
            } else {
                ui.monospace(&sample.time);
                for metric in Metric::ALL {
                    let value = metric.reading(sample, data.scope).formatted();
                    ui.colored_label(metric.color(t), format!("{}   {value}", metric.label()));
                }
            }
        });
    None
}

/// 与资源曲线共用时间轴。只在连续采样间画阶梯，留出漏采空档。
fn member_chart(p: &egui::Painter, t: Theme, area: Rect, data: &Series<'_>, seconds: u64) {
    let low = data.samples.iter().map(members).min().unwrap_or(1);
    let high = data.samples.iter().map(members).max().unwrap_or(1);
    let font = FontId::proportional(12.0);
    p.rect_filled(area, 4, t.surface);
    p.text(
        area.left_center() - vec2(9.0, 0.0),
        Align2::RIGHT_CENTER,
        "进程数",
        font.clone(),
        t.muted,
    );
    let y = |n: usize| {
        if high == low {
            area.center().y
        } else {
            area.bottom() - 6.0 - (area.height() - 12.0) * (n - low) as f32 / (high - low) as f32
        }
    };
    let tick = |n| {
        p.text(
            pos2(area.right() + 6.0, y(n)),
            Align2::LEFT_CENTER,
            n,
            font.clone(),
            t.muted,
        );
    };
    tick(high);
    if low != high {
        tick(low);
    }
    let stroke = Stroke::new(1.7, t.blue);
    for segment in data
        .samples
        .chunk_by(|a, b| b.at.duration_since(a.at) <= MAX_SAMPLE_GAP)
    {
        let mut line = Vec::<egui::Pos2>::with_capacity(segment.len());
        for sample in segment {
            let x = area.right() - area.width() * data.age(sample) / seconds as f32;
            let next = pos2(x, y(members(sample)));
            if let Some(previous) = line.last()
                && previous.y != next.y
            {
                line.push(pos2(x, previous.y));
            }
            line.push(next);
        }
        if line.len() == 1 {
            p.circle_filled(line[0], 2.0, t.blue);
        } else {
            p.line(line, stroke);
        }
    }
}
