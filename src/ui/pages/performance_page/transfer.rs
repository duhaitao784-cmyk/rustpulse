use super::plot::{self, Plot, Series, reading};
use crate::ui::{
    LiveView,
    components::{Resource, icon},
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub(super) fn show(
    ui: &Ui,
    t: Theme,
    card: Rect,
    resource: Resource,
    live: &LiveView,
    seconds: usize,
) -> Option<std::time::Instant> {
    let p = ui.painter();
    let (labels, data) = match resource {
        Resource::Disk => (
            ["读取", "写入"],
            [
                Series::new(live, seconds, |m| m.disk_read_mb_sec),
                Series::new(live, seconds, |m| m.disk_write_mb_sec),
            ],
        ),
        Resource::Network => (
            ["下载", "上传"],
            [
                Series::new(live, seconds, |m| m.download_mbps),
                Series::new(live, seconds, |m| m.upload_mbps),
            ],
        ),
        _ => unreachable!("仅磁盘和网络显示双向速率"),
    };
    let wide = card.width() >= 640.0;
    let top = card.top() + 62.0;
    let height = (card.bottom() - top) / 2.0;
    let padding = card.left() + 22.0..=card.right() - 22.0;
    p.hline(padding.clone(), top, t.border());
    p.hline(padding, top + height, t.border());

    let plots = [0, 1].map(|i| {
        let label = labels[i];
        let (glyph, color) = if i == 0 {
            (icons::ARROW_DOWN_LEFT, resource.color(t))
        } else {
            (icons::ARROW_UP_RIGHT, t.blue)
        };
        let origin = pos2(card.left() + 22.0, top + i as f32 * height);
        let center = origin + vec2(0.0, height / 2.0);
        let at = if wide {
            center + vec2(0.0, -62.0)
        } else {
            origin + vec2(0.0, 27.0)
        };
        let badge = Rect::from_center_size(at + vec2(14.0, 0.0), vec2(28.0, 28.0));
        p.rect_filled(badge, 7, color.gamma_multiply(0.14));
        icon(p, badge.center(), glyph, 18.0, color);
        p.text(
            at + vec2(38.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            strong(16.0),
            t.fg,
        );
        let current = reading(resource, data[i].current);
        if wide {
            p.text(
                center - vec2(0.0, 17.0),
                Align2::LEFT_CENTER,
                current,
                strong(24.0),
                color,
            );
            p.vline(
                origin.x + 179.0,
                origin.y + 20.0..=origin.y + height - 20.0,
                t.border(),
            );
        } else {
            p.text(
                pos2(card.right() - 22.0, at.y),
                Align2::RIGHT_CENTER,
                current,
                strong(20.0),
                color,
            );
        }
        for (n, (name, value)) in [("平均", data[i].average), ("峰值", data[i].peak)]
            .into_iter()
            .enumerate()
        {
            let value = reading(resource, value);
            if wide {
                let start = center + vec2(0.0, 30.0 + 28.0 * n as f32);
                p.text(
                    start,
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(13.0),
                    t.muted,
                );
                p.text(
                    start + vec2(158.0, 0.0),
                    Align2::RIGHT_CENTER,
                    value,
                    strong(14.0),
                    t.secondary,
                );
            } else {
                let left = n == 0;
                let x = if left { origin.x } else { card.right() - 22.0 };
                let align = if left {
                    Align2::LEFT_CENTER
                } else {
                    Align2::RIGHT_CENTER
                };
                p.text(
                    pos2(x, origin.y + 56.0),
                    align,
                    format!("{name}  {value}"),
                    FontId::proportional(13.0),
                    t.secondary,
                );
            }
        }
        let start = if wide {
            vec2(274.0, 26.0)
        } else {
            vec2(67.0, 85.0)
        };
        let rect = Rect::from_min_max(
            origin + start,
            pos2(card.right() - 32.0, origin.y + height - 44.0),
        );
        Plot {
            rect,
            label,
            resource,
            color,
            data: &data[i],
        }
    });
    plot::draw(ui, t, live, seconds, &plots)
}
