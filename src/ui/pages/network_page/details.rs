use super::{
    NetworkPage, icon,
    list::Entry,
    panel,
    table::{ellipsis, state_color},
};
use crate::{
    model::{
        Process, ProcessKey,
        network::{Connection, State},
    },
    ui::{
        components::{action, format_memory},
        pages::process_page::{format_cpu, process_icon},
        theme::{Theme, strong},
    },
};
use egui::{Align2, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant};

impl NetworkPage {
    pub(super) fn details(
        &mut self,
        ui: &Ui,
        area: Rect,
        t: Theme,
        entry: Entry,
        data: &[Process],
    ) -> Option<ProcessKey> {
        let narrow = area.width() < 690.0;
        let (owner, connection) = if narrow {
            (
                Rect::from_min_size(area.min, vec2(area.width(), 86.0)),
                Rect::from_min_max(area.min + vec2(0.0, 96.0), area.max),
            )
        } else {
            let half = (area.width() - 14.0) * 0.5;
            (
                Rect::from_min_size(area.min, vec2(half, area.height())),
                Rect::from_min_max(area.min + vec2(half + 14.0, 0.0), area.max),
            )
        };
        let p = ui.painter();
        panel(p, owner, t);
        connection_info(ui, connection, t, entry.socket);
        let process = entry.process(data);
        let name = entry.name(data);
        let (glyph, color) = process_icon(name, t);
        let center = owner.min + vec2(41.0, 43.0);
        p.rect_filled(
            Rect::from_center_size(center, vec2(46.0, 46.0)),
            11,
            color.gamma_multiply(0.14),
        );
        icon(p, center, glyph, 27.0, color);
        let left = owner.left() + 78.0;
        let label_at = pos2(left, owner.top() + 30.0);
        let width = owner.right() - left - if process.is_some() { 130.0 } else { 16.0 };
        ellipsis(p, label_at, width, name, strong(19.0), t.fg);
        ui.interact(
            Rect::from_min_size(label_at - vec2(0.0, 12.0), vec2(width, 24.0)),
            ui.make_persistent_id("owner-name"),
            egui::Sense::hover(),
        )
        .on_hover_text(name);
        let pid = entry.socket.pid;
        let line = p.text(
            pos2(left, owner.top() + 57.0),
            Align2::LEFT_CENTER,
            if pid == 0 {
                "PID —".into()
            } else {
                format!("PID {pid}")
            },
            FontId::proportional(14.0),
            t.secondary,
        );
        let Some(process) = process else {
            if !narrow {
                let reason = if pid == 0 {
                    "系统未提供所属进程，无法查看进程详情"
                } else {
                    "进程已退出或暂时无法核实身份"
                };
                p.text(
                    owner.left_bottom() + vec2(18.0, -40.0),
                    Align2::LEFT_CENTER,
                    reason,
                    FontId::proportional(13.0),
                    t.muted,
                );
            }
            return None;
        };

        let key = process.key;
        let copy = Rect::from_center_size(line.right_center() + vec2(18.0, 0.0), vec2(27.0, 25.0));
        let click = action(ui, copy, ("copy-pid", key)).on_hover_text("复制 PID");
        if click.clicked() {
            ui.ctx().copy_text(pid.to_string());
            self.copied = Some((key, Instant::now() + Duration::from_millis(1200)));
            ui.ctx().request_repaint_after(Duration::from_millis(1200));
        }
        let copied = self
            .copied
            .is_some_and(|(target, until)| target == key && Instant::now() < until);
        icon(
            p,
            copy.center(),
            if copied { icons::CHECK } else { icons::COPY },
            16.0,
            if copied {
                t.green
            } else if click.hovered() {
                t.accent
            } else {
                t.muted
            },
        );
        let button =
            Rect::from_center_size(owner.right_top() + vec2(-69.0, 42.0), vec2(104.0, 34.0));
        let click = action(ui, button, ("owner-details", key));
        let alpha = if click.hovered() || click.has_focus() {
            0.22
        } else {
            0.12
        };
        p.rect_filled(button, 8, t.accent.gamma_multiply(alpha));
        icon(
            p,
            button.left_center() + vec2(19.0, 0.0),
            icons::ARROW_SQUARE_OUT,
            17.0,
            t.accent,
        );
        p.text(
            button.center() + vec2(10.0, 0.0),
            Align2::CENTER_CENTER,
            "进程详情",
            strong(14.0),
            t.accent,
        );

        if !narrow {
            let y = owner.top() + 85.0;
            p.hline(owner.left() + 18.0..=owner.right() - 18.0, y, t.border());
            let seconds = process.run_seconds;
            let time = format!(
                "{:02}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            );
            let mid = (owner.bottom() + y) / 2.0;
            let values = [
                ("CPU", format_cpu(process.cpu_percent)),
                ("内存", format_memory(process.memory_bytes)),
                ("运行时长", time),
            ];
            for (i, (title, value)) in values.into_iter().enumerate() {
                let x = owner.left() + 20.0 + (owner.width() - 30.0) * i as f32 / 3.0;
                p.text(
                    pos2(x, mid - 14.0),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(13.0),
                    t.muted,
                );
                p.text(
                    pos2(x, mid + 13.0),
                    Align2::LEFT_CENTER,
                    value,
                    strong(16.0),
                    t.fg,
                );
            }
        }
        click.clicked().then_some(key)
    }
}

fn connection_info(ui: &Ui, rect: Rect, t: Theme, c: Connection) {
    let p = ui.painter();
    panel(p, rect, t);
    let short = rect.height() < 160.0;
    let y = rect.top() + if short { 23.0 } else { 30.0 };
    let left = rect.left() + 18.0;
    icon(p, pos2(left + 10.0, y), icons::SHARE_NETWORK, 20.0, t.blue);
    p.text(
        pos2(left + 29.0, y),
        Align2::LEFT_CENTER,
        "连接信息",
        strong(16.0),
        t.fg,
    );
    let state = state_color(c, t);
    let badge = Rect::from_center_size(pos2(rect.right() - 69.0, y), vec2(100.0, 26.0));
    p.rect_filled(badge, 7, state.gamma_multiply(0.11));
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        c.state.label(),
        strong(13.0),
        state,
    );
    let address = if c.local.is_ipv4() { "IPv4" } else { "IPv6" };
    let remote = match c.state {
        State::Listen => "等待连接".into(),
        State::UdpBound => "—".into(),
        _ => c.remote.map_or_else(|| "—".into(), |r| r.to_string()),
    };
    let fields = [
        ("传输协议", format!("{}  ·  {address}", c.state.protocol())),
        ("本地地址", c.local.to_string()),
        ("远端地址", remote),
    ];
    let step = (rect.bottom() - y - 10.0) / 3.4;
    for (i, (label, value)) in fields.into_iter().enumerate() {
        let y = y + step * (i + 1) as f32;
        p.text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            t.muted,
        );
        let at = pos2(left + 92.0, y);
        let width = rect.right() - at.x - 18.0;
        ellipsis(p, at, width, &value, FontId::proportional(14.0), t.fg);
        ui.interact(
            Rect::from_min_size(at - vec2(0.0, 12.0), vec2(width, 24.0)),
            ui.make_persistent_id(("endpoint", i)),
            egui::Sense::hover(),
        )
        .on_hover_text(value);
    }
}
