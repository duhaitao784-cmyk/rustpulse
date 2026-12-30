use crate::ui::{
    LiveView,
    components::{Resource, action, chart, row},
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Rect, ScrollArea, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

pub(super) fn show(
    ui: &mut Ui,
    t: Theme,
    card: Rect,
    live: &LiveView,
    seconds: usize,
    selected: &mut Option<usize>,
) {
    let p = ui.painter();
    p.text(
        card.min + vec2(20.0, 32.0),
        Align2::LEFT_CENTER,
        "逻辑处理器",
        strong(17.0),
        t.fg,
    );
    let Some(sample) = live
        .history
        .back()
        .filter(|s| !s.metrics.logical_cpus.is_empty())
    else {
        p.text(
            card.center(),
            Align2::CENTER_CENTER,
            "等待处理器数据",
            FontId::proportional(14.0),
            t.muted,
        );
        return;
    };
    let cpus = &sample.metrics.logical_cpus;
    let count = cpus.len();
    let size = sample.metrics.physical_cores.map_or_else(
        || format!("{count} 个逻辑处理器"),
        |n| format!("{n} 核心 · {count} 线程"),
    );
    let y = card.top() + 32.0;
    let mut right = card.right() - 20.0;
    if selected.is_some() {
        let button = Rect::from_center_size(pos2(right - 36.0, y), vec2(72.0, 28.0));
        let response = action(ui, button, "all-cpus");
        let alpha = if response.hovered() || response.has_focus() {
            0.20
        } else {
            0.10
        };
        p.rect_filled(button, 6, t.blue.gamma_multiply(alpha));
        p.text(
            button.center(),
            Align2::CENTER_CENTER,
            "查看总体",
            strong(13.0),
            t.blue,
        );
        if response.clicked() {
            *selected = None;
            ui.ctx().request_repaint();
        }
        right -= 84.0;
    }
    p.text(
        pos2(right, y),
        Align2::RIGHT_CENTER,
        size,
        FontId::proportional(13.0),
        t.muted,
    );

    let area = Rect::from_min_max(card.min + vec2(16.0, 60.0), card.max - vec2(16.0, 16.0));
    let gap = 6.0;
    let min_height = 45.0;
    let max_cols = ((area.width() + gap) / (88.0 + gap)).floor() as usize;
    let max_rows = ((area.height() + gap) / (min_height + gap)).floor() as usize;
    let preferred = ((count as f32).sqrt().round() as usize).clamp(1, max_cols.max(1));
    // 能整屏显示时优先排满每行。例如 32 个处理器在宽屏上仍排成 4 列、8 行。
    let cols = (2..=preferred)
        .rev()
        .find(|&n| count.is_multiple_of(n) && count / n <= max_rows)
        .unwrap_or(preferred);
    let rows = count.div_ceil(cols);
    let height = ((area.height() + gap) / rows as f32 - gap).max(min_height);
    // 核心很多或窗口较矮时只绘制可见的处理器，左侧总图保持可见。
    let mut child = ui.new_child(UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing.y = gap;
    ScrollArea::vertical()
        .id_salt("logical-cpus")
        .auto_shrink([false, false])
        .show_rows(&mut child, height, rows, |ui, range| {
            for index in range {
                let line = row(ui, height);
                let width = (line.width() + gap) / cols as f32 - gap;
                for col in 0..cols {
                    let i = index * cols + col;
                    let Some(&current) = cpus.get(i) else { break };
                    let rect = Rect::from_min_size(
                        line.min + vec2(col as f32 * (width + gap), 0.0),
                        vec2(width, height),
                    );
                    let response = action(ui, rect, ("logical-cpu", i));
                    let active = *selected == Some(i);
                    if response.clicked() {
                        *selected = (!active).then_some(i);
                        ui.ctx().request_repaint();
                    }
                    let p = ui.painter();
                    let hover = response.hovered() || response.has_focus();
                    p.rect_filled(
                        rect,
                        6,
                        if active || hover {
                            t.blue.gamma_multiply(0.12)
                        } else {
                            t.surface
                        },
                    );
                    if active || hover {
                        p.rect_stroke(
                            rect,
                            6,
                            Stroke::new(if active { 1.5 } else { 1.0 }, t.blue),
                            StrokeKind::Inside,
                        );
                    }
                    let value = match current {
                        Some(v) if v > 0.0 && v < 1.0 => "<1%".to_owned(),
                        Some(v) => format!("{v:.0}%"),
                        None => "—".to_owned(),
                    };
                    let font_size = if width > 134.0 { 14.0 } else { 12.0 };
                    p.text(
                        rect.min + vec2(8.0, 14.0),
                        Align2::LEFT_CENTER,
                        format!("CPU {i}"),
                        FontId::proportional(font_size),
                        t.secondary,
                    );
                    p.text(
                        rect.right_top() + vec2(-8.0, 14.0),
                        Align2::RIGHT_CENTER,
                        value,
                        strong(font_size),
                        t.blue,
                    );
                    let plot =
                        Rect::from_min_max(rect.min + vec2(8.0, 25.0), rect.max - vec2(8.0, 7.0));
                    let points = live.series(seconds as f32, |m| *m.logical_cpus.get(i)?);
                    chart(p, plot, &points, seconds as f32, 0.0..=100.0, t.blue);
                    let hint = if active {
                        "点击查看总体"
                    } else {
                        "点击放大曲线"
                    };
                    response.on_hover_text(format!(
                        "CPU {i}   {}%\n{hint}",
                        Resource::Cpu.formatted(current).0
                    ));
                }
            }
        });
}
