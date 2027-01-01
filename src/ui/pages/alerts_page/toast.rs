use super::{Alert, AlertsPage, Status, Theme, duration_label, records::status};
use crate::ui::{
    components::{action, icon},
    theme::strong,
};
use egui::{Align2, Area, Context, FontId, Order, Rect, Stroke, StrokeKind, vec2};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant};

pub(super) struct Toast {
    id: u64,
    until: Option<Instant>,
}

impl Toast {
    pub(super) fn new(event: &Alert) -> Self {
        Self {
            id: event.id,
            until: None,
        }
    }
}

impl AlertsPage {
    /// 不改变焦点或选中行。关闭浮层后，侧边栏的未读标记保留到打开记录页。
    pub fn toast(&mut self, ctx: &Context, t: Theme) -> bool {
        let Some(toast) = &mut self.toast else {
            return false;
        };
        let now = Instant::now();
        // 弹窗遮挡期间先保留未读状态，能显示时再开始倒计时。
        let until = *toast
            .until
            .get_or_insert_with(|| now + Duration::from_secs(12));
        if now >= until {
            self.toast = None;
            return false;
        }
        ctx.request_repaint_after(until - now);
        // 窗口还原时，触发过的进程可能已经退出或恢复。展示最新状态，保留触发读数。
        let Some(event) = self.report.events.iter().find(|e| e.id == toast.id) else {
            self.toast = None;
            return false;
        };
        let unread = self.unread();
        let size = vec2(384.0_f32.min(ctx.content_rect().width() - 32.0), 146.0);
        let result = Area::new(egui::Id::unique("resource-toast"))
            .order(Order::Foreground)
            .movable(false)
            .default_size(size)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-19.0, -57.0))
            .show(ctx, |ui| {
                let rect = ui.allocate_space(size).1;
                let p = ui.painter();
                p.rect(
                    rect,
                    13,
                    t.panel,
                    Stroke::new(1.0, t.amber.gamma_multiply(0.65)),
                    StrokeKind::Inside,
                );
                let at = rect.min + vec2(32.0, 31.0);
                p.rect_filled(
                    Rect::from_center_size(at, vec2(34.0, 34.0)),
                    9,
                    t.amber.gamma_multiply(0.14),
                );
                icon(p, at, icons::BELL_RINGING, 21.0, t.amber);
                let title = event.title();
                let heading = p.text(
                    at + vec2(28.0, 0.0),
                    Align2::LEFT_CENTER,
                    title,
                    strong(17.0),
                    t.fg,
                );
                if event.status != Status::Active {
                    let (state, fg) = status(t, event.status);
                    p.text(
                        heading.right_center() + vec2(12.0, 0.0),
                        Align2::LEFT_CENTER,
                        state,
                        strong(13.0),
                        fg,
                    );
                }
                let close =
                    Rect::from_center_size(rect.right_top() + vec2(-23.0, 24.0), vec2(28.0, 28.0));
                let hide = action(ui, close, "dismiss").on_hover_text("收起提醒");
                if hide.hovered() || hide.has_focus() {
                    p.rect_filled(close, 7, t.surface);
                }
                icon(p, close.center(), icons::X, 16.0, t.muted);
                let pid = p.text(
                    rect.right_top() + vec2(-18.0, 67.0),
                    Align2::RIGHT_CENTER,
                    event.identity(),
                    FontId::monospace(12.0),
                    t.muted,
                );
                let mut name = egui::text::LayoutJob::simple_singleline(
                    event.name.to_string(),
                    strong(15.0),
                    t.fg,
                );
                name.wrap = egui::text::TextWrapping::truncate_at_width(
                    (pid.left() - rect.left() - 36.0).max(1.0),
                );
                let name = p.layout_job(name);
                p.galley(
                    rect.min + vec2(18.0, 67.0 - name.size().y / 2.0),
                    name,
                    t.fg,
                );
                let info = format!(
                    "触发时 {}   ·   阈值 {}   ·   持续 {}",
                    event.metric.display(event.trigger.value),
                    event.metric.threshold(event.limit),
                    duration_label(event.duration)
                );
                p.text(
                    rect.min + vec2(18.0, 91.0),
                    Align2::LEFT_CENTER,
                    info,
                    FontId::proportional(13.0),
                    t.secondary,
                );
                p.text(
                    rect.left_bottom() + vec2(18.0, -23.0),
                    Align2::LEFT_CENTER,
                    event.trigger.time(),
                    FontId::proportional(13.0),
                    t.muted,
                );
                let link = Rect::from_center_size(
                    rect.right_bottom() - vec2(83.0, 23.0),
                    vec2(144.0, 31.0),
                );
                let click = action(ui, link, "view-alerts");
                let label = if unread > 1 {
                    format!("查看提醒（{unread}）")
                } else {
                    "查看提醒".into()
                };
                let fg = if click.hovered() || click.has_focus() {
                    t.fg
                } else {
                    t.accent
                };
                p.text(
                    link.right_center() - vec2(26.0, 0.0),
                    Align2::RIGHT_CENTER,
                    label,
                    strong(14.0),
                    fg,
                );
                icon(
                    p,
                    link.right_center() - vec2(12.0, 0.0),
                    icons::ARROW_RIGHT,
                    17.0,
                    fg,
                );
                let quiet = super::quiet::shortcut(
                    ui,
                    t,
                    Rect::from_center_size(
                        rect.left_bottom() + vec2(152.0, -23.0),
                        vec2(82.0, 30.0),
                    ),
                    event.id,
                    &event.name,
                    event.scope,
                );
                (hide.clicked(), click.clicked(), quiet)
            })
            .inner;
        if result.2 {
            self.quick = Some(super::quiet::Dialog::Application(
                event.name.to_string(),
                event.scope,
            ));
        }
        if result.0 || result.1 || result.2 {
            self.toast = None;
            ctx.request_repaint();
        }
        result.1
    }
}
