mod pulse;

use egui::{
    Align2, Button, Color32, FontFamily, FontId, Frame, Rect, RichText, Stroke, Ui, pos2, vec2,
};

const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
const BACKGROUND: Color32 = Color32::from_rgb(13, 16, 22);
const MUTED: Color32 = Color32::from_rgb(165, 174, 190);
const FOREGROUND: Color32 = Color32::from_rgb(245, 246, 250);
const BORDER: Stroke = Stroke {
    width: 1.0,
    color: Color32::from_rgb(43, 48, 58),
};

// 只从本机读取标题字形。正文由 eframe 的 system_fonts 按需补齐中文。
pub fn load_title_font(ctx: &egui::Context) -> FontFamily {
    let Some(bytes) = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .and_then(|dir| std::fs::read(dir.join("Fonts/segoeuib.ttf")).ok())
    else {
        return FontFamily::Proportional;
    };
    let mut fonts = egui::FontDefinitions::default();
    let title = FontFamily::Name("title".into());
    fonts
        .font_data
        .insert("bold".into(), egui::FontData::from_owned(bytes).into());
    fonts.families.insert(title.clone(), vec!["bold".into()]);
    ctx.set_fonts(fonts);
    title
}

pub fn welcome(ui: &mut Ui, logo: egui::TextureId, title_font: &FontFamily) -> bool {
    let open_about = egui::Panel::bottom("status")
        .exact_size(54.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(BACKGROUND))
        .show(ui, status_bar)
        .inner;

    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(BACKGROUND))
        .show(ui, |ui| {
            let area = ui.max_rect();
            let painter = ui.painter();
            let scale = (area.height() / 680.0)
                .min(area.width() / 850.0)
                .clamp(0.58, 1.15);
            let center = pos2(area.center().x, area.top() + area.height() * 0.36);

            pulse::paint(painter, area);
            painter.image(
                logo,
                Rect::from_center_size(center - vec2(0.0, 76.0 * scale), vec2(76.0, 76.0) * scale),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.text(
                center + vec2(0.0, 12.0 * scale),
                Align2::CENTER_CENTER,
                "RustPulse",
                FontId::new(56.0 * scale, title_font.clone()),
                FOREGROUND,
            );
            painter.text(
                center + vec2(0.0, 72.0 * scale),
                Align2::CENTER_CENTER,
                "Windows 系统监控与进程管理",
                FontId::proportional((17.0 * scale).max(14.0)),
                MUTED,
            );
        });
    open_about
}

fn status_bar(ui: &mut Ui) -> bool {
    let rect = ui.max_rect();
    let y = rect.center().y;
    let painter = ui.painter();
    painter.hline(rect.x_range(), rect.top(), BORDER);
    painter.circle_filled(
        pos2(rect.left() + 27.0, y),
        4.0,
        Color32::from_rgb(79, 218, 162),
    );
    let status = painter.text(
        pos2(rect.left() + 41.0, y),
        Align2::LEFT_CENTER,
        "运行中",
        FontId::proportional(14.0),
        FOREGROUND,
    );
    painter.vline(status.right() + 17.0, y - 7.0..=y + 7.0, BORDER);
    painter.text(
        pos2(status.right() + 34.0, y),
        Align2::LEFT_CENTER,
        format!("PID {}", std::process::id()),
        FontId::monospace(13.0),
        MUTED,
    );
    painter.text(
        pos2(rect.right() - 98.0, y),
        Align2::RIGHT_CENTER,
        VERSION,
        FontId::monospace(13.0),
        MUTED,
    );
    let about = Button::new(RichText::new("关于").size(14.0).color(FOREGROUND))
        .corner_radius(7)
        .min_size(vec2(58.0, 30.0));
    ui.place(
        Rect::from_center_size(pos2(rect.right() - 50.0, y), vec2(58.0, 30.0)),
        about,
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

pub fn about(ctx: &egui::Context) -> bool {
    let dialog = egui::Modal::new(egui::Id::unique("about"))
        .frame(
            Frame::popup(&ctx.global_style())
                .inner_margin(24)
                .corner_radius(14)
                .fill(Color32::from_rgb(26, 30, 39))
                .stroke(BORDER),
        )
        .show(ctx, |ui| {
            ui.set_width(290.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.label(RichText::new("关于 RustPulse").size(22.0).color(FOREGROUND));
            ui.label(
                RichText::new("轻量级 Windows 任务管理器")
                    .size(15.0)
                    .color(MUTED),
            );
            ui.separator();
            egui::Grid::new("details")
                .spacing([38.0, 10.0])
                .show(ui, |ui| {
                    for (label, value) in [
                        ("当前版本", VERSION),
                        ("目标架构", std::env::consts::ARCH),
                        ("界面框架", "egui + eframe"),
                    ] {
                        ui.label(RichText::new(label).size(14.0).color(MUTED));
                        ui.label(RichText::new(value).size(15.0).color(FOREGROUND));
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
