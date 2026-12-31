use super::*;

pub(super) fn readings(ui: &mut Ui, t: Theme, point: &AlertSnapshot, compact: bool) {
    let title = row(ui, if compact { 30.0 } else { 48.0 });
    ui.painter().text(
        title.left_center(),
        Align2::LEFT_CENTER,
        "进程读数",
        strong(14.0),
        t.fg,
    );
    ui.painter().text(
        title.right_center(),
        Align2::RIGHT_CENTER,
        point.time(),
        FontId::monospace(12.0),
        t.muted,
    );
    for (label, value) in report::fields(point.readings) {
        let cell = row(ui, if compact { 24.0 } else { 37.0 });
        let p = ui.painter();
        p.text(
            cell.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            t.secondary,
        );
        p.text(
            cell.right_center(),
            Align2::RIGHT_CENTER,
            value,
            strong(14.0),
            t.fg,
        );
        p.hline(cell.x_range(), cell.bottom(), t.divider());
    }
}

pub(super) fn ranking(
    ui: &mut Ui,
    t: Theme,
    event: &Alert,
    point: &AlertSnapshot,
    compact: bool,
    available: bool,
) -> Option<ReplayRequest> {
    let head = row(ui, if compact { 26.0 } else { 46.0 });
    let small = head.width() < 558.0;
    let r = head.right();
    let pid = r - if small { 233.0 } else { 333.0 };
    let value_end = r - if small { 86.0 } else { 184.0 };
    let p = ui.painter();
    let y = head.center().y + if compact { 1.0 } else { 4.0 };
    p.text(
        pos2(head.left(), y),
        Align2::LEFT_CENTER,
        "成员排行",
        strong(14.0),
        t.fg,
    );
    let count = if point.members == point.top.len() {
        format!("共 {} 名", point.members)
    } else {
        format!("前 {} 名", point.top.len())
    };
    p.text(
        pos2(head.left() + 68.0, y),
        Align2::LEFT_CENTER,
        count,
        FontId::proportional(12.0),
        t.muted,
    );
    p.text(
        pos2(pid, y),
        Align2::LEFT_CENTER,
        "PID",
        strong(12.0),
        t.muted,
    );
    for (x, label) in [(value_end, event.metric.label()), (r, "组内占比")] {
        p.text(
            pos2(x, y),
            Align2::RIGHT_CENTER,
            label,
            strong(12.0),
            t.muted,
        );
    }
    p.hline(head.x_range(), head.bottom(), t.border());
    let height = if compact { 22.0 } else { 38.0 };
    let mut replay = None;
    for (i, member) in point.top.iter().enumerate() {
        let Some(value) = event.metric.reading(member.readings) else {
            continue;
        };
        let cell = row(ui, height);
        let p = ui.painter();
        let y = cell.center().y;
        let at = cell.left_center();
        let id = ("alert-member", member.key, point.at);
        let enabled = available && point.at.is_some() && member.key.started.is_some();
        let click = if enabled {
            action(ui, cell, id)
        } else {
            ui.interact(cell, ui.make_persistent_id(id), egui::Sense::hover())
        };
        if enabled && (click.hovered() || click.has_focus()) {
            p.rect_filled(cell, 5, t.surface);
        }
        let color = if i == 0 { t.accent } else { t.secondary };
        p.text(
            at + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            strong(13.0),
            color,
        );
        let start = if compact {
            24.0
        } else {
            process_icon(p, at + vec2(38.0, 0.0), &member.name, t, Some(24.0));
            58.0
        };
        let root = member.key == event.key;
        let mut name =
            egui::text::LayoutJob::simple_singleline(member.name.to_string(), strong(13.0), t.fg);
        name.wrap = egui::text::TextWrapping::truncate_at_width(
            pid - at.x - start - if root { 38.0 } else { 10.0 },
        );
        let name = p.layout_job(name);
        let label_end = at.x + start + name.size().x;
        p.galley(at + vec2(start, -name.size().y * 0.5), name, t.fg);
        if root {
            let badge = Rect::from_center_size(pos2(label_end + 16.0, y), vec2(20.0, 17.0));
            p.rect_filled(badge, 4, t.blue.gamma_multiply(0.1));
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "主",
                strong(11.0),
                t.blue,
            );
        }
        p.text(
            pos2(pid, y),
            Align2::LEFT_CENTER,
            member.key.pid.to_string(),
            FontId::monospace(12.0),
            t.secondary,
        );
        p.text(
            pos2(value_end, y),
            Align2::RIGHT_CENTER,
            event.metric.display(value),
            strong(13.0),
            t.fg,
        );
        if !small {
            let track = Rect::from_min_size(pos2(r - 162.0, y - 3.0), vec2(92.0, 6.0));
            let w = (value / point.value).clamp(0.0, 1.0) as f32 * track.width();
            p.rect_filled(track, 3, t.line);
            p.rect_filled(
                Rect::from_min_size(track.min, vec2(w, 6.0)),
                3,
                if i == 0 { t.accent } else { t.blue },
            );
        }
        p.text(
            cell.right_center(),
            Align2::RIGHT_CENTER,
            report::share(value, point.value),
            strong(12.5),
            color,
        );
        p.hline(cell.x_range(), cell.bottom(), t.divider());
        let hint = if point.at.is_none() {
            "历史仅保留快照，无法定位原始曲线"
        } else if !available {
            "该时刻的曲线已过期或缺少采样"
        } else if member.key.started.is_none() {
            "无法核实启动时间，不能定位到原进程"
        } else {
            "点击查看该成员在此时刻的曲线"
        };
        if click
            .on_hover_ui(|ui| {
                ui.label(format!("{}  ·  PID {}", member.name, member.key.pid));
                for (key, value) in report::fields(member.readings) {
                    ui.label(format!("{key}  {value}"));
                }
                ui.label(hint);
            })
            .clicked()
            && enabled
        {
            replay = Some(ReplayRequest {
                key: member.key,
                scope: Scope::Single,
                name: member.name.to_string(),
                metric: event.metric,
                at: point.at,
            });
        }
    }
    // 两个时刻的进程数可能不同，切换时保持窗口与底部操作的位置不变。
    let rows = event.trigger.top.len().max(event.peak.top.len());
    ui.add_space(height * (rows - point.top.len()) as f32);
    replay
}
