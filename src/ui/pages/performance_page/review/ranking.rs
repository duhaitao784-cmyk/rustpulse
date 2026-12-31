use crate::{
    model::{Sample, alerts::Metric, history::LIMIT},
    ui::{
        components::{Resource, action, format_memory, icon, panel},
        pages::{
            ReplayRequest,
            process_page::{format_cpu, process_icon},
        },
        theme::{Theme, strong},
    },
};
use egui::{Align2, FontId, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub(super) fn show(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    sample: &Sample,
    metric: Metric,
) -> Option<ReplayRequest> {
    let cpu = metric == Metric::Cpu;
    let (rows, resource, glyph, title, summary) = if cpu {
        (
            &sample.rankings.cpu,
            Resource::Cpu,
            icons::CPU,
            "CPU 占用前 5",
            format!("整机  {}", format_cpu(sample.metrics.cpu_percent)),
        )
    } else {
        (
            &sample.rankings.memory,
            Resource::Memory,
            icons::MEMORY,
            "内存占用前 5",
            format!(
                "已用  {}",
                format_memory(sample.metrics.memory.map(|m| m.used_bytes()))
            ),
        )
    };
    let p = ui.painter();
    panel(p, rect, t);
    let color = resource.color(t);
    let (l, r) = (rect.left(), rect.right());
    let y = rect.top() + 28.0;
    let badge = Rect::from_center_size(pos2(l + 32.0, y), vec2(30.0, 30.0));
    p.rect_filled(badge, 8, color.gamma_multiply(0.14));
    icon(p, badge.center(), glyph, 19.0, color);
    let title = p.text(
        pos2(l + 57.0, y),
        Align2::LEFT_CENTER,
        title,
        strong(17.0),
        t.fg,
    );
    let summary = p.text(
        pos2(r - 18.0, y),
        Align2::RIGHT_CENTER,
        summary,
        strong(14.0),
        color,
    );
    if summary.left() - title.right() >= 128.0 && rows.iter().any(|r| r.key.started.is_some()) {
        p.text(
            title.right_center() + vec2(14.0, 0.0),
            Align2::LEFT_CENTER,
            "单击进程查看曲线",
            FontId::proportional(12.5),
            t.muted,
        );
    }
    let head = Rect::from_min_size(rect.min + vec2(1.0, 56.0), vec2(rect.width() - 2.0, 30.0));
    p.rect_filled(head, 0, t.surface);
    let pid_x = r - 181.0;
    let cpu_x = r - 108.0;
    let mem_x = r - 18.0;
    let name_x = l + 68.0;
    for (x, label, align, highlighted) in [
        (l + 22.0, "#", Align2::CENTER_CENTER, false),
        (l + 44.0, "进程名称", Align2::LEFT_CENTER, false),
        (pid_x, "PID", Align2::RIGHT_CENTER, false),
        (cpu_x, "CPU", Align2::RIGHT_CENTER, cpu),
        (mem_x, "内存", Align2::RIGHT_CENTER, !cpu),
    ] {
        let text = p.text(
            pos2(x, head.center().y),
            align,
            label,
            strong(12.5),
            if highlighted { color } else { t.muted },
        );
        if highlighted {
            icon(
                p,
                text.left_center() - vec2(10.0, 0.0),
                icons::ARROW_DOWN,
                13.0,
                color,
            );
        }
    }
    let body = Rect::from_min_max(head.left_bottom(), rect.max - vec2(1.0, 7.0));
    if rows.is_empty() {
        let msg = if cpu {
            "本次采样没有有效的进程 CPU 读数"
        } else {
            "本次采样没有有效的进程内存读数"
        };
        p.text(
            body.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.0),
            t.muted,
        );
        return None;
    }
    let mut replay = None;
    let height = body.height() / LIMIT as f32;
    for (i, process) in rows.iter().enumerate() {
        let area = Rect::from_min_size(
            body.min + vec2(0.0, height * i as f32),
            vec2(body.width(), height),
        );
        let id = ("review-rank", metric, sample.at, process.key);
        let (response, hint) = if process.key.started.is_some() {
            let click = action(ui, area, id);
            if click.clicked() {
                replay = Some(ReplayRequest {
                    key: process.key,
                    scope: crate::model::process_group::Scope::Single,
                    name: process.name.to_string(),
                    metric,
                    at: Some(sample.at),
                });
            }
            (click, "点击查看此进程的性能历史")
        } else {
            (
                ui.interact(area, ui.make_persistent_id(id), Sense::hover()),
                "采样时未能核实启动时间，无法查看此进程的曲线",
            )
        };
        if response.hovered() || response.has_focus() {
            p.rect_filled(area, 0, t.surface);
        }
        if i > 0 {
            p.hline(l + 16.0..=r - 16.0, area.top(), t.border());
        }
        let y = area.center().y;
        p.text(
            pos2(l + 22.0, y),
            Align2::CENTER_CENTER,
            i + 1,
            strong(14.0),
            if i < 3 { color } else { t.muted },
        );
        process_icon(p, pos2(l + 49.0, y), &process.name, t, None);
        let mut job = egui::text::LayoutJob::simple_singleline(
            process.name.to_string(),
            FontId::proportional(14.0),
            t.fg,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((pid_x - name_x - 65.0).max(1.0));
        let name = p.layout_job(job);
        p.galley(pos2(name_x, y - name.size().y / 2.0), name, t.fg);
        p.text(
            pos2(pid_x, y),
            Align2::RIGHT_CENTER,
            process.key.pid,
            FontId::proportional(13.0),
            t.secondary,
        );
        let cpu_value = format_cpu(process.cpu_percent);
        let mem_value = format_memory(process.memory_bytes);
        for (x, text, active) in [(cpu_x, &cpu_value, cpu), (mem_x, &mem_value, !cpu)] {
            let (font, fg) = if active {
                (strong(14.0), color)
            } else {
                (FontId::proportional(13.0), t.secondary)
            };
            p.text(pos2(x, y), Align2::RIGHT_CENTER, text, font, fg);
        }
        response.on_hover_text(format!(
            "{}  ·  PID {}  ·  {}\nCPU  {}    内存  {}\n{hint}",
            process.name, process.key.pid, sample.local_time, cpu_value, mem_value
        ));
    }
    replay
}
