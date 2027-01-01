use crate::monitor::{Monitor, Reading, lifecycle::Lifecycle};
use crate::settings::appearance;
use crate::ui::{
    self,
    pages::{
        AlertsPage, DailyPage, LifecyclePage, NetworkPage, Page, PerformancePage, ProcessPage,
        Replay, SystemPage,
    },
    theme::Theme,
};
use std::{path::PathBuf, time::Instant};

#[cfg(test)]
mod tests;

pub struct RustPulse {
    monitor: Option<Monitor>,
    tracker: Option<Lifecycle>,
    live: ui::LiveView,
    page: Page,
    data_dir: Option<PathBuf>,
    appearance_warning: Option<(&'static str, Instant)>,
    #[cfg(windows)]
    title_bar_theme: Option<egui::Theme>,
    collapsed: bool,
    processes: ProcessPage,
    performance: PerformancePage,
    network: NetworkPage,
    system: SystemPage,
    alerts: AlertsPage,
    lifecycle: LifecyclePage,
    replay: Option<Replay>,
    daily: DailyPage,
    show_about: bool,
    #[cfg(windows)]
    updater: crate::update::Updater,
}

impl RustPulse {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = Self::init(&cc.egui_ctx, crate::settings::directory().ok());
        match Lifecycle::start() {
            Ok(tracker) => app.tracker = Some(tracker),
            Err(_) => app.lifecycle.report.error = Some("无法启动进程追踪，请重启 RustPulse"),
        }
        match Monitor::start(
            app.alerts.report.rules.clone(),
            app.data_dir.clone(),
            crate::desktop::sample_handler(cc),
        ) {
            Ok(monitor) => app.monitor = Some(monitor),
            Err(_) => {
                app.live.error = Some("无法启动采集线程，请重启 RustPulse");
                app.alerts.report.error = app.live.error;
                app.daily.report.error = app.live.error;
            }
        }
        app
    }

    fn init(ctx: &egui::Context, data_dir: Option<PathBuf>) -> Self {
        let mut alerts = AlertsPage::default();
        match data_dir
            .as_deref()
            .and_then(|dir| crate::settings::load(dir).ok())
        {
            Some(rules) => alerts.report.rules = rules,
            None => alerts.issue = Some("无法读取提醒设置，已使用默认规则"),
        }
        let preference = data_dir
            .as_deref()
            .map_or(Ok(egui::ThemePreference::Light), appearance::load);
        let appearance_warning = preference
            .is_err()
            .then(|| ("无法读取外观设置，已使用浅色", Instant::now()));
        ui::theme::install(ctx, preference.unwrap_or(egui::ThemePreference::Light));
        Self {
            monitor: None,
            tracker: None,
            live: ui::LiveView::default(),
            page: Page::default(),
            data_dir,
            appearance_warning,
            #[cfg(windows)]
            title_bar_theme: None,
            collapsed: false,
            processes: ProcessPage::default(),
            performance: PerformancePage::default(),
            network: NetworkPage::default(),
            system: SystemPage::default(),
            alerts,
            lifecycle: LifecyclePage::default(),
            replay: None,
            daily: DailyPage::default(),
            show_about: false,
            #[cfg(windows)]
            updater: crate::update::Updater::default(),
        }
    }

    fn apply_quiet(&mut self, ctx: &egui::Context, change: crate::model::alerts::quiet::Change) {
        use crate::model::alerts::quiet::Mode;
        let current = &self.alerts.report.rules;
        let now = chrono::Utc::now();
        let Some(rules) = change.apply(current, now) else {
            return;
        };
        let timed = current
            .snoozes
            .find(&change.name, change.scope, now)
            .is_some_and(|e| e.until.is_some());
        let persist = timed || !matches!(change.mode, Mode::Session | Mode::Resume);
        const FAILED: &str = "无法保存静音变更，仅本次运行生效，请检查提醒设置和目录权限";
        if persist
            && self
                .data_dir
                .as_deref()
                .is_none_or(|dir| crate::settings::save_quiet(dir, &change).is_err())
        {
            self.alerts.issue = Some(FAILED);
            self.page = Page::Alerts;
        } else {
            if persist && self.alerts.issue == Some(FAILED) {
                self.alerts.issue = None;
            }
            self.alerts.quiet_feedback(ctx, &change);
        }
        self.alerts.report.rules = rules.clone();
        if let Some(monitor) = &self.monitor {
            monitor.configure_alerts(rules);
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
        if ui::sidebar::can_toggle(ctx.content_rect().width())
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, Key::B))
        {
            self.collapsed = !self.collapsed;
        }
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
    #[cfg(windows)]
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 窗口被遮挡或最小化时 eframe 仍调用 logic，确保新实例不会等不到旧实例退出。
        use crate::update::Status;
        self.updater.poll();
        match self.updater.status {
            Status::Restarting => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Status::Installing | Status::Checking | Status::Downloading { .. } => {
                if matches!(self.updater.status, Status::Installing) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_data();
        if let Some(monitor) = &self.monitor {
            ui.ctx().request_repaint_after(crate::monitor::INTERVAL * 3);
            if let Some(report) = monitor.poll_alerts() {
                self.alerts.update(report);
            }
        }
        let old = (self.page, self.collapsed);
        if !self.show_about
            && self.replay.is_none()
            && !self.processes.blocks_shortcuts()
            && !self.alerts.modal_open()
            && !self.lifecycle.details_open()
            && !self.daily.modal_open()
        {
            self.shortcuts(ui.ctx());
        }
        // egui 在每帧开始时根据用户选择和系统外观解析实际主题。
        let mode = ui.ctx().theme();
        let theme = Theme::new(mode == egui::Theme::Dark);
        #[cfg(windows)]
        if self.title_bar_theme != Some(mode)
            && let Some(window) = _frame.winit_window()
        {
            theme.apply_title_bar(window);
            self.title_bar_theme = Some(mode);
        }
        let (about, preference) = ui::sidebar::show(
            ui,
            &mut self.page,
            &mut self.collapsed,
            theme,
            self.alerts.unread(),
        );
        self.show_about |= about;
        if let Some(selected) = preference {
            ui.ctx().set_theme(selected);
            // 本帧已绘制的侧栏也切换为新主题。保存失败不撤销当前窗口的选择。
            ui.ctx().request_discard("切换外观");
            ui.ctx().request_repaint();
            self.appearance_warning = self
                .data_dir
                .as_deref()
                .is_none_or(|dir| appearance::save(dir, selected).is_err())
                .then(|| ("无法保存外观，请检查程序旁的 data 目录权限", Instant::now()));
        }
        if let Some((message, since)) = self.appearance_warning
            && !ui::sidebar::appearance_warning(ui.ctx(), theme, message, since)
        {
            self.appearance_warning = None;
        }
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
        let view_id = (
            self.page,
            self.page == Page::Performance && self.performance.reviewing(),
        );
        let unobscured = !self.show_about && self.replay.is_none();
        ui::content(ui, theme, view_id, |ui| match self.page {
            Page::Processes => {
                if let Some(resource) = self.processes.show(
                    ui,
                    theme,
                    &mut self.live,
                    !self.show_about && !self.alerts.modal_open(),
                ) {
                    self.performance.select(resource);
                    self.page = Page::Performance;
                }
            }
            Page::Performance => self.performance.show(ui, theme, &mut self.live, unobscured),
            Page::System => self.system.show(ui, theme),
            Page::Lifecycle => self.lifecycle.show(ui, theme, &self.live, unobscured),
            Page::Daily => {
                if let Some(enable) = self.daily.show(ui, theme, !self.show_about)
                    && let Some(monitor) = &self.monitor
                {
                    monitor.save_daily(enable);
                }
            }
            Page::Alerts => {
                if let Some((metric, at)) = self.alerts.show(ui, theme, &self.live, unobscured) {
                    self.review_alert(metric, at);
                }
            }
            Page::Network => self.network.show(
                ui,
                theme,
                &mut self.live,
                &mut self.processes,
                !self.show_about && !self.alerts.modal_open(),
            ),
        });
        let request = match self.page {
            Page::Alerts => self.alerts.take_replay(),
            Page::Performance => self.performance.take_replay(),
            Page::Lifecycle => self.lifecycle.take_replay(),
            _ => None,
        };
        if let Some(request) = request {
            // 提醒和追踪独立于性能暂停。进入回溯时补齐后台采样，整机排行则保留原定格时刻。
            if self.page != Page::Performance && self.live.paused {
                self.live.paused = false;
                self.poll_data();
            }
            let until = if self.page == Page::Lifecycle {
                self.lifecycle.cutoff()
            } else {
                None
            };
            self.replay = Some(Replay::new(request, &self.live, until));
            ui.ctx().request_repaint();
        } else if let Some(replay) = &mut self.replay
            && replay.show(ui.ctx(), theme)
        {
            self.replay = None;
            ui.ctx().request_repaint();
        }
        if old != (self.page, self.collapsed) {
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
        if self.show_about
            && ui::about(
                ui.ctx(),
                theme,
                #[cfg(windows)]
                &mut self.updater,
            )
        {
            self.show_about = false;
        }
        if let Some(action) = self.alerts.take_archive_action() {
            if let Some(monitor) = &self.monitor {
                monitor.archive_alerts(action);
            } else {
                self.alerts.report.archive.error = Some("采集线程不可用，无法保存提醒历史");
            }
            ui.ctx().request_repaint();
        }
        if let Some((name, scope)) = self.processes.take_alert_rule() {
            self.alerts.edit_application(name, scope);
            ui.ctx().request_repaint();
        }
        if let Some((rules, save)) = self.alerts.settings(ui.ctx(), theme) {
            self.alerts.issue = (save
                && self
                    .data_dir
                    .as_deref()
                    .is_none_or(|dir| crate::settings::save(dir, &rules).is_err()))
            .then_some("无法写入程序旁的 data 目录，新规则仅本次生效");
            if self.alerts.issue.is_some() {
                self.page = Page::Alerts;
            }
            self.alerts.report.rules = rules.clone();
            if let Some(monitor) = &self.monitor {
                monitor.configure_alerts(rules);
            }
        }
        if let Some(change) = self.alerts.quiet_change(ui.ctx(), theme) {
            self.apply_quiet(ui.ctx(), change);
        }
        if !self.show_about
            && self.replay.is_none()
            && !self.alerts.modal_open()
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
