use super::{
    DailyPage, Day, Entry, Metric, Theme, action, cpu_percent, cpu_time, dialog::Detail, icon,
    memory, row, strong, tabs,
};
use crate::ui::{components::panel, pages::process_page::process_icon};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

impl DailyPage {
    pub(super) fn board(&mut self, ui: &mut Ui, t: Theme, area: Rect, ram: bool) {
        let p = ui.painter();
        let small = area.height() < 345.0;
        let side = usize::from(ram);
        let color = if ram { t.purple } else { t.blue };
        let (title, glyph) = if ram {
            ("内存占用榜", icons::MEMORY)
        } else {
            ("CPU 消耗榜", icons::CPU)
        };
        panel(p, area, t);
        let header = if small { 44.0 } else { 62.0 };
        let y = area.top() + header * 0.5;
        let badge = Rect::from_center_size(pos2(area.left() + 32.0, y), vec2(32.0, 32.0));
        p.rect_filled(badge, 9, color.gamma_multiply(0.14));
        icon(p, badge.center(), glyph, 21.0, color);
        p.text(
            pos2(area.left() + 59.0, y),
            Align2::LEFT_CENTER,
            title,
            strong(17.0),
            t.fg,
        );
        let right = pos2(area.right() - 16.0, y);
        if ram {
            let switch = Rect::from_center_size(right - vec2(60.0, 0.0), vec2(120.0, 31.0));
            if tabs(
                ui,
                t,
                switch,
                "memory-sort",
                ["平均", "峰值"],
                &mut self.peak,
                color,
            ) {
                self.reset[side] = true;
                self.rebuild();
            }
        } else {
            let label = p.text(right, Align2::RIGHT_CENTER, "累计时间", strong(13.0), color);
            icon(
                p,
                label.left_center() - vec2(12.0, 0.0),
                icons::ARROW_DOWN,
                15.0,
                color,
            );
        }
        let footer = if small { 5.0 } else { 38.0 };
        let body = Rect::from_min_max(area.min + vec2(1.0, header), area.max - vec2(1.0, footer));
        p.hline(
            area.left() + 15.0..=area.right() - 15.0,
            body.top(),
            t.border(),
        );
        let list = &self.lists[side].rows;
        let metric = if ram {
            self.memory_metric()
        } else {
            Metric::Cpu
        };
        if !small {
            let at = pos2(area.left() + 23.0, body.bottom() + 18.0);
            p.hline(
                area.left() + 15.0..=area.right() - 15.0,
                body.bottom(),
                t.border(),
            );
            let (note, explanation) = match metric {
                Metric::Cpu => (
                    "多核 CPU 时间累加",
                    "累计进程实际使用的 CPU 时间。多个核心可以同时工作，累计时间可能超过统计时长。\n平均 CPU 按整机在有效时段的总算力计算。",
                ),
                Metric::Memory => (
                    "按有效统计时长加权",
                    "先累计每次工作集占用量与采样间隔的乘积，再除以当天有效统计时长。\n进程未运行的时段没有贡献，共享内存可能被多个进程重复计算。",
                ),
                Metric::Peak => (
                    "按单次采样的最高值排序",
                    "同名合并时按同一时刻所有同名进程工作集之和取峰值。",
                ),
            };
            icon(p, at, icons::INFO, 16.0, t.muted);
            p.text(
                at + vec2(14.0, 0.0),
                Align2::LEFT_CENTER,
                note,
                FontId::proportional(12.5),
                t.muted,
            );
            p.text(
                pos2(area.right() - 18.0, at.y),
                Align2::RIGHT_CENTER,
                if self.individual {
                    format!("前 {} 名 · {} 条", crate::model::daily::LIMIT, list.len())
                } else {
                    format!("{} 条", list.len())
                },
                FontId::proportional(12.5),
                t.muted,
            );
            let line = Rect::from_min_max(body.left_bottom(), area.max);
            ui.interact(
                line,
                ui.scope_id().with(("daily-info", ram)),
                egui::Sense::hover(),
            )
            .on_hover_text(explanation);
        }
        if list.is_empty() {
            let hint = if self.report.error.is_some() && !self.loaded {
                "采集暂不可用"
            } else if !self.loaded {
                "正在读取本机进程…"
            } else if self.yesterday && self.day().is_none_or(|d| d.covered_us == 0) {
                "昨天没有有效统计"
            } else if self.day().is_none_or(|d| d.covered_us == 0) {
                "正在等待下一次采样…"
            } else if !self.query.trim().is_empty() {
                "没有匹配的上榜进程"
            } else if ram {
                "暂无可用的内存读数"
            } else {
                "尚未记录到 CPU 消耗"
            };
            let at = body.center() - vec2(0.0, if small { 0.0 } else { 6.0 });
            if !small {
                icon(
                    p,
                    at - vec2(0.0, 38.0),
                    icons::CHART_BAR_HORIZONTAL,
                    35.0,
                    t.muted,
                );
            }
            p.text(at, Align2::CENTER_CENTER, hint, strong(14.5), t.secondary);
            if !small && self.yesterday && self.day().is_none() {
                p.text(
                    at + vec2(0.0, 27.0),
                    Align2::CENTER_CENTER,
                    "有采样的日期才会产生排行",
                    FontId::proportional(13.0),
                    t.muted,
                );
            }
            return;
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("daily-board", ram))
            .min_scrolled_height(0.0)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset[side]) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let Some(day) = self.day() else { return };
        let top = self.lists[side].leader;
        // 尽量完整显示最后一行，避免默认窗口下最后一个进程的指标被底栏截断。
        let preferred = if small { 55.0 } else { 64.0 };
        let count = (body.height() / preferred).round().max(1.0);
        let height = (body.height() / count).clamp(49.0, 74.0);
        let mut table = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut open = None;
        scroll.show_rows(&mut table, height, list.len(), |ui, range| {
            for i in range {
                let (index, id) = list[i];
                let entry = &day.rows[id];
                let rect = row(ui, height);
                let response = action(ui, rect, ("daily-row", ram, &entry.name, entry.key));
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if response.hovered() || response.has_focus() {
                    p.rect_filled(rect, 6, t.surface);
                }
                let y = rect.center().y;
                let left = rect.left();
                let end = rect.right() - 19.0;
                let rank = pos2(left + 24.0, y);
                let fg = if index < 3 {
                    let medal = [t.amber, t.secondary, t.accent][index];
                    p.rect_filled(
                        Rect::from_center_size(rank, vec2(24.0, 24.0)),
                        7,
                        medal.gamma_multiply(0.14),
                    );
                    medal
                } else {
                    t.muted
                };
                p.text(
                    rank,
                    Align2::CENTER_CENTER,
                    (index + 1).to_string(),
                    strong(13.0),
                    fg,
                );
                let logo = pos2(left + 61.0, y);
                let (glyph, tint) = process_icon(&entry.name, t);
                p.rect_filled(
                    Rect::from_center_size(logo, vec2(31.0, 31.0)),
                    8,
                    tint.gamma_multiply(0.12),
                );
                icon(&p, logo, glyph, 19.0, tint);
                let text = pos2(left + 88.0, y - 8.5);
                let width = end - text.x - 119.0;
                let name_width = if let Some(key) = entry.key {
                    let pid = p.text(
                        text + vec2(width, 0.5),
                        Align2::RIGHT_CENTER,
                        format!("PID {}", key.pid),
                        FontId::monospace(11.0),
                        t.muted,
                    );
                    width - pid.width() - 8.0
                } else {
                    width
                };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    entry.name.clone(),
                    strong(14.0),
                    t.fg,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(name_width.max(1.0));
                let label = p.layout_job(job);
                p.galley(text - vec2(0.0, label.size().y / 2.0), label, t.fg);
                let track = Rect::from_min_size(pos2(text.x, y + 8.5), vec2(width, 5.0));
                p.rect_filled(track, 3, t.line);
                let w = (width * (entry.score(metric) as f64 / top as f64) as f32).max(2.0);
                p.rect_filled(Rect::from_min_size(track.min, vec2(w, 5.0)), 3, color);
                let (main, sub) = values(entry, day, metric);
                p.text(
                    pos2(end, y - 9.0),
                    Align2::RIGHT_CENTER,
                    main,
                    strong(15.0),
                    color,
                );
                p.text(
                    pos2(end, y + 11.0),
                    Align2::RIGHT_CENTER,
                    sub,
                    FontId::proportional(11.8),
                    t.muted,
                );
                p.hline(left + 16.0..=end, rect.bottom() - 0.5, t.border());
                if response.clicked() {
                    open = Some(Detail::capture(day, entry, index + 1, metric));
                }
            }
        });
        if open.is_some() {
            self.detail = open
        }
    }
}

fn values(entry: &Entry, day: &Day, metric: Metric) -> (String, String) {
    match metric {
        Metric::Cpu => (
            cpu_time(entry.cpu_us),
            format!("平均 {}", cpu_percent(entry, day)),
        ),
        Metric::Memory => (
            memory(entry.average_memory(day)),
            format!("峰值 {}", memory(Some(entry.peak_bytes))),
        ),
        Metric::Peak => (
            memory(Some(entry.peak_bytes)),
            format!("平均 {}", memory(entry.average_memory(day))),
        ),
    }
}
