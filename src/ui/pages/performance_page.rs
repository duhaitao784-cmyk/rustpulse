mod cpu;
mod memory;
mod plot;
mod review;
mod transfer;

use super::{Page, ReplayRequest};
use crate::ui::{
    LiveView,
    components::{Resource, action, format_memory, metric_cards, panel, row},
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use plot::{Plot, Series};
use review::Review;
use std::time::Instant;

pub struct PerformancePage {
    selected: Resource,
    seconds: usize,
    processor: Option<usize>,
    review: Option<Review>,
}

impl Default for PerformancePage {
    fn default() -> Self {
        Self {
            selected: Resource::Cpu,
            seconds: 60,
            processor: None,
            review: None,
        }
    }
}

impl PerformancePage {
    pub fn select(&mut self, selected: Resource) {
        self.selected = selected;
        self.processor = None;
        self.review = None;
    }

    pub fn reviewing(&self) -> bool {
        self.review.is_some()
    }

    pub fn take_replay(&mut self) -> Option<ReplayRequest> {
        self.review.as_mut()?.replay.take()
    }

    pub fn review_alert(&mut self, metric: crate::model::alerts::Metric, at: Instant) {
        use crate::model::alerts::Metric;
        self.select(match metric {
            Metric::Cpu => Resource::Cpu,
            Metric::Memory => Resource::Memory,
        });
        self.review = Some(Review::new(at, self.selected, None));
    }

    fn open_review(&mut self, ui: &Ui, at: Instant) {
        self.review = Some(Review::new(at, self.selected, self.processor));
        ui.ctx().request_repaint();
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme, live: &mut LiveView, shortcuts: bool) {
        if let Some(review) = &mut self.review {
            if review.show(ui, t, live, shortcuts) {
                self.review = None;
                live.paused = false;
                ui.ctx().request_repaint();
            }
            return;
        }
        let top = live.header(ui, Page::Performance, t);
        if let Some(at) = review::entry(ui, t, top, live) {
            self.open_review(ui, at);
        }
        let gap = if ui.available_height() < 470.0 {
            8.0
        } else {
            18.0
        };
        ui.add_space(gap);
        if let Some(selected) = metric_cards(ui, t, live, Some(self.selected)) {
            self.select(selected);
            ui.ctx().request_repaint();
        }
        ui.add_space(gap);
        let height = ui.available_height() - 2.0;
        if matches!(self.selected, Resource::Disk | Resource::Network) {
            let title = if self.selected == Resource::Disk {
                "磁盘读写速度"
            } else {
                "网络吞吐量"
            };
            let min_height = if ui.available_width() >= 640.0 {
                354.0
            } else {
                560.0
            };
            let card = row(ui, height.max(min_height));
            self.header(ui, t, card, title);
            if let Some(at) = transfer::show(ui, t, card, self.selected, live, self.seconds) {
                self.open_review(ui, at);
            }
            return;
        }

        let (main, details) = if ui.available_width() >= 800.0 && height >= 320.0 {
            // 处理器网格可以独立滚动，内存详情需要额外留出四行读数。
            let minimum = if self.selected == Resource::Cpu {
                320.0
            } else {
                388.0
            };
            let body = row(ui, height.max(minimum));
            let mid = body.center().x;
            (
                Rect::from_min_max(body.min, pos2(mid - 8.0, body.bottom())),
                Rect::from_min_max(pos2(mid + 8.0, body.top()), body.max),
            )
        } else {
            let main = row(ui, height.clamp(268.0, 350.0));
            ui.add_space(16.0);
            (main, row(ui, 500.0))
        };
        let latest = live.latest().map(|sample| &sample.metrics);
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
        if let Some(at) = self.usage(ui, t, main, live, &title, subtitle) {
            self.open_review(ui, at);
        }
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
        let mut right = card.right() - 18.0;
        for (duration, label) in [
            (crate::model::history::WINDOW.as_secs() as usize, "10 分钟"),
            (60, "60 秒"),
            (30, "30 秒"),
            (15, "15 秒"),
        ] {
            let width = if duration > 60 { 68.0 } else { 52.0 };
            let center = pos2(right - width / 2.0, card.top() + 32.0);
            let rect = Rect::from_center_size(center, vec2(width, 28.0));
            right -= width + 3.0;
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
                label,
                FontId::proportional(13.0),
                if selected { color } else { t.muted },
            );
            if response.clicked() {
                self.seconds = duration;
                ui.ctx().request_repaint();
            }
        }
    }

    fn usage(
        &self,
        ui: &Ui,
        t: Theme,
        card: Rect,
        live: &LiveView,
        title: &str,
        subtitle: String,
    ) -> Option<Instant> {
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
            rect: Rect::from_min_max(
                card.min + vec2(64.0, if card.height() < 320.0 { 80.0 } else { 98.0 }),
                card.max - vec2(32.0, 120.0),
            ),
            label: title,
            resource,
            color,
            data: &data,
        };
        let clicked = plot::draw(ui, t, live, self.seconds, &[plot]);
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
            if i > 0 {
                p.vline(
                    x - card.width() / 6.0,
                    card.bottom() - 60.0..=card.bottom() - 16.0,
                    t.border(),
                );
            }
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
        clicked
    }
}
