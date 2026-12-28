use super::Page;
use crate::ui::{
    components::{icon, panel, preview_header, row},
    preview, pulse,
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub fn system_page(ui: &mut Ui, t: Theme) {
    preview_header(ui, Page::System.title(), t);
    ui.add_space(20.0);
    let banner = row(ui, 142.0);
    let p = ui.painter();
    panel(p, banner, t);
    if banner.width() > 580.0 {
        let wave = Rect::from_min_max(
            banner.min + vec2(banner.width() * 0.47, -126.0),
            banner.max - vec2(1.0, 0.0),
        );
        pulse::paint(&p.with_clip_rect(banner.shrink(2.0)), wave);
    }
    let pc = banner.left_center() + vec2(57.0, 0.0);
    p.rect_filled(
        Rect::from_center_size(pc, vec2(66.0, 66.0)),
        16,
        t.accent.gamma_multiply(0.12),
    );
    icon(p, pc, icons::DESKTOP_TOWER, 37.0, t.accent);
    p.text(
        pc + vec2(56.0, -16.0),
        Align2::LEFT_CENTER,
        preview::DEVICE_NAME,
        strong(23.0),
        t.fg,
    );
    p.text(
        pc + vec2(56.0, 17.0),
        Align2::LEFT_CENTER,
        preview::EDITION,
        FontId::proportional(15.0),
        t.secondary,
    );

    ui.add_space(18.0);
    let wide = ui.available_width() >= 780.0;
    let h = if wide {
        (ui.available_height() - 2.0).clamp(355.0, 460.0)
    } else {
        330.0
    };
    let bounds = row(ui, if wide { h } else { h * 2.0 + 16.0 });
    let width = if wide {
        (bounds.width() - 16.0) * 0.5
    } else {
        bounds.width()
    };
    let p = ui.painter();
    for (i, (title, glyph, details)) in preview::SPECS.into_iter().enumerate() {
        let offset = if wide {
            vec2(width + 16.0, 0.0)
        } else {
            vec2(0.0, h + 16.0)
        };
        let card = Rect::from_min_size(bounds.min + offset * i as f32, vec2(width, h));
        panel(p, card, t);
        icon(
            p,
            card.min + vec2(31.0, 31.0),
            glyph,
            21.0,
            if i == 0 { t.purple } else { t.blue },
        );
        p.text(
            card.min + vec2(51.0, 31.0),
            Align2::LEFT_CENTER,
            title,
            strong(17.0),
            t.fg,
        );
        let step = (card.height() - 72.0) / details.len() as f32;
        for (index, (label, value)) in details.into_iter().enumerate() {
            let top = card.top() + 60.0 + step * index as f32;
            p.hline(card.left() + 20.0..=card.right() - 20.0, top, t.border());
            let y = top + step * 0.5;
            p.text(
                pos2(card.left() + 20.0, y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.0),
                t.muted,
            );
            p.text(
                pos2(card.right() - 20.0, y),
                Align2::RIGHT_CENTER,
                value,
                FontId::proportional(14.0),
                t.fg,
            );
        }
    }
}
