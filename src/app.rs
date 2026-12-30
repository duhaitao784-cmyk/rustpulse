use crate::monitor::{Monitor, Reading, lifecycle::Lifecycle};
use crate::ui::{
    self,
    pages::{
        AlertsPage, DailyPage, LifecyclePage, NetworkPage, Page, PerformancePage, ProcessPage,
        SystemPage,
    },
    theme::Theme,
};

#[cfg(test)]
mod tests;

pub struct RustPulse {
    monitor: Option<Monitor>,
    tracker: Option<Lifecycle>,
    live: ui::LiveView,
    logo: egui::TextureHandle,
    page: Page,
    dark: bool,
    processes: ProcessPage,
    performance: PerformancePage,
    network: NetworkPage,
    system: SystemPage,
    alerts: AlertsPage,
    lifecycle: LifecyclePage,
    daily: DailyPage,
    show_about: bool,
}

impl RustPulse {
    pub fn new(cc: &eframe::CreationContext<'_>, icon: egui::IconData) -> Self {
        let mut app = Self::init(&cc.egui_ctx, icon);
        match Lifecycle::start() {
            Ok(tracker) => app.tracker = Some(tracker),
            Err(_) => app.lifecycle.report.error = Some("无法启动进程追踪，请重启 RustPulse"),
        }
        match crate::settings::load() {
            Ok(rules) => app.alerts.report.rules = rules,
            Err(_) => app.alerts.issue = Some("无法读取提醒设置，已使用默认规则"),
        }
        match Monitor::start(app.alerts.report.rules, crate::desktop::sample_handler(cc)) {
            Ok(monitor) => app.monitor = Some(monitor),
            Err(_) => {
                app.live.error = Some("无法启动采集线程，请重启 RustPulse");
                app.alerts.report.error = app.live.error;
                app.daily.report.error = app.live.error;
            }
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
            tracker: None,
            live: ui::LiveView::default(),
            logo: ctx.load_texture("rustpulse", image, egui::TextureOptions::LINEAR),
            page: Page::default(),
            dark: true,
            processes: ProcessPage::default(),
            performance: PerformancePage::default(),
            network: NetworkPage::default(),
            system: SystemPage::default(),
            alerts: AlertsPage::default(),
            lifecycle: LifecyclePage::default(),
            daily: DailyPage::default(),
            show_about: false,
        }
    }

    fn poll_data(&mut self) {
        if !self.live.paused
            && let Some(delivery) = self.monitor.as_ref().and_then(Monitor::poll)
        {
            for sample in delivery.earlier {
                self.live.push(sample);
            }
            self.update_data(delivery.latest);
        }
    }

    fn review_alert(&mut self, metric: crate::model::alerts::Metric, at: std::time::Instant) {
        self.live.paused = false;
        self.poll_data();
        if self
            .live
            .history
            .binary_search_by_key(&at, |sample| sample.at)
            .is_ok()
        {
            self.performance.review_alert(metric, at);
            self.page = Page::Performance;
        } else {
            self.alerts.issue = Some("此时刻的曲线已不可用，提醒记录仍可查看");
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
        for (page, key) in Page::ALL.into_iter().zip([
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
        ]) {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, key)) {
                self.page = page;
            }
        }
    }
}

impl eframe::App for RustPulse {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_data();
        if let Some(monitor) = &self.monitor {
            ui.ctx().request_repaint_after(crate::monitor::INTERVAL * 3);
            if let Some(report) = monitor.poll_alerts() {
                self.alerts.update(report);
            }
        }
        let old = (self.page, self.dark);
        if !self.show_about
            && !self.processes.blocks_shortcuts()
            && !self.alerts.editing()
            && !self.lifecycle.details_open()
            && !self.daily.modal_open()
        {
            self.shortcuts(ui.ctx());
        }
        let theme = Theme::new(self.dark);
        self.show_about |= ui::status_bar(ui, theme);
        ui::sidebar::show(
            ui,
            self.logo.id(),
            &mut self.page,
            &mut self.dark,
            theme,
            self.alerts.unread(),
        );
        if old.0 != Page::Alerts && self.page == Page::Alerts && self.alerts.unread() > 0 {
            self.alerts.reveal_latest();
        }
        if self.page == Page::Lifecycle {
            if let Some(report) = self.tracker.as_ref().and_then(Lifecycle::poll) {
                self.lifecycle.update(report);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        if self.page == Page::Daily
            && let Some(report) = self.monitor.as_ref().and_then(Monitor::poll_daily)
        {
            self.daily.update(report);
        }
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
            Page::Lifecycle => self.lifecycle.show(ui, theme, !self.show_about),
            Page::Daily => {
                if let Some(enable) = self.daily.show(ui, theme, !self.show_about)
                    && let Some(monitor) = &self.monitor
                {
                    monitor.save_daily(enable);
                }
            }
            Page::Alerts => {
                if let Some((metric, at)) =
                    self.alerts
                        .show(ui, theme, self.live.paused, !self.show_about)
                {
                    self.review_alert(metric, at);
                }
            }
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
        if let Some((rules, save)) = self.alerts.settings(ui.ctx(), theme) {
            self.alerts.issue = (save && crate::settings::save(rules).is_err())
                .then_some("设置保存失败，新规则仅在本次运行中生效");
            self.alerts.report.rules = rules;
            if let Some(monitor) = &self.monitor {
                monitor.configure_alerts(rules);
            }
        }
        if !self.show_about
            && !self.alerts.editing()
            && !self.lifecycle.details_open()
            && !self.daily.modal_open()
            && !self.processes.blocks_shortcuts()
            && self.alerts.toast(ui.ctx(), theme)
        {
            self.alerts.reveal_latest();
            self.page = Page::Alerts;
        }
    }
}
