mod details;

use super::Page;
use crate::{
    model::system::SystemInfo,
    monitor::{INTERVAL, system},
    ui::{
        components::{action, icon, page_title, panel, row},
        pulse,
        theme::{Theme, strong},
    },
};
use egui::{Align2, FontId, Rect, StrokeKind, Ui, pos2, vec2};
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
        ui.add_space(20.0);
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
        banner(ui, t, info, system::uptime());
        ui.add_space(18.0);
        details::show(ui, t, info);
    }

    fn header(&self, ui: &mut Ui, t: Theme) -> bool {
        let (bar, title) = page_title(ui, Page::System.title(), t);
        let p = ui.painter();
        let (glyph, status, color) = if self.failed {
            (icons::WARNING_CIRCLE, "刷新失败", t.amber)
        } else if self.pending.is_some() {
            (icons::CIRCLE_NOTCH, "读取中", t.muted)
        } else {
            (icons::CHECK_CIRCLE, "本机数据", t.green)
        };
        let badge =
            Rect::from_center_size(title.right_center() + vec2(57.0, 1.0), vec2(90.0, 28.0));
        p.rect_filled(badge, 7, color.gamma_multiply(0.12));
        icon(p, badge.left_center() + vec2(16.0, 0.0), glyph, 16.0, color);
        p.text(
            badge.center() + vec2(10.0, 0.0),
            Align2::CENTER_CENTER,
            status,
            FontId::proportional(13.0),
            color,
        );

        let button =
            Rect::from_center_size(bar.right_center() - vec2(54.0, 0.0), vec2(108.0, 34.0));
        let response = action(ui, button, "refresh-system-info");
        let enabled = self.pending.is_none();
        let hover = enabled && (response.hovered() || response.has_focus());
        let ink = if hover {
            t.accent
        } else if enabled {
            t.secondary
        } else {
            t.muted
        };
        p.rect(
            button,
            8,
            if hover { t.surface } else { t.panel },
            t.border(),
            StrokeKind::Inside,
        );
        icon(
            p,
            button.left_center() + vec2(20.0, 0.0),
            icons::ARROWS_CLOCKWISE,
            17.0,
            ink,
        );
        p.text(
            button.center() + vec2(10.0, 0.0),
            Align2::CENTER_CENTER,
            "刷新配置",
            strong(14.0),
            ink,
        );
        if bar.width() >= 550.0
            && let Some(info) = &self.info
        {
            p.text(
                button.left_center() - vec2(16.0, 0.0),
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

fn banner(ui: &mut Ui, t: Theme, info: &SystemInfo, uptime: Option<u64>) {
    let wide = ui.available_width() >= 665.0;
    let banner = row(ui, if wide { 142.0 } else { 160.0 });
    let p = ui.painter();
    panel(p, banner, t);
    if wide {
        let wave = Rect::from_min_max(
            banner.min + vec2(banner.width() * 0.38, 8.0),
            banner.max + vec2(-2.0, 33.0),
        );
        let mut background = p.with_clip_rect(banner.shrink(3.0));
        background.set_opacity(0.62);
        pulse::paint(&background, wave);
    } else {
        p.hline(
            banner.left() + 20.0..=banner.right() - 20.0,
            banner.top() + 94.0,
            t.border(),
        );
    }
    let center = if wide {
        banner.left_center() + vec2(58.0, 0.0)
    } else {
        banner.min + vec2(45.0, 47.0)
    };
    let side = if wide { 66.0 } else { 50.0 };
    p.rect_filled(
        Rect::from_center_size(center, vec2(side, side)),
        14,
        t.accent.gamma_multiply(0.12),
    );
    icon(p, center, icons::DESKTOP_TOWER, side * 0.57, t.accent);
    let start = center.x + side / 2.0 + if wide { 22.0 } else { 16.0 };
    let end = banner.right() - if wide { 270.0 } else { 20.0 };
    for (i, value) in [info.host.as_deref(), info.device.as_deref()]
        .into_iter()
        .enumerate()
    {
        let main = i == 0;
        let text = value.unwrap_or("—");
        let font = if main {
            strong(if wide { 23.0 } else { 19.0 })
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
    let right = banner.right() - if wide { 28.0 } else { 20.0 };
    let at = if wide {
        pos2(right - 104.0, center.y - 19.0)
    } else {
        banner.left_bottom() + vec2(30.0, -33.0)
    };
    icon(p, at, icons::CLOCK, 18.0, t.green);
    p.text(
        at + vec2(15.0, 0.0),
        Align2::LEFT_CENTER,
        "系统运行时间",
        FontId::proportional(14.0),
        t.secondary,
    );
    let y = if wide { center.y + 14.0 } else { at.y };
    p.text(
        pos2(right, y),
        Align2::RIGHT_CENTER,
        format_uptime(uptime),
        strong(if wide { 27.0 } else { 21.0 }),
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
