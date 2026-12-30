use crate::{
    model::{Sample, history::LIMIT},
    ui::{
        components::{Resource, format_memory, icon, panel},
        pages::process_page::{format_cpu, process_icon},
        theme::{Theme, strong},
    },
};
use egui::{Align2, FontId, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub(super) fn show(ui: &Ui, t: Theme, rect: Rect, sample: &Sample, resource: Resource) {
    let cpu = resource == Resource::Cpu;
    let (rows, glyph, title, summary) = if cpu {
        (
            &sample.rankings.cpu,
            icons::CPU,
            "CPU 占用前 5",
            format!("整机  {}", format_cpu(sample.metrics.cpu_percent)),
        )
    } else {
        (
            &sample.rankings.memory,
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
    p.text(
        pos2(l + 57.0, y),
        Align2::LEFT_CENTER,
        title,
        strong(17.0),
        t.fg,
    );
    p.text(
        pos2(r - 18.0, y),
        Align2::RIGHT_CENTER,
        summary,
        strong(14.0),
        color,
    );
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
        return;
    }
    let height = body.height() / LIMIT as f32;
    for (i, process) in rows.iter().enumerate() {
        let area = Rect::from_min_size(
            body.min + vec2(0.0, height * i as f32),
            vec2(body.width(), height),
        );
        let hover = ui.interact(
            area,
            ui.make_persistent_id(("review-rank", resource, i)),
            Sense::hover(),
        );
        if hover.hovered() {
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
        let (glyph, fg) = process_icon(&process.name, t);
        icon(p, pos2(l + 49.0, y), glyph, 18.0, fg);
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
            process.pid,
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
        hover.on_hover_text(format!(
            "{}  ·  PID {}  ·  {}\nCPU  {}    内存  {}\n历史采样，仅供查看",
            process.name, process.pid, sample.local_time, cpu_value, mem_value
        ));
    }
}
