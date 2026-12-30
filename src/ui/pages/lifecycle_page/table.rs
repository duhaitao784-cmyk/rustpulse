use super::{
    Filter, LifecyclePage, Record, Theme, action, duration, icon, panel, parent_text, row, strong,
    time,
};
use crate::{model::lifecycle::RETAIN_EXITED, ui::pages::process_page::process_icon};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::SystemTime;

impl LifecyclePage {
    pub(super) fn table(&mut self, ui: &mut Ui, t: Theme) {
        let compact = ui.available_width() < 766.0;
        let area = row(ui, (ui.available_height() - 1.0).max(165.0));
        panel(ui.painter(), area, t);
        let mut body = area.shrink(1.0);
        body.max.y -= 36.0;
        self.footer(ui, t, body);
        if !compact {
            let head = Rect::from_min_size(body.min, vec2(body.width(), 38.0));
            let columns = Columns::new(head);
            let p = ui.painter();
            let rounding = egui::CornerRadius {
                nw: 11,
                ne: 11,
                ..Default::default()
            };
            p.rect_filled(head, rounding, t.surface);
            for (x, align, label) in [
                (columns.name, Align2::LEFT_CENTER, "进程名称"),
                (columns.parent, Align2::LEFT_CENTER, "父进程"),
                (columns.start, Align2::CENTER_CENTER, "启动时间"),
                (columns.end, Align2::CENTER_CENTER, "退出时间"),
                (columns.elapsed, Align2::CENTER_CENTER, "运行时长"),
                (columns.status, Align2::CENTER_CENTER, "状态"),
            ] {
                p.text(
                    pos2(x, head.center().y),
                    align,
                    label,
                    strong(13.0),
                    t.secondary,
                );
            }
            body.min.y += head.height();
        } else {
            body.min.y += 4.0;
        }
        if self.indices.is_empty() {
            let message = if self.report.since.is_none() {
                self.report.error.unwrap_or("正在读取本机进程…")
            } else if !self.query.trim().is_empty() {
                "没有匹配的进程，按 Esc 清空搜索"
            } else if self.filter == Filter::Exited {
                "暂时没有退出的进程"
            } else if self.filter == Filter::New {
                "正在等待新进程启动"
            } else {
                "暂无进程记录"
            };
            ui.painter().text(
                body.center(),
                Align2::CENTER_CENTER,
                message,
                strong(15.0),
                t.secondary,
            );
            return;
        }
        let now = self.at();
        let height = if compact { 90.0 } else { 62.0 };
        let mut table = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut scroll = egui::ScrollArea::vertical().id_salt("lifecycle-rows");
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let output = scroll
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show_rows(&mut table, height, self.indices.len(), |ui, range| {
                for i in range {
                    let r = &self.report.rows[self.indices[i]];
                    let rect = row(ui, height);
                    let response = action(ui, rect, ("process-lifetime", r.id));
                    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
                    if response.hovered() || response.has_focus() {
                        p.rect_filled(rect, 5, t.surface);
                    }
                    let left = rect.left() + 16.0;
                    p.hline(left..=rect.right() - 16.0, rect.bottom() - 0.5, t.border());
                    if compact {
                        compact_row(&p, t, rect, r, now);
                    } else {
                        wide_row(&p, t, rect, r, now);
                    }
                    icon(
                        &p,
                        rect.right_center() - vec2(22.0, 0.0),
                        icons::CARET_RIGHT,
                        16.0,
                        t.muted,
                    );
                    if response.clicked() {
                        self.trail.push(r.clone());
                        self.copied = None;
                    }
                }
            });
        // 向下翻页时让行留在原处，滚回顶部时自动回到实时视图。手动定格只由用户解除。
        if !self.details_open() {
            let scrolled = output.state.clamped_offset().y > 1.0;
            if scrolled && self.hold.is_none() && self.report.error.is_none() {
                self.hold = Some(super::Hold {
                    at: now,
                    scrolling: true,
                    latest: None,
                });
            } else if !scrolled && self.hold.as_ref().is_some_and(|hold| hold.scrolling) {
                self.resume();
            }
        }
    }

    fn footer(&self, ui: &Ui, t: Theme, body: Rect) {
        let p = ui.painter();
        let rect = Rect::from_min_size(body.left_bottom(), vec2(body.width(), 36.0));
        let narrow = rect.width() < 660.0;
        let message = if let Some(error) = self.report.error {
            error
        } else if self.hold.is_some() {
            "后台继续追踪，点「已定格」回到最新记录"
        } else if narrow {
            "最近活动优先 · 单击查看详情"
        } else {
            "最近活动优先   ·   单击查看详情与父进程   ·   仅保留本次运行记录"
        };
        let color = if self.report.error.is_some() {
            t.amber
        } else {
            t.muted
        };
        p.hline(rect.x_range(), rect.top(), t.border());
        icon(
            p,
            rect.left_center() + vec2(22.0, 0.0),
            icons::INFO,
            16.0,
            color,
        );
        p.text(
            rect.left_center() + vec2(36.0, 0.0),
            Align2::LEFT_CENTER,
            message,
            FontId::proportional(12.5),
            color,
        );
        let count = self.indices.len();
        let right = if narrow || self.report.interval.is_zero() {
            format!("{count} 条")
        } else {
            format!(
                "{} ms 采样   ·   {count} 条记录",
                self.report.interval.as_millis()
            )
        };
        p.text(
            rect.right_center() - vec2(16.0, 0.0),
            Align2::RIGHT_CENTER,
            right,
            FontId::proportional(12.5),
            t.muted,
        );
        ui.interact(rect, ui.scope_id().with("lifecycle-info"), egui::Sense::hover()).on_hover_text(format!(
            "保留全部运行中进程和最近 {RETAIN_EXITED} 条退出记录，已淘汰 {} 条。\n采样间隔内启动并退出的进程可能未被观测到。\n“约”表示按首次发现进程消失的时间估算。", self.report.discarded));
    }
}

struct Columns {
    name: f32,
    parent: f32,
    start: f32,
    end: f32,
    elapsed: f32,
    status: f32,
}

impl Columns {
    fn new(rect: Rect) -> Self {
        let right = rect.right();
        Self {
            name: rect.left() + 18.0,
            parent: rect.left() + (rect.width() - 476.0) * 0.54,
            start: right - 421.0,
            end: right - 294.0,
            elapsed: right - 178.0,
            status: right - 77.0,
        }
    }
}

pub(super) fn clipped(
    p: &Painter,
    at: Pos2,
    max_width: f32,
    value: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(value.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(1.0));
    let text = p.layout_job(job);
    p.galley(at - vec2(0.0, text.size().y * 0.5), text, color);
}

fn identity(p: &Painter, t: Theme, at: Pos2, end: f32, r: &Record) {
    let (glyph, color) = process_icon(&r.name, t);
    let logo = at + vec2(15.0, 0.0);
    p.rect_filled(
        Rect::from_center_size(logo, vec2(30.0, 30.0)),
        8,
        color.gamma_multiply(0.13),
    );
    icon(p, logo, glyph, 19.0, color);
    let text = at + vec2(41.0, 0.0);
    clipped(
        p,
        text - vec2(0.0, 10.0),
        end - text.x,
        &r.name,
        strong(14.0),
        t.fg,
    );
    p.text(
        text + vec2(0.0, 10.0),
        Align2::LEFT_CENTER,
        format!("PID {}", r.pid),
        FontId::monospace(11.5),
        t.muted,
    );
}

pub(super) fn status(p: &Painter, t: Theme, at: Pos2, r: &Record) {
    let (label, color) = if r.exited.is_some() {
        ("已退出", t.muted)
    } else {
        ("运行中", t.green)
    };
    p.rect_filled(
        Rect::from_center_size(at, vec2(70.0, 24.0)),
        12,
        color.gamma_multiply(0.12),
    );
    p.circle_filled(at - vec2(22.0, 0.0), 3.2, color);
    p.text(
        at + vec2(6.0, 0.0),
        Align2::CENTER_CENTER,
        label,
        strong(12.0),
        color,
    );
}

fn wide_row(p: &Painter, t: Theme, rect: Rect, r: &Record, now: SystemTime) {
    let c = Columns::new(rect);
    let y = rect.center().y;
    identity(p, t, pos2(c.name, y), c.parent - 12.0, r);
    if let Some(parent) = &r.parent {
        let name = parent
            .instance
            .as_ref()
            .map_or("名称未确认", |(_, name)| name.as_ref());
        clipped(
            p,
            pos2(c.parent, y - 10.0),
            c.start - c.parent - 67.0,
            name,
            FontId::proportional(13.5),
            t.secondary,
        );
        p.text(
            pos2(c.parent, y + 10.0),
            Align2::LEFT_CENTER,
            format!("PID {}", parent.pid),
            FontId::monospace(11.5),
            t.muted,
        );
    } else {
        p.text(
            pos2(c.parent, y),
            Align2::LEFT_CENTER,
            "—",
            FontId::proportional(13.0),
            t.muted,
        );
    }
    for (x, value, placeholder, approx) in [
        (c.start, r.started, "未知", false),
        (
            c.end,
            r.exited.map(|e| e.at),
            "—",
            r.exited.is_some_and(|e| !e.exact),
        ),
    ] {
        if let Some(at) = value {
            let prefix = if approx { "约 " } else { "" };
            p.text(
                pos2(x, y - 9.0),
                Align2::CENTER_CENTER,
                format!("{prefix}{}", time(at, "%H:%M:%S%.3f")),
                FontId::monospace(12.5),
                if approx { t.amber } else { t.fg },
            );
            p.text(
                pos2(x, y + 10.0),
                Align2::CENTER_CENTER,
                time(at, "%Y-%m-%d"),
                FontId::monospace(11.5),
                t.muted,
            );
        } else {
            p.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                placeholder,
                FontId::proportional(13.0),
                t.muted,
            );
        }
    }
    p.text(
        pos2(c.elapsed, y),
        Align2::CENTER_CENTER,
        duration(r, now),
        FontId::proportional(13.0),
        t.secondary,
    );
    status(p, t, pos2(c.status, y), r);
}

fn compact_row(p: &Painter, t: Theme, rect: Rect, r: &Record, now: SystemTime) {
    let left = rect.left() + 14.0;
    let right = rect.right() - 42.0;
    let y = rect.top() + 25.0;
    identity(p, t, pos2(left, y), right - 90.0, r);
    status(p, t, pos2(right - 35.0, y), r);
    clipped(
        p,
        pos2(left, y + 29.0),
        right - left - 105.0,
        &format!("父进程  {}", parent_text(r)),
        FontId::proportional(12.5),
        t.secondary,
    );
    p.text(
        pos2(right, y + 29.0),
        Align2::RIGHT_CENTER,
        duration(r, now),
        FontId::proportional(12.5),
        t.secondary,
    );
    let start = r
        .started
        .map_or_else(|| "未知".into(), |s| time(s, "%H:%M:%S%.3f"));
    let end = r.exited.map_or_else(
        || "—".into(),
        |e| {
            format!(
                "{}{}",
                if e.exact { "" } else { "约 " },
                time(e.at, "%H:%M:%S%.3f")
            )
        },
    );
    p.text(
        pos2(left, y + 50.0),
        Align2::LEFT_CENTER,
        format!("启动  {start}     退出  {end}"),
        FontId::proportional(12.5),
        t.muted,
    );
}
