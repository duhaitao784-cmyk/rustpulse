mod cpu;
mod memory;
mod plot;
mod transfer;

use super::Page;
use crate::ui::{
    LiveView,
    components::{Resource, action, format_memory, metric_cards, panel, row},
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use plot::{Plot, Series};

pub struct PerformancePage {
    selected: Resource,
    seconds: usize,
    processor: Option<usize>,
}

impl Default for PerformancePage {
    fn default() -> Self {
        Self {
            selected: Resource::Cpu,
            seconds: 60,
            processor: None,
        }
    }
}

impl PerformancePage {
    pub fn select(&mut self, selected: Resource) {
        self.selected = selected;
        self.processor = None;
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme, live: &mut LiveView) {
        let top = live.header(ui, Page::Performance.title(), t);
        if let Some(latest) = live.history.back() {
            ui.painter().text(
                top.right_center(),
                Align2::RIGHT_CENTER,
                format!("采样于 {}", latest.local_time),
                FontId::proportional(13.0),
                t.muted,
            );
        }
        ui.add_space(20.0);
        if let Some(selected) = metric_cards(ui, t, live, Some(self.selected)) {
            self.select(selected);
            ui.ctx().request_repaint();
        }
        ui.add_space(20.0);
        let height = ui.available_height() - 2.0;
        if matches!(self.selected, Resource::Disk | Resource::Network) {
            let title = if self.selected == Resource::Disk {
                "磁盘读写速度"
            } else {
                "网络吞吐量"
            };
            let min_height = if ui.available_width() >= 640.0 {
                430.0
            } else {
                560.0
            };
            let card = row(ui, height.max(min_height));
            self.header(ui, t, card, title);
            transfer::show(ui, t, card, self.selected, live, self.seconds);
            return;
        }

        let (main, details) = if ui.available_width() >= 800.0 {
            let body = row(ui, height.max(440.0));
            let mid = body.center().x;
            (
                Rect::from_min_max(body.min, pos2(mid - 8.0, body.bottom())),
                Rect::from_min_max(pos2(mid + 8.0, body.top()), body.max),
            )
        } else {
            let main = row(ui, 350.0);
            ui.add_space(16.0);
            (main, row(ui, 500.0))
        };
        let latest = live.history.back().map(|sample| &sample.metrics);
        let (title, subtitle) = if self.selected == Resource::Cpu {
            let count = latest.map_or(0, |m| m.logical_cpus.len());
            self.processor = self.processor.filter(|&i| i < count);
            let title = self
                .processor
                .map_or_else(|| "CPU 使用率".into(), |i| format!("CPU {i} 使用率"));
            let model = latest
                .map(|m| m.cpu_model.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("处理器型号暂不可用");
            (title, model.to_owned())
        } else {
            let memory = latest.and_then(|m| m.memory);
            let subtitle = format!(
                "已用 {}  /  共 {}",
                format_memory(memory.map(|m| m.used_bytes())),
                format_memory(memory.map(|m| m.total_bytes))
            );
            ("内存使用率".into(), subtitle)
        };
        self.header(ui, t, main, &title);
        panel(ui.painter(), details, t);
        if self.selected == Resource::Cpu {
            cpu::show(ui, t, details, live, self.seconds, &mut self.processor);
        } else {
            memory::show(ui, t, details, latest.and_then(|m| m.memory));
        }
        self.usage(ui, t, main, live, &title, subtitle);
    }

    fn header(&mut self, ui: &Ui, t: Theme, card: Rect, label: &str) {
        let p = ui.painter();
        panel(p, card, t);
        p.text(
            card.min + vec2(22.0, 32.0),
            Align2::LEFT_CENTER,
            label,
            strong(17.0),
            t.fg,
        );
        let color = self.selected.color(t);
        for (i, duration) in [15, 30, 60].into_iter().enumerate() {
            let center = card.right_top() + vec2(-156.0 + 55.0 * i as f32, 32.0);
            let rect = Rect::from_center_size(center, vec2(52.0, 28.0));
            let response = action(ui, rect, ("duration", duration));
            let selected = self.seconds == duration;
            if selected || response.hovered() || response.has_focus() {
                p.rect_filled(
                    rect,
                    6,
                    if selected {
                        color.gamma_multiply(0.14)
                    } else {
                        t.surface
                    },
                );
            }
            p.text(
                center,
                Align2::CENTER_CENTER,
                format!("{duration} 秒"),
                FontId::proportional(13.0),
                if selected { color } else { t.muted },
            );
            if response.clicked() {
                self.seconds = duration;
                ui.ctx().request_repaint();
            }
        }
    }

    fn usage(&self, ui: &Ui, t: Theme, card: Rect, live: &LiveView, title: &str, subtitle: String) {
        let p = ui.painter();
        let mut job =
            egui::text::LayoutJob::simple_singleline(subtitle, FontId::proportional(13.0), t.muted);
        job.wrap = egui::text::TextWrapping::truncate_at_width(card.width() - 44.0);
        p.galley(card.min + vec2(22.0, 49.0), p.layout_job(job), t.muted);

        let resource = self.selected;
        let color = resource.color(t);
        let data = Series::new(live, self.seconds, |m| {
            if resource == Resource::Memory {
                Some(m.memory?.percent())
            } else if let Some(i) = self.processor {
                *m.logical_cpus.get(i)?
            } else {
                m.cpu_percent
            }
        });
        let plot = Plot {
            rect: Rect::from_min_max(card.min + vec2(64.0, 98.0), card.max - vec2(32.0, 120.0)),
            label: title,
            resource,
            color,
            data: &data,
        };
        plot::draw(ui, t, live, self.seconds, &[plot]);
        p.hline(card.x_range(), card.bottom() - 76.0, t.border());
        for (i, (label, value)) in [
            ("当前", data.current),
            ("平均", data.average),
            ("峰值", data.peak),
        ]
        .into_iter()
        .enumerate()
        {
            let x = card.left() + card.width() * (i as f32 + 0.5) / 3.0;
            p.text(
                pos2(x, card.bottom() - 54.0),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(13.0),
                t.muted,
            );
            p.text(
                pos2(x, card.bottom() - 28.0),
                Align2::CENTER_CENTER,
                plot::reading(resource, value),
                strong(17.0),
                if i == 0 { color } else { t.fg },
            );
        }
    }
}
