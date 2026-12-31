mod details;

use super::Page;
use crate::{
    model::system::SystemInfo,
    monitor::{INTERVAL, system},
    ui::{
        brand::Symbol,
        components::{header_button, icon, page_title, panel, row, status_chip},
        theme::{Theme, strong},
    },
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::sync::mpsc::{Receiver, TryRecvError};

#[derive(Default)]
pub struct SystemPage {
    info: Option<SystemInfo>,
    pending: Option<Receiver<SystemInfo>>,
    failed: bool,
}

impl SystemPage {
    #[cfg(test)]
    pub fn with_info(info: SystemInfo) -> Self {
        Self {
            info: Some(info),
            ..Default::default()
        }
    }

    fn refresh(&mut self, ctx: egui::Context) {
        if self.pending.is_none() {
            self.pending = system::request(move || ctx.request_repaint()).ok();
            self.failed = self.pending.is_none();
        }
    }

    fn poll(&mut self) {
        let Some(pending) = &self.pending else { return };
        match pending.try_recv() {
            Ok(info) => {
                self.info = Some(info);
                self.failed = false;
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.failed = true,
        }
        self.pending = None;
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme) {
        if self.info.is_none() && !self.failed && self.pending.is_none() {
            self.refresh(ui.ctx().clone());
        }
        self.poll();
        ui.ctx().request_repaint_after(INTERVAL);
        if self.header(ui, t) {
            self.refresh(ui.ctx().clone());
            ui.ctx().request_repaint();
        }
        let short = ui.available_height() < 460.0;
        ui.add_space(if short { 8.0 } else { 16.0 });
        let Some(info) = &self.info else {
            let rect = row(ui, 142.0);
            panel(ui.painter(), rect, t);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                if self.failed {
                    "无法读取本机信息，请点击「刷新配置」重试"
                } else {
                    "正在读取本机配置…"
                },
                FontId::proportional(15.0),
                t.secondary,
            );
            return;
        };
        banner(ui, t, info, system::uptime(), short);
        ui.add_space(if short { 8.0 } else { 16.0 });
        details::show(ui, t, info);
    }

    fn header(&self, ui: &mut Ui, t: Theme) -> bool {
        let (bar, title) = page_title(ui, Page::System, t);
        let p = ui.painter();
        let (glyph, status, color) = if self.failed {
            (icons::WARNING_CIRCLE, "刷新失败", t.amber)
        } else if self.pending.is_some() {
            (icons::CIRCLE_NOTCH, "读取中", t.muted)
        } else {
            (icons::CHECK_CIRCLE, "本机数据", t.green)
        };
        status_chip(p, title, status, Some(glyph), color);
        let enabled = self.pending.is_none();
        let response = header_button(
            ui,
            t,
            bar,
            "refresh-system-info",
            icons::ARROWS_CLOCKWISE,
            "刷新配置",
            enabled.then_some(t.secondary),
        );
        if bar.width() >= 550.0
            && let Some(info) = &self.info
        {
            p.text(
                response.rect.left_center() - vec2(16.0, 0.0),
                Align2::RIGHT_CENTER,
                format!("配置更新于 {}", info.collected_at),
                FontId::proportional(13.0),
                t.muted,
            );
        }
        enabled
            && response
                .on_hover_text("重新读取硬件和系统版本，运行时间会自动更新")
                .clicked()
    }
}

fn format_uptime(seconds: Option<u64>) -> String {
    let Some(total) = seconds else {
        return "—".into();
    };
    let days = total / 86400;
    let clock = format!(
        "{:02}:{:02}:{:02}",
        total / 3600 % 24,
        total / 60 % 60,
        total % 60
    );
    if days > 0 {
        format!("{days} 天 {clock}")
    } else {
        clock
    }
}

fn banner(ui: &mut Ui, t: Theme, info: &SystemInfo, uptime: Option<u64>, short: bool) {
    // 在小窗口里左右并排显示设备和运行时间，首屏仍能看到处理器信息。
    let compact = short || ui.available_width() < 665.0;
    let banner = row(ui, if compact { 80.0 } else { 112.0 });
    let p = ui.painter();
    panel(p, banner, t);
    p.rect_filled(banner.shrink(1.0), 11, t.symbol.gamma_multiply(0.035));
    let divider = banner.right() - if compact { 168.0 } else { 248.0 };
    let inset = if compact { 13.0 } else { 24.0 };
    p.vline(
        divider,
        banner.top() + inset..=banner.bottom() - inset,
        t.border(),
    );
    let center = banner.left_center() + vec2(if compact { 34.0 } else { 58.0 }, 0.0);
    Symbol::Device.draw(p, center, if compact { 39.0 } else { 60.0 }, t);
    let start = center.x + if compact { 31.0 } else { 55.0 };
    let end = divider - if compact { 12.0 } else { 22.0 };
    for (i, value) in [info.host.as_deref(), info.device.as_deref()]
        .into_iter()
        .enumerate()
    {
        let main = i == 0;
        let text = value.unwrap_or("—");
        let font = if main {
            strong(if compact { 18.0 } else { 23.0 })
        } else {
            FontId::proportional(14.0)
        };
        let color = if main { t.fg } else { t.secondary };
        let y = center.y + if main { -15.0 } else { 16.0 };
        let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(end - start);
        let galley = p.layout_job(job);
        let rect = Rect::from_min_size(pos2(start, y - galley.size().y * 0.5), galley.size());
        if galley.elided {
            ui.interact(
                rect,
                ui.make_persistent_id(("device", i)),
                egui::Sense::hover(),
            )
            .on_hover_text(text);
        }
        p.galley(rect.min, galley, color);
    }
    let right = banner.right() - if compact { 16.0 } else { 28.0 };
    let at = pos2(right - 104.0, center.y - if compact { 15.0 } else { 19.0 });
    icon(p, at, icons::CLOCK, 18.0, t.green);
    p.text(
        at + vec2(15.0, 0.0),
        Align2::LEFT_CENTER,
        "系统运行时间",
        FontId::proportional(14.0),
        t.secondary,
    );
    let y = center.y + 14.0;
    p.text(
        pos2(right, y),
        Align2::RIGHT_CENTER,
        format_uptime(uptime),
        strong(if compact { 18.5 } else { 27.0 }),
        t.fg,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn clock_rolls_over_into_days_and_preserves_missing_values() {
        assert_eq!(format_uptime(None), "—");
        assert_eq!(format_uptime(Some(0)), "00:00:00");
        assert_eq!(format_uptime(Some(86_399)), "23:59:59");
        assert_eq!(format_uptime(Some(86_400)), "1 天 00:00:00");
        assert_eq!(format_uptime(Some(100 * 86_400 + 3661)), "100 天 01:01:01");
    }

    #[test]
    fn failed_refresh_keeps_the_previous_snapshot_and_can_recover() {
        let mut page = SystemPage::with_info(SystemInfo {
            host: Some("old".into()),
            ..Default::default()
        });
        let (tx, rx) = mpsc::channel();
        page.pending = Some(rx);
        page.poll();
        assert!(page.pending.is_some());
        drop(tx);
        page.poll();
        assert!(page.failed && page.pending.is_none());
        assert_eq!(page.info.as_ref().unwrap().host.as_deref(), Some("old"));
        let (tx, rx) = mpsc::channel();
        page.pending = Some(rx);
        tx.send(SystemInfo {
            host: Some("new".into()),
            ..Default::default()
        })
        .unwrap();
        page.poll();
        assert!(!page.failed && page.pending.is_none());
        assert_eq!(page.info.as_ref().unwrap().host.as_deref(), Some("new"));
    }
}
