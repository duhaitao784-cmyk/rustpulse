use crate::ui;

#[cfg(test)]
mod tests;

pub struct RustPulse {
    logo: egui::TextureHandle,
    title_font: egui::FontFamily,
    show_about: bool,
}

impl RustPulse {
    pub fn new(ctx: &egui::Context, icon: egui::IconData) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        Self {
            logo: ctx.load_texture("rustpulse", image, egui::TextureOptions::LINEAR),
            title_font: ui::load_title_font(ctx),
            show_about: false,
        }
    }
}

impl eframe::App for RustPulse {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui::welcome(ui, self.logo.id(), &self.title_font) {
            self.show_about = true;
        }
        if self.show_about && ui::about(ui.ctx()) {
            self.show_about = false;
        }
    }
}
