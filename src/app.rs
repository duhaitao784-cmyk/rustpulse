use crate::ui::{
    self,
    pages::{Page, PerformancePage, ProcessPage},
    theme::Theme,
};

#[cfg(test)]
mod tests;

pub struct RustPulse {
    logo: egui::TextureHandle,
    page: Page,
    dark: bool,
    processes: ProcessPage,
    performance: PerformancePage,
    show_about: bool,
}

impl RustPulse {
    pub fn new(ctx: &egui::Context, icon: egui::IconData) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ui::theme::install_fonts(ctx);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        Self {
            logo: ctx.load_texture("rustpulse", image, egui::TextureOptions::LINEAR),
            page: Page::default(),
            dark: true,
            processes: ProcessPage::default(),
            performance: PerformancePage::default(),
            show_about: false,
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::Key;
        for (page, key) in Page::ALL.into_iter().zip([Key::Num1, Key::Num2, Key::Num3]) {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, key)) {
                self.page = page;
            }
        }
    }
}

impl eframe::App for RustPulse {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.show_about {
            self.shortcuts(ui.ctx());
        }
        let theme = Theme::new(self.dark);
        self.show_about |= ui::status_bar(ui, theme);
        let old = (self.page, self.dark);
        ui::sidebar::show(ui, self.logo.id(), &mut self.page, &mut self.dark, theme);
        if self.dark != old.1 {
            ui.ctx().set_theme(if self.dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
        }
        ui::content(ui, theme, self.page, |ui| match self.page {
            Page::Processes => {
                if let Some(resource) = self.processes.show(ui, theme, !self.show_about) {
                    self.performance.select(resource);
                    self.page = Page::Performance;
                }
            }
            Page::Performance => self.performance.show(ui, theme),
            Page::System => ui::pages::system_page(ui, theme),
        });
        if old != (self.page, self.dark) {
            ui.ctx().request_repaint();
        }
        if self.show_about && ui::about(ui.ctx(), theme) {
            self.show_about = false;
        }
    }
}
