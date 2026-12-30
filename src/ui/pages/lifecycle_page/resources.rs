use super::{Record, Theme, action, icon, row, strong};
use crate::{
    model::{
        ProcessKey,
        history::WINDOW,
        process_history::{self, summary::Summary},
    },
    ui::{LiveView, components::format_memory, pages::process_page::format_cpu},
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::Instant;

#[derive(PartialEq)]
struct Selection {
    key: ProcessKey,
    first: Option<Instant>,
    last: Option<Instant>,
    until: Option<Instant>,
}

struct Stats {
    range: String,
    values: [(&'static str, String); 5],
}

#[derive(Default)]
pub(super) struct Resources {
    selection: Option<Selection>,
    stats: Option<Stats>,
}

impl Resources {
    /// 仅为正在查看的一条追踪记录计算摘要。首帧因过期移除时也要重新计算。
    pub fn update(&mut self, live: &LiveView, key: ProcessKey, until: Option<Instant>) {
        let selection = Selection {
            key,
            first: live.history.front().map(|s| s.at),
            last: live.history.back().map(|s| s.at),
            until,
        };
        if self.selection.as_ref() == Some(&selection) {
            return;
        }
        self.selection = Some(selection);
        self.stats = None;
        if key.started.is_none() {
            return;
        }
        let points = process_history::snapshot(&live.history, key, until);
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            let stats = Summary::from_samples(&points);
            self.stats = Some(Stats {
                range: format!("{} – {}  ·  {} 次", first.time, last.time, points.len()),
                values: [
                    ("CPU 峰值", format_cpu(stats.cpu_peak)),
                    ("CPU 平均", format_cpu(stats.cpu_average)),
                    ("内存峰值", format_memory(stats.memory_peak)),
                    ("累计读取", estimate(stats.read_bytes)),
                    ("累计写入", estimate(stats.write_bytes)),
                ],
            });
        }
    }

    pub fn append_to(&self, text: &mut String) {
        if let Some(stats) = &self.stats {
            text.push_str(&format!("\n采样区间  {}", stats.range));
            for (label, value) in &stats.values {
                text.push_str(&format!("\n{label}  {value}"));
            }
        }
    }

    pub fn show(
        &self,
        ui: &mut Ui,
        t: Theme,
        record: &Record,
        paused: bool,
        compact: bool,
    ) -> bool {
        let bar = row(ui, if compact { 29.0 } else { 40.0 });
        let p = ui.painter();
        p.hline(bar.x_range(), bar.top(), t.border());
        let expired = record
            .exited
            .is_some_and(|e| e.at.elapsed().is_ok_and(|age| age > WINDOW));
        let message = if let Some(stats) = &self.stats {
            format!("采样区间  {}", stats.range)
        } else if record.started.is_none() {
            "无法核实启动时间，未记录性能历史".into()
        } else if expired {
            "性能历史已过期，仅保留最近 10 分钟的采样".into()
        } else if paused {
            "性能刷新已暂停，恢复后可查看后台采样".into()
        } else if record.exited.is_some() {
            "未采到性能数据，进程可能在两次采样之间退出".into()
        } else {
            "暂无此进程的性能采样".into()
        };
        p.text(
            bar.left_center(),
            Align2::LEFT_CENTER,
            message,
            FontId::proportional(13.0),
            t.secondary,
        );
        if self.stats.is_none() && (!paused || expired || record.started.is_none()) {
            return false;
        }
        let link = Rect::from_center_size(
            bar.right_center() - vec2(58.0, 0.0),
            vec2(116.0, bar.height().min(31.0)),
        );
        let click = action(ui, link, "lifecycle-history");
        if click.hovered() || click.has_focus() {
            p.rect_filled(link, 7, t.blue.gamma_multiply(0.11));
        }
        p.text(
            link.center() - vec2(9.0, 0.0),
            Align2::CENTER_CENTER,
            if paused {
                "恢复并查看"
            } else {
                "查看性能历史"
            },
            strong(13.0),
            t.blue,
        );
        icon(
            p,
            link.right_center() - vec2(12.0, 0.0),
            icons::CHART_LINE_UP,
            16.0,
            t.blue,
        );
        if let Some(stats) = &self.stats {
            let cells = row(ui, if compact { 48.0 } else { 72.0 });
            let p = ui.painter();
            p.rect_filled(cells, 9, t.surface);
            let width = cells.width() / 5.0;
            let colors = [t.accent, t.accent, t.purple, t.green, t.amber];
            let dy = if compact { 10.0 } else { 13.0 };
            for (i, (label, value)) in stats.values.iter().enumerate() {
                let x = cells.left() + (i as f32 + 0.5) * width;
                let y = cells.center().y;
                if i > 0 {
                    p.vline(x - width / 2.0, y - dy * 1.5..=y + dy * 1.5, t.border());
                }
                p.text(
                    pos2(x, y - dy),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12.5),
                    t.muted,
                );
                p.text(
                    pos2(x, y + dy),
                    Align2::CENTER_CENTER,
                    value,
                    strong(if width < 106.0 { 13.0 } else { 15.0 }),
                    colors[i],
                );
            }
            ui.interact(
                cells,
                ui.make_persistent_id("lifecycle-stats"),
                egui::Sense::hover(),
            )
            .on_hover_text(
                "只统计所示区间内的有效读数。≈ 表示由相邻采样速率估算的 I/O 总量，跳过漏采时段。",
            );
        }
        click.clicked()
    }
}

fn estimate(bytes: Option<u64>) -> String {
    match bytes {
        None => "—".into(),
        Some(0) => "0 B".into(),
        Some(n) if n < 1024 => format!("≈{n} B"),
        Some(n) => {
            let mut n = n as f64;
            for unit in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
                n /= 1024.0;
                if n < 1024.0 {
                    return format!("≈{n:.1} {unit}");
                }
            }
            unreachable!()
        }
    }
}
