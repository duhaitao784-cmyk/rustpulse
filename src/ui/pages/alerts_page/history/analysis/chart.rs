use super::*;
use crate::model::alerts::statistics::Day;

pub(super) fn legend(ui: &Ui, t: Theme, bar: Rect, totals: Counts) {
    let p = ui.painter();
    let mut at = bar.left_center() + vec2(5.0, 0.0);
    let tight = bar.width() < 210.0 && totals.total() >= 1000;
    for (resource, value, color) in [
        ("CPU", totals.cpu, t.accent),
        ("内存", totals.memory, t.purple),
    ] {
        let label = if tight {
            format!("{resource} {value}")
        } else {
            format!("{resource}  {value} 次")
        };
        p.circle_filled(at, 4.0, color);
        let r = p.text(
            at + vec2(10.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            t.secondary,
        );
        at = r.right_center() + vec2(if tight { 15.0 } else { 22.0 }, 0.0);
    }
    if bar.right() - at.x > 180.0 {
        p.text(
            bar.right_center(),
            Align2::RIGHT_CENTER,
            "点击日期查看当天的提醒",
            FontId::proportional(12.0),
            t.muted,
        );
    }
}

pub(super) fn show(ui: &Ui, t: Theme, area: Rect, days: &[Day]) -> Option<Selection> {
    let p = ui.painter();
    if let [day] = days {
        return single_day(ui, t, area, day);
    }
    let max = days
        .iter()
        .map(|day| day.counts.total())
        .max()
        .unwrap_or_default();
    if max == 0 {
        p.text(
            area.center(),
            Align2::CENTER_CENTER,
            "所选范围内没有提醒",
            FontId::proportional(13.0),
            t.muted,
        );
        return None;
    }
    let small = area.height() < 85.0;
    let chart = Rect::from_min_max(
        area.min + vec2(48.0, if small { 6.0 } else { 10.0 }),
        area.max - vec2(22.0, if small { 23.0 } else { 29.0 }),
    );
    let step = chart.width() / days.len() as f32;
    let width = (step * 0.62).clamp(4.0, 43.0);
    let top = if max < 3 {
        max
    } else {
        max.next_multiple_of(2)
    };
    let y = |v: usize| chart.bottom() - chart.height() * v as f32 / top as f32;
    let levels = [0, top, top / 2];
    let ticks = if small || top == 1 { 2 } else { 3 };
    for &level in &levels[..ticks] {
        let line = y(level);
        p.hline(chart.x_range(), line, t.divider());
        p.text(
            pos2(chart.left() - 10.0, line),
            Align2::RIGHT_CENTER,
            level.to_string(),
            FontId::proportional(11.5),
            t.muted,
        );
    }
    let mut selected = None;
    let stride = if days.len() <= 7 {
        1
    } else if chart.width() >= 620.0 {
        4
    } else {
        6
    };
    for (i, day) in days.iter().enumerate() {
        let x = chart.left() + (i as f32 + 0.5) * step;
        let slot = Rect::from_min_max(
            pos2(x - step / 2.0, area.top()),
            pos2(x + step / 2.0, chart.bottom() + 2.0),
        );
        let count = day.counts.total();
        let last = i + 1 == days.len();
        let label = last || (i % stride == 0 && (days.len() - 1 - i) as f32 * step >= 43.0);
        let at = pos2(x, chart.bottom() + 13.0);
        let mut response = hit(ui, slot, day, false);
        if label {
            // 窄窗口下日期文字可能跨过相邻柱，整段日期都应指向同一天。
            let date = Rect::from_center_size(at, vec2(40.0, 20.0));
            response = response.union(hit(ui, date, day, true));
        }
        let hover = response.hovered() || response.has_focus();
        if hover {
            p.rect_filled(slot.shrink(1.0), 4, t.blue.gamma_multiply(0.09));
        }
        if response.clicked() && count > 0 {
            selected = Some(Selection::Records(Focus::Day(day.date)));
        }
        let split = if day.counts.cpu > 0 {
            y(day.counts.cpu).min(chart.bottom() - 1.0)
        } else {
            chart.bottom()
        };
        let bar = |bottom: f32, upper: f32, ink: egui::Color32, round: bool| {
            let height = (bottom - upper).max(1.0);
            let rect =
                Rect::from_min_size(pos2(x - width / 2.0, bottom - height), vec2(width, height));
            let mut corners = egui::CornerRadius::ZERO;
            if round {
                let r = 3.0f32.min(height / 2.0) as u8;
                corners.nw = r;
                corners.ne = r;
            }
            p.rect_filled(
                rect,
                corners,
                if hover { ink } else { ink.gamma_multiply(0.84) },
            );
        };
        if day.counts.cpu > 0 {
            bar(chart.bottom(), split, t.accent, day.counts.memory == 0);
        }
        if day.counts.memory > 0 {
            bar(split, y(count), t.purple, true);
        }
        if label {
            let fg = if hover { t.fg } else { t.muted };
            p.text(
                at,
                Align2::CENTER_CENTER,
                day.date.format("%m-%d").to_string(),
                FontId::proportional(11.5),
                fg,
            );
        }
    }
    selected
}

fn hit(ui: &Ui, rect: Rect, day: &Day, label: bool) -> egui::Response {
    let id = ("alert-day", day.date, label);
    let response = if day.counts.total() > 0 {
        action(ui, rect, id)
    } else {
        ui.interact(rect, ui.make_persistent_id(id), egui::Sense::hover())
    };
    response.on_hover_text(format!(
        "{}  ·  共 {} 次\nCPU  {} 次    内存  {} 次",
        day.date,
        day.counts.total(),
        day.counts.cpu,
        day.counts.memory
    ))
}

// 今天和昨天只含一个日期，用单条比例图展示两种资源，避免一根柱子占满画布。
fn single_day(ui: &Ui, t: Theme, area: Rect, day: &Day) -> Option<Selection> {
    let p = ui.painter();
    let response = hit(ui, area.shrink(4.0), day, false);
    let total = day.counts.total();
    let center = area.center().y - 2.0;
    let start = area.left() + 18.0;
    let end = area.right() - 18.0;
    let at = center - 11.0;
    p.text(
        pos2(start, at),
        Align2::LEFT_CENTER,
        format!("{}  ·  共 {} 次", day.date, total),
        strong(13.5),
        t.fg,
    );
    let track = Rect::from_min_max(pos2(start, center + 5.0), pos2(end, center + 15.0));
    if total == 0 {
        p.rect_filled(track, 4, t.rail);
        return None;
    }
    let fraction = day.counts.cpu as f32 / total as f32;
    let cpu = (fraction * 100.0).round() as usize;
    let share = |value: usize, percent: usize| match percent {
        0 if value > 0 => "<1%".to_owned(),
        100 if value < total => ">99%".to_owned(),
        _ => format!("{percent}%"),
    };
    p.text(
        pos2(end, at),
        Align2::RIGHT_CENTER,
        format!(
            "次数占比    CPU  {}    内存  {}",
            share(day.counts.cpu, cpu),
            share(day.counts.memory, 100 - cpu)
        ),
        FontId::proportional(13.0),
        if response.hovered() {
            t.blue
        } else {
            t.secondary
        },
    );
    let mid = start + track.width() * fraction;
    if day.counts.cpu > 0 {
        p.rect_filled(
            Rect::from_min_max(track.min, pos2(mid, track.bottom())),
            3,
            t.accent,
        );
    }
    if day.counts.memory > 0 {
        p.rect_filled(
            Rect::from_min_max(pos2(mid, track.top()), track.max),
            3,
            t.purple,
        );
    }
    response
        .clicked()
        .then_some(Selection::Records(Focus::Day(day.date)))
}
