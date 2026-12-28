use super::{action, icon, panel, row};
use crate::ui::theme::{Theme, strong};
use egui::{
    Align2, Color32, FontId, Mesh, Painter, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Resource {
    #[default]
    Cpu,
    Memory,
    Disk,
    Network,
}

impl Resource {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "内存",
            Self::Disk => "磁盘",
            Self::Network => "网络",
        }
    }

    pub fn color(self, t: Theme) -> Color32 {
        match self {
            Self::Cpu => t.blue,
            Self::Memory => t.purple,
            Self::Disk => t.green,
            Self::Network => t.amber,
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Cpu | Self::Memory => "%",
            Self::Disk => "MB/s",
            Self::Network => "Mbps",
        }
    }

    pub fn value(self, sample: u8) -> f32 {
        match self {
            Self::Cpu | Self::Memory => sample as f32,
            Self::Disk | Self::Network => sample as f32 / 10.0,
        }
    }

    pub fn ceiling(self) -> u8 {
        match self {
            Self::Cpu | Self::Memory | Self::Network => 100,
            Self::Disk => 200,
        }
    }

    pub fn samples(self) -> &'static [u8; 61] {
        crate::ui::preview::samples(self)
    }
}

pub fn metric_cards(ui: &mut Ui, theme: Theme, selected: Option<Resource>) -> Option<Resource> {
    let columns = if ui.available_width() >= 660.0 { 4 } else { 2 };
    let height = if columns == 4 { 122.0 } else { 82.0 };
    let gap = 12.0;
    let bounds = row(
        ui,
        if columns == 4 {
            height
        } else {
            height * 2.0 + gap
        },
    );
    let width = (bounds.width() + gap) / columns as f32 - gap;
    let mut clicked = None;
    let p = ui.painter();
    for (index, (resource, glyph)) in [
        (Resource::Cpu, icons::CPU),
        (Resource::Memory, icons::MEMORY),
        (Resource::Disk, icons::HARD_DRIVE),
        (Resource::Network, icons::WIFI_HIGH),
    ]
    .into_iter()
    .enumerate()
    {
        let at = bounds.min
            + vec2(
                (index % columns) as f32 * (width + gap),
                (index / columns) as f32 * (height + gap),
            );
        let rect = Rect::from_min_size(at, vec2(width, height));
        let color = resource.color(theme);
        let response = action(ui, rect, ("metric", resource));
        panel(p, rect, theme);
        if Some(resource) == selected || response.hovered() || response.has_focus() {
            p.rect_stroke(rect, 12, Stroke::new(1.5, color), StrokeKind::Inside);
        }
        let y = if columns == 4 { 26.0 } else { 22.0 };
        icon(p, at + vec2(25.0, y), glyph, 20.0, color);
        p.text(
            at + vec2(43.0, y),
            Align2::LEFT_CENTER,
            resource.name(),
            strong(14.0),
            theme.secondary,
        );
        let value = resource.value(*resource.samples().last().unwrap());
        let number = p.text(
            at + vec2(16.0, y + 31.0),
            Align2::LEFT_CENTER,
            value,
            strong(if columns == 4 { 29.0 } else { 22.0 }),
            theme.fg,
        );
        p.text(
            number.right_center() + vec2(5.0, 4.0),
            Align2::LEFT_CENTER,
            resource.unit(),
            FontId::proportional(14.0),
            theme.secondary,
        );
        let plot = if columns == 4 {
            Rect::from_min_max(at + vec2(14.0, 72.0), rect.max - vec2(14.0, 10.0))
        } else {
            Rect::from_min_max(at + vec2(108.0, 27.0), rect.max - vec2(12.0, 15.0))
        };
        if plot.width() >= 50.0 {
            let data = &resource.samples()[30..];
            let peak = *data.iter().max().unwrap() as f32;
            let low = *data.iter().min().unwrap() as f32;
            chart(p, plot, data, (low - 10.0).max(0.0), peak + 4.0, color);
        }
        if response.clicked() {
            clicked = Some(resource);
        }
        if selected.is_none() {
            response.on_hover_text(format!("查看{}性能", resource.name()));
        }
    }
    clicked
}

/// 折线与其下方的渐变共用采样点，避免缩放时出现错位。
pub fn chart(p: &Painter, rect: Rect, samples: &[u8], low: f32, high: f32, color: Color32) {
    if samples.len() < 2 || high <= low {
        return;
    }
    let mut points = Vec::with_capacity(samples.len());
    let mut fill = Mesh::default();
    for (i, &sample) in samples.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / (samples.len() - 1) as f32;
        let height = ((sample as f32 - low) / (high - low)).clamp(0.0, 1.0);
        let point = pos2(x, rect.bottom() - height * rect.height());
        points.push(point);
        fill.colored_vertex(point, color.gamma_multiply(0.25));
        fill.colored_vertex(pos2(x, rect.bottom()), Color32::TRANSPARENT);
        if i > 0 {
            let n = 2 * i as u32;
            fill.add_triangle(n - 2, n - 1, n);
            fill.add_triangle(n, n - 1, n + 1);
        }
    }
    p.add(Shape::mesh(fill));
    p.line(
        points,
        Stroke::new(if rect.height() > 80.0 { 2.3 } else { 1.65 }, color),
    );
}
