use super::Page;
use crate::ui::{
    components::{Resource, action, chart, header, metric_cards, panel, row},
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Rect, Stroke, Ui, pos2, vec2};

pub struct PerformancePage {
    selected: Resource,
    seconds: usize,
}

impl Default for PerformancePage {
    fn default() -> Self {
        Self {
            selected: Resource::Cpu,
            seconds: 60,
        }
    }
}

impl PerformancePage {
    pub fn select(&mut self, selected: Resource) {
        self.selected = selected;
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme) {
        header(ui, Page::Performance.title(), t);
        ui.add_space(20.0);
        if let Some(selected) = metric_cards(ui, t, Some(self.selected)) {
            self.select(selected);
            ui.ctx().request_repaint();
        }
        ui.add_space(20.0);
        let height = (ui.available_height() - 2.0).max(340.0);
        let card = row(ui, height);
        let p = ui.painter();
        panel(p, card, t);
        let resource = self.selected;
        let color = resource.color(t);
        let title = match resource {
            Resource::Cpu => "CPU 使用率",
            Resource::Memory => "内存使用率",
            Resource::Disk => "磁盘读写速度",
            Resource::Network => "网络吞吐量",
        };
        p.text(
            card.min + vec2(22.0, 32.0),
            Align2::LEFT_CENTER,
            title,
            strong(17.0),
            t.fg,
        );
        for (i, duration) in [15, 30, 60].into_iter().enumerate() {
            let center = card.right_top() + vec2(-159.0 + 55.0 * i as f32, 32.0);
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
        let plot = Rect::from_min_max(card.min + vec2(68.0, 78.0), card.max - vec2(30.0, 114.0));
        let samples = &resource.samples()[60 - self.seconds..];
        for n in 0..=4 {
            let y = plot.bottom() - plot.height() * n as f32 / 4.0;
            let value = resource.value(resource.ceiling() / 4 * n);
            p.hline(plot.x_range(), y, t.border());
            let label = if resource.unit() == "%" {
                format!("{value}%")
            } else {
                format!("{value} {}", resource.unit())
            };
            p.text(
                pos2(plot.left() - 12.0, y),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(12.5),
                t.muted,
            );
        }
        let divisions = if plot.width() < 420.0 { 3 } else { 5 };
        for n in 0..=divisions {
            let x = plot.left() + plot.width() * n as f32 / divisions as f32;
            let seconds = self.seconds - n * self.seconds / divisions;
            let label = if n == divisions {
                "现在".to_owned()
            } else {
                format!("{seconds} 秒前")
            };
            p.vline(x, plot.y_range(), t.border());
            p.text(
                pos2(x, plot.bottom() + 18.0),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.0),
                t.muted,
            );
        }
        chart(p, plot, samples, 0.0, resource.ceiling() as f32, color);
        let response = ui.interact(plot, ui.make_persistent_id("plot"), egui::Sense::hover());
        if let Some(pos) = response.hover_pos() {
            let index = (((pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0)
                * (samples.len() - 1) as f32)
                .round() as usize;
            let x = plot.left() + plot.width() * index as f32 / (samples.len() - 1) as f32;
            let y =
                plot.bottom() - plot.height() * samples[index] as f32 / resource.ceiling() as f32;
            p.vline(x, plot.y_range(), Stroke::new(1.0, color));
            p.circle_filled(pos2(x, y), 4.5, color);
            response.on_hover_text_at_pointer(format!(
                "{} 秒前   {} {}",
                samples.len() - 1 - index,
                resource.value(samples[index]),
                resource.unit()
            ));
        }

        let average =
            samples.iter().map(|&v| resource.value(v)).sum::<f32>() / samples.len() as f32;
        let peak = resource.value(*samples.iter().max().unwrap());
        let current = resource.value(*samples.last().unwrap());
        p.hline(card.x_range(), card.bottom() - 76.0, t.border());
        for (i, (label, value)) in [("当前", current), ("平均", average), ("峰值", peak)]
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
                format!("{value:.1} {}", resource.unit()),
                strong(17.0),
                if i == 0 { color } else { t.fg },
            );
        }
    }
}
