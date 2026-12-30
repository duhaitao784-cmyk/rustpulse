use super::{Metric, Series};
use crate::{model::MAX_SAMPLE_GAP, ui::theme::Theme};
use egui::{Align2, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};

pub(super) fn show(
    ui: &Ui,
    t: Theme,
    area: Rect,
    data: &Series<'_>,
    seconds: u64,
    verified: bool,
    mark: Option<std::time::Instant>,
) {
    let p = ui.painter();
    let color = data.metric.color(t);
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
        area.max - vec2(34.0, 27.0),
    );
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
            pos2(x, chart.bottom() + 15.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            t.muted,
        );
    }
    data.draw(p, chart, seconds, color);
    if let Some(mark) = mark
        && let Some(sample) = data.samples.iter().find(|s| s.at == mark)
    {
        let x = chart.right() - chart.width() * data.age(sample) / seconds as f32;
        p.vline(x, chart.y_range(), Stroke::new(1.5, t.blue));
        if let Some(value) = data.metric.value(sample.readings) {
            let point = pos2(x, chart.bottom() - data.fraction(value) * chart.height());
            p.circle_filled(point, 5.5, t.panel);
            p.circle_filled(point, 4.0, t.blue);
        }
    }
    if data.peak.is_none() {
        let label = if !verified {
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
        return;
    }
    let response = ui.interact(
        chart.expand(3.0),
        ui.make_persistent_id("process-plot"),
        Sense::hover(),
    );
    let Some(pos) = response.hover_pos() else {
        return;
    };
    let target = ((chart.right() - pos.x) / chart.width()).clamp(0.0, 1.0) * seconds as f32;
    let Some(sample) = data.samples.iter().min_by(|a, b| {
        (data.age(a) - target)
            .abs()
            .total_cmp(&(data.age(b) - target).abs())
    }) else {
        return;
    };
    let age = data.age(sample);
    if (age - target).abs() > MAX_SAMPLE_GAP.as_secs_f32() / 2.0 {
        return;
    }
    let x = chart.right() - chart.width() * age / seconds as f32;
    p.vline(x, chart.y_range(), Stroke::new(1.0, color));
    if let Some(value) = data.metric.value(sample.readings) {
        let point = pos2(x, chart.bottom() - data.fraction(value) * chart.height());
        p.circle_filled(point, 5.0, t.panel);
        p.circle_filled(point, 3.5, color);
    }
    let response = response.on_hover_cursor(egui::CursorIcon::Crosshair);
    egui::Tooltip::for_widget(&response)
        .at_pointer()
        .gap(12.0)
        .show(|ui| {
            ui.set_min_width(156.0);
            ui.monospace(&sample.time);
            for metric in Metric::ALL {
                let value = metric.format(metric.value(sample.readings));
                ui.colored_label(metric.color(t), format!("{}   {value}", metric.label()));
            }
        });
}
