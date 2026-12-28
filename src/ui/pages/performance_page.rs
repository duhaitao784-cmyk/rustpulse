use super::Page;
use crate::ui::{
    LiveView,
    components::{Resource, action, chart, metric_cards, panel, row},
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
        let margin = if resource.unit() == "%" { 68.0 } else { 96.0 };
        let plot = Rect::from_min_max(card.min + vec2(margin, 78.0), card.max - vec2(30.0, 114.0));
        let samples = resource.series(live, self.seconds as f32);
        let peak = samples.iter().map(|p| p.1).reduce(f32::max);
        let ceiling = resource.ceiling(peak.unwrap_or(0.0));
        for n in 0..=4 {
            let y = plot.bottom() - plot.height() * n as f32 / 4.0;
            let value = ceiling * n as f32 / 4.0;
            p.hline(plot.x_range(), y, t.border());
            let label = if resource.unit() == "%" {
                format!("{value}%")
            } else {
                format!("{value:.1} {}", resource.unit())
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
                if live.paused { "暂停时" } else { "现在" }.to_owned()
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
        chart(p, plot, &samples, self.seconds as f32, 0.0..=ceiling, color);
        if samples.is_empty() {
            let message = live.error.unwrap_or(if live.history.len() < 2 {
                "正在采集本机数据…"
            } else {
                "暂时无法获取这项指标"
            });
            p.text(
                plot.center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(14.0),
                t.secondary,
            );
        }
        let response = ui.interact(plot, ui.make_persistent_id("plot"), egui::Sense::hover());
        if let Some(pos) = response.hover_pos() {
            let age = (plot.right() - pos.x) / plot.width() * self.seconds as f32;
            if let Some(&(seconds, value)) = samples
                .iter()
                .min_by(|a, b| (a.0 - age).abs().total_cmp(&(b.0 - age).abs()))
                .filter(|point| (point.0 - age).abs() <= 0.8)
            {
                let x = plot.right() - plot.width() * seconds / self.seconds as f32;
                let y = plot.bottom() - plot.height() * value / ceiling;
                p.vline(x, plot.y_range(), Stroke::new(1.0, color));
                p.circle_filled(pos2(x, y), 4.5, color);
                response.on_hover_text_at_pointer(format!(
                    "{seconds:.0} 秒前   {} {}",
                    resource.format(Some(value)),
                    resource.unit()
                ));
            }
        }

        let average = (!samples.is_empty())
            .then(|| samples.iter().map(|p| p.1).sum::<f32>() / samples.len() as f32);
        let current = resource.current(live);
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
                format!("{} {}", resource.format(value), resource.unit()),
                strong(17.0),
                if i == 0 { color } else { t.fg },
            );
        }
    }
}
