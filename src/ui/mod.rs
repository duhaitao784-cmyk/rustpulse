mod about;
pub use about::show as about;
mod brand;
mod components;
mod live;
pub use live::LiveView;
pub mod pages;
pub mod sidebar;
pub mod theme;

use components::{action, icon};
use egui::{Align2, FontId, Frame, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use theme::Theme;

const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

fn content_margin(size: egui::Vec2) -> egui::Margin {
    if size.y < 360.0 {
        egui::Margin::symmetric(14, 8)
    } else if size.x < 660.0 || size.y < 460.0 {
        egui::Margin::symmetric(14, 12)
    } else {
        // 侧栏右侧已有 12 点留白，两边合起来与页面外沿的 24 点一致。
        egui::Margin {
            left: 12,
            ..egui::Margin::same(24)
        }
    }
}

pub fn content(ui: &mut Ui, theme: Theme, view: impl egui::AsIdSalt, draw: impl FnOnce(&mut Ui)) {
    let margin = content_margin(ui.available_size());
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(theme.bg).inner_margin(margin))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            egui::ScrollArea::vertical()
                .id_salt(view)
                .auto_shrink([false, false])
                .show(ui, draw);
        });
}

fn status_bar(ui: &mut Ui, theme: Theme, sidebar_width: f32, left: impl FnOnce(&Ui, Rect)) -> bool {
    egui::Panel::bottom("status")
        .exact_size(34.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme.bg))
        .show(ui, |ui| {
            let area = ui.max_rect();
            let (side, rect) = area.split_left_right_at_x(area.left() + sidebar_width);
            left(ui, side);
            let y = rect.center().y;
            let p = ui.painter();
            p.hline(
                area.left() + 12.0..=area.right() - 12.0,
                area.top(),
                theme.divider(),
            );
            p.circle_filled(pos2(rect.left() + 24.0, y), 3.5, theme.green);
            let status = p.text(
                pos2(rect.left() + 36.0, y),
                Align2::LEFT_CENTER,
                "运行中",
                FontId::proportional(13.0),
                theme.secondary,
            );
            p.vline(status.right() + 16.0, y - 6.0..=y + 6.0, theme.border());
            p.text(
                pos2(status.right() + 32.0, y),
                Align2::LEFT_CENTER,
                format!("PID {}", std::process::id()),
                FontId::monospace(12.0),
                theme.muted,
            );
            p.text(
                pos2(rect.right() - 98.0, y),
                Align2::RIGHT_CENTER,
                VERSION,
                FontId::monospace(12.0),
                theme.muted,
            );
            let about =
                Rect::from_center_size(rect.right_center() - vec2(45.0, 0.0), vec2(64.0, 28.0));
            let click = action(ui, about, "about-button");
            if click.hovered() || click.has_focus() {
                p.rect_filled(about, 6, theme.surface);
            }
            icon(
                p,
                about.center() - vec2(17.0, 0.0),
                icons::INFO,
                17.0,
                theme.secondary,
            );
            p.text(
                about.center() + vec2(8.0, 0.0),
                Align2::CENTER_CENTER,
                "关于",
                FontId::proportional(13.0),
                theme.secondary,
            );
            click.clicked()
        })
        .inner
}
