use super::{
    components::{action, icon},
    pages::Page,
    pulse,
    theme::{Theme, strong},
};
use egui::{Align2, Color32, FontId, Frame, Rect, TextureId, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

pub fn show(
    ui: &mut Ui,
    logo: TextureId,
    page: &mut Page,
    dark: &mut bool,
    theme: Theme,
    unread: u64,
) {
    let compact = ui.available_width() < 850.0;
    egui::Panel::left("sidebar")
        .exact_size(if compact { 68.0 } else { 204.0 })
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme.rail))
        .show(ui, |ui| {
            let area = ui.max_rect();
            let p = ui.painter();
            p.vline(area.right() - 0.5, area.y_range(), theme.border());
            let brand_y = if area.height() < 405.0 { 32.0 } else { 45.0 };
            let brand = area.min + vec2(if compact { 34.0 } else { 38.0 }, brand_y);
            p.image(
                logo,
                Rect::from_center_size(brand, vec2(34.0, 34.0)),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            if !compact {
                p.text(
                    brand + vec2(29.0, -1.0),
                    Align2::LEFT_CENTER,
                    "RustPulse",
                    strong(23.0),
                    theme.fg,
                );
            }

            // 最小窗口下给底部主题切换保留独立点击区域。
            let spans = (Page::ALL.len() - 1) as f32;
            let (first, gap, height) = if area.height() < 405.0 {
                let gap = ((area.height() - 151.0) / spans).clamp(28.0, 40.0);
                (69.0, gap, gap - 2.0)
            } else if area.height() < 532.0 {
                let gap = ((area.height() - 181.0) / spans).min(53.0);
                (92.0, gap, gap - 4.0)
            } else {
                (115.0, 54.0, 44.0)
            };
            for (i, item) in Page::ALL.into_iter().enumerate() {
                let center = pos2(area.center().x, area.top() + first + i as f32 * gap);
                let rect = Rect::from_center_size(center, vec2(area.width() - 24.0, height));
                let selected = *page == item;
                let response = action(ui, rect, item);
                let hovered = response.hovered() || response.has_focus();
                if selected {
                    p.rect_filled(rect, 9, theme.accent.gamma_multiply(0.14));
                } else if hovered {
                    p.rect_filled(rect, 9, theme.surface);
                }
                let color = if selected {
                    theme.accent
                } else if hovered {
                    theme.fg
                } else {
                    theme.secondary
                };
                let symbol = match item {
                    Page::Processes => icons::LIST_BULLETS,
                    Page::Performance => icons::PULSE,
                    Page::System => icons::MONITOR,
                    Page::Network => icons::NETWORK,
                    Page::Alerts => icons::BELL,
                    Page::Lifecycle => icons::GIT_BRANCH,
                    Page::Daily => icons::RANKING,
                };
                let at = if compact {
                    center
                } else {
                    rect.left_center() + vec2(26.0, 0.0)
                };
                icon(p, at, symbol, 22.0, color);
                if item == Page::Alerts && unread > 0 {
                    if compact {
                        p.circle_filled(at + vec2(10.0, -9.0), 4.0, theme.accent);
                    } else {
                        let badge = rect.right_center() - vec2(24.0, 0.0);
                        let count = if unread > 99 {
                            "99+".to_owned()
                        } else {
                            unread.to_string()
                        };
                        p.rect_filled(
                            Rect::from_center_size(badge, vec2(31.0, 21.0)),
                            10,
                            theme.accent.gamma_multiply(0.16),
                        );
                        p.text(
                            badge,
                            Align2::CENTER_CENTER,
                            count,
                            strong(12.0),
                            theme.accent,
                        );
                    }
                }
                if !compact {
                    p.text(
                        at + vec2(24.0, 0.0),
                        Align2::LEFT_CENTER,
                        item.title(),
                        if selected {
                            strong(15.0)
                        } else {
                            FontId::proportional(15.0)
                        },
                        color,
                    );
                }
                if response.clicked() {
                    *page = item;
                }
                response.on_hover_text(format!("{}  Ctrl+{}", item.title(), i + 1));
            }

            if !compact && area.height() > 716.0 {
                let wave = Rect::from_min_size(
                    area.left_bottom() - vec2(0.0, 238.0),
                    vec2(area.width() - 1.0, 150.0),
                );
                pulse::paint(&p.with_clip_rect(wave), wave);
            }
            let switch = Rect::from_center_size(
                area.center_bottom() - vec2(0.0, 42.0),
                vec2(area.width() - 32.0, 36.0),
            );
            if compact {
                icon(
                    p,
                    switch.center(),
                    if *dark { icons::SUN } else { icons::MOON },
                    21.0,
                    theme.secondary,
                );
                if action(ui, switch, "switch")
                    .on_hover_text("切换浅色或深色")
                    .clicked()
                {
                    *dark = !*dark;
                }
            } else {
                p.rect_filled(switch, 9, theme.bg);
                for (is_dark, label, glyph) in
                    [(false, "浅色", icons::SUN), (true, "深色", icons::MOON)]
                {
                    let at = switch.center() + vec2(if is_dark { 42.0 } else { -42.0 }, 0.0);
                    let button = Rect::from_center_size(at, vec2(80.0, 30.0));
                    let response = action(ui, button, label);
                    let active = *dark == is_dark;
                    if active {
                        p.rect_filled(button, 7, theme.surface);
                    }
                    let color = if active || response.hovered() || response.has_focus() {
                        theme.fg
                    } else {
                        theme.muted
                    };
                    icon(p, at - vec2(18.0, 0.0), glyph, 17.0, color);
                    p.text(
                        at + vec2(8.0, 0.0),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(13.0),
                        color,
                    );
                    if response.clicked() {
                        *dark = is_dark;
                    }
                }
            }
        });
}
