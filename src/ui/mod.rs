mod brand;
mod components;
mod live;
pub use live::LiveView;
pub mod pages;
pub mod sidebar;
pub mod theme;

use components::{action, icon};
use egui::{Align2, Button, FontId, Frame, Rect, RichText, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use theme::{Theme, strong};

const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

pub fn content(ui: &mut Ui, theme: Theme, view: impl egui::AsIdSalt, draw: impl FnOnce(&mut Ui)) {
    let margin = if ui.available_height() < 360.0 {
        egui::Margin::symmetric(14, 8)
    } else if ui.available_width() < 660.0 || ui.available_height() < 460.0 {
        egui::Margin::symmetric(14, 12)
    } else {
        egui::Margin::symmetric(30, 24)
    };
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

fn status_bar(ui: &mut Ui, theme: Theme) -> bool {
    egui::Panel::bottom("status")
        .exact_size(34.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme.bg))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let y = rect.center().y;
            let p = ui.painter();
            p.hline(rect.x_range(), rect.top(), theme.border());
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

pub fn about(ctx: &egui::Context, theme: Theme) -> bool {
    let dialog = components::modal(ctx, theme, "about", 22).show(ctx, |ui| {
        ui.set_width(290.0);
        ui.spacing_mut().item_spacing.y = 10.0;
        let top = components::row(ui, 32.0);
        brand::application(ui.painter(), top.left_center() + vec2(16.0, 0.0), 32.0);
        ui.painter().text(
            top.left_center() + vec2(48.0, 0.0),
            Align2::LEFT_CENTER,
            "关于 RustPulse",
            strong(21.0),
            theme.fg,
        );
        ui.label(
            RichText::new("轻量级 Windows 任务管理器")
                .size(15.0)
                .color(theme.muted),
        );
        ui.separator();
        egui::Grid::new("details")
            .spacing([38.0, 10.0])
            .show(ui, |ui| {
                for (label, value) in [
                    ("当前版本", VERSION),
                    ("目标架构", std::env::consts::ARCH),
                    ("界面框架", "egui + eframe"),
                    ("进程与性能", "sysinfo · 本机采集"),
                    ("系统信息", "本机硬件与系统版本"),
                    ("网络连接", "TCP 与 UDP 端口查询"),
                ] {
                    ui.label(RichText::new(label).size(14.0).color(theme.muted));
                    ui.label(RichText::new(value).size(15.0).color(theme.fg));
                    ui.end_row();
                }
            });
        ui.add_space(4.0);
        ui.add_sized(
            [ui.available_width(), 34.0],
            Button::new(RichText::new("关闭").size(15.0)).corner_radius(7),
        )
        .clicked()
    });
    dialog.inner || dialog.should_close()
}
