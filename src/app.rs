use crate::monitor::{Monitor, Reading};
use crate::ui::{
    self,
    pages::{NetworkPage, Page, PerformancePage, ProcessPage, SystemPage},
    theme::Theme,
};

#[cfg(test)]
mod tests;

pub struct RustPulse {
    monitor: Option<Monitor>,
    live: ui::LiveView,
    logo: egui::TextureHandle,
    page: Page,
    dark: bool,
    processes: ProcessPage,
    performance: PerformancePage,
    network: NetworkPage,
    system: SystemPage,
    show_about: bool,
}

impl RustPulse {
    pub fn new(ctx: &egui::Context, icon: egui::IconData) -> Self {
        let mut app = Self::init(ctx, icon);
        let ctx = ctx.clone();
        match Monitor::start(move || ctx.request_repaint()) {
            Ok(monitor) => app.monitor = Some(monitor),
            Err(_) => app.live.error = Some("无法启动采集线程，请重启 RustPulse"),
        }
        app
    }

    fn init(ctx: &egui::Context, icon: egui::IconData) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ui::theme::install_fonts(ctx);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        Self {
            monitor: None,
            live: ui::LiveView::default(),
            logo: ctx.load_texture("rustpulse", image, egui::TextureOptions::LINEAR),
            page: Page::default(),
            dark: true,
            processes: ProcessPage::default(),
            performance: PerformancePage::default(),
            network: NetworkPage::default(),
            system: SystemPage::default(),
            show_about: false,
        }
    }

    fn update_data(&mut self, result: Reading) {
        match result {
            Ok(snapshot) => {
                self.live.push(snapshot.sample);
                self.network.update(snapshot.network);
                self.processes.update(snapshot.processes);
            }
            Err(message) => {
                self.live.error = Some(message);
                crate::model::history::expire(&mut self.live.history, std::time::Instant::now());
                self.network
                    .update(crate::model::network::NetworkSnapshot::empty());
                self.processes.update(Vec::new());
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::Key;
        for (page, key) in Page::ALL
            .into_iter()
            .zip([Key::Num1, Key::Num2, Key::Num3, Key::Num4])
        {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, key)) {
                self.page = page;
            }
        }
    }
}

impl eframe::App for RustPulse {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.live.paused
            && let Some(monitor) = &self.monitor
        {
            ui.ctx().request_repaint_after(crate::monitor::INTERVAL * 3);
            if let Some(delivery) = monitor.poll() {
                for sample in delivery.earlier {
                    self.live.push(sample);
                }
                self.update_data(delivery.latest);
            }
        }
        if !self.show_about && !self.processes.blocks_shortcuts() {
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
        let view_id = (
            self.page,
            self.page == Page::Performance && self.performance.reviewing(),
        );
        ui::content(ui, theme, view_id, |ui| match self.page {
            Page::Processes => {
                if let Some(resource) =
                    self.processes
                        .show(ui, theme, &mut self.live, !self.show_about)
                {
                    self.performance.select(resource);
                    self.page = Page::Performance;
                }
            }
            Page::Performance => self
                .performance
                .show(ui, theme, &mut self.live, !self.show_about),
            Page::System => self.system.show(ui, theme),
            Page::Network => self.network.show(
                ui,
                theme,
                &mut self.live,
                &mut self.processes,
                !self.show_about,
            ),
        });
        if old != (self.page, self.dark) {
            ui.ctx().request_repaint();
        }
        if let Some(ended) = self.processes.overlays(
            ui,
            theme,
            &self.live,
            matches!(self.page, Page::Processes | Page::Network) && !self.show_about,
        ) {
            self.network.remove_owner(ended.pid);
        }
        if self.show_about && ui::about(ui.ctx(), theme) {
            self.show_about = false;
        }
    }
}
