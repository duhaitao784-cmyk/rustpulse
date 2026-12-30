use super::{
    Category, Family, NetworkPage, Open, icon,
    list::{Column, Entry, host},
    panel, row,
};
use crate::{
    model::{
        Process,
        network::{Connection, State},
    },
    ui::{
        LiveView,
        components::action,
        pages::process_page::process_icon,
        theme::{Theme, strong},
    },
};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;

impl NetworkPage {
    pub(super) fn table(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        area: Rect,
        live: &LiveView,
        data: &[Process],
        detail_space: f32,
    ) -> Option<Open> {
        let p = ui.painter();
        panel(p, area, t);
        let narrow = area.width() < 760.0;
        let short = area.height() < 180.0;
        let cols = columns(area.width(), narrow);
        let top = area.top() + if short { 31.0 } else { 40.0 };
        let bottom = area.bottom() - if short { 28.0 } else { 39.0 };
        let head = Rect::from_min_max(area.min + vec2(1.0, 1.0), pos2(area.right() - 1.0, top));
        p.rect_filled(
            head,
            egui::CornerRadius {
                nw: 11,
                ne: 11,
                ..Default::default()
            },
            t.surface,
        );
        for &(col, x, w) in &cols {
            let cell = Rect::from_min_size(head.min + vec2(x, 0.0), vec2(w, head.height()));
            let click = action(ui, cell, ("network-sort", col));
            let active = self.list.sort == col;
            let fg = if active {
                t.accent
            } else if click.hovered() || click.has_focus() {
                t.fg
            } else {
                t.muted
            };
            let label = p.text(
                cell.left_center(),
                Align2::LEFT_CENTER,
                col.label(),
                strong(13.0),
                fg,
            );
            if active {
                icon(
                    p,
                    label.right_center() + vec2(9.0, 0.0),
                    if self.list.descending {
                        icons::ARROW_DOWN
                    } else {
                        icons::ARROW_UP
                    },
                    13.0,
                    fg,
                );
            }
            if click.clicked() {
                self.list.sort_by(col);
                self.reset_scroll = true;
                ui.ctx().request_repaint();
            }
        }
        let body = Rect::from_min_max(head.left_bottom(), pos2(head.right(), bottom));
        self.footer(
            ui,
            t,
            Rect::from_min_max(body.left_bottom(), area.max),
            detail_space > 0.0,
        );
        if self.list.visible.is_empty() {
            self.empty(ui, body, t, live);
            return None;
        }

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("network-rows")
            .auto_shrink([false, false])
            .min_scrolled_height(0.0);
        let height = if narrow { 56.0 } else { 46.0 };
        let reveal = self
            .reveal_after
            .is_some_and(|at| ui.input(|i| i.time >= at));
        if reveal {
            self.reveal_after = None;
        }
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.0);
        } else if reveal
            && let Some(key) = self.list.selected
            && let Some(i) = self.list.visible.iter().position(|e| e.key(data) == key)
        {
            scroll =
                scroll.vertical_scroll_offset(((i + 1) as f32 * height - body.height()).max(0.0));
        }
        let focus = self.list.focused(data).map(|e| e.key(data));
        let mut open = None;
        scroll.show_rows(&mut child, height, self.list.visible.len(), |ui, range| {
            for i in range {
                let entry = self.list.visible[i];
                let key = entry.key(data);
                let rect = row(ui, height);
                // 多个 UDP 套接字可以共享同一端口，行号仅用于区分重复控件。
                let click = action(ui, rect, ("connection", key, i));
                let p = ui.painter();
                if focus == Some(key) {
                    p.rect_filled(rect, 0, t.accent.gamma_multiply(0.10));
                    p.rect_filled(
                        Rect::from_min_size(rect.min, vec2(3.0, height)),
                        0,
                        t.accent,
                    );
                } else if click.hovered() || click.has_focus() {
                    p.rect_filled(rect, 0, t.surface);
                }
                if i > 0 {
                    p.hline(rect.x_range(), rect.top(), t.border());
                }
                draw_entry(p, rect, t, &cols, entry, data, narrow);
                if click.double_clicked() || click.secondary_clicked() {
                    self.list.selected = Some(key);
                    if let Some(owner) = key.1 {
                        open = Some(if click.double_clicked() {
                            Open::Details(owner)
                        } else {
                            Open::Menu(owner, click.interact_pointer_pos().unwrap_or(rect.center()))
                        });
                    }
                } else if click.clicked() {
                    self.list.selected = if self.list.selected == Some(key) {
                        None
                    } else {
                        Some(key)
                    };
                    // 展开详情会遮住靠下的行。先让双击落在原行，再把该行移进可见区域。
                    if focus.is_none()
                        && detail_space > 0.0
                        && rect.bottom() > body.bottom() - detail_space
                    {
                        let delay = ui.ctx().options(|o| o.input_options.max_double_click_delay);
                        self.reveal_after = Some(ui.input(|i| i.time) + delay);
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs_f64(delay));
                    }
                    ui.ctx().request_repaint();
                }
                if click.hovered() {
                    let c = entry.socket;
                    let remote = c.remote.map(|a| format!("  →  {a}")).unwrap_or_default();
                    let name = entry.name(data);
                    let pid = if c.pid == 0 {
                        String::new()
                    } else {
                        format!("  ·  PID {}", c.pid)
                    };
                    click.on_hover_text(format!(
                        "{}  ·  {}{remote}\n{name}{pid}",
                        c.state.protocol(),
                        c.local
                    ));
                }
            }
        });
        open
    }

    fn footer(&mut self, ui: &Ui, t: Theme, rect: Rect, can_expand: bool) {
        let p = ui.painter();
        p.hline(rect.x_range(), rect.top(), t.border());
        p.text(
            rect.left_center() + vec2(15.0, 0.0),
            Align2::LEFT_CENTER,
            format!(
                "{} 条记录  ·  {} 个进程",
                self.list.visible.len(),
                self.list.owners
            ),
            FontId::proportional(13.0),
            t.muted,
        );
        if rect.width() >= 700.0 && self.list.owners > 0 {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                if can_expand {
                    "单击查看连接  ·  双击查看进程  ·  右键操作"
                } else {
                    "双击查看进程  ·  右键操作"
                },
                FontId::proportional(12.0),
                t.muted,
            );
        }
        for (i, (family, label)) in [
            (Family::All, "全部"),
            (Family::V4, "IPv4"),
            (Family::V6, "IPv6"),
        ]
        .into_iter()
        .enumerate()
        {
            let at = rect.right_center() - vec2(139.0 - 52.0 * i as f32, 0.0);
            let button = Rect::from_center_size(at, vec2(49.0, rect.height().min(26.0)));
            let click = action(ui, button, ("address-family", family));
            let selected = self.list.family == family;
            if selected || click.hovered() || click.has_focus() {
                p.rect_filled(
                    button,
                    6,
                    if selected {
                        t.accent.gamma_multiply(0.12)
                    } else {
                        t.surface
                    },
                );
            }
            p.text(
                at,
                Align2::CENTER_CENTER,
                label,
                strong(13.0),
                if selected { t.accent } else { t.secondary },
            );
            if click.clicked() {
                self.list.family = family;
                self.filter_changed();
                ui.ctx().request_repaint();
            }
        }
    }

    fn empty(&self, ui: &Ui, rect: Rect, t: Theme, live: &LiveView) {
        let (glyph, msg) = if let Some(message) = live.error {
            (icons::WARNING_CIRCLE, message)
        } else if live.history.is_empty() {
            (icons::CLOCK, "正在读取本机连接…")
        } else if let Some(message) = self.list.invalid {
            (icons::WARNING_CIRCLE, message)
        } else if !self.list.failures.is_empty() {
            (icons::WARNING_CIRCLE, "网络数据不完整，正在重试")
        } else if self.list.category != Category::All || self.list.family != Family::All {
            (icons::FUNNEL, "当前筛选无匹配记录，请检查协议和地址类型")
        } else if !self.list.query.trim().is_empty() {
            (icons::MAGNIFYING_GLASS, "本次采样未发现匹配记录")
        } else {
            (icons::NETWORK, "本次采样没有连接记录")
        };
        let tall = rect.height() > 95.0;
        if tall {
            icon(
                ui.painter(),
                rect.center() - vec2(0.0, 19.0),
                glyph,
                30.0,
                t.muted,
            );
        }
        ui.painter().text(
            rect.center() + vec2(0.0, if tall { 17.0 } else { 0.0 }),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(14.0),
            t.muted,
        );
    }
}

fn columns(width: f32, narrow: bool) -> Vec<(Column, f32, f32)> {
    use Column::*;
    let mut x = if narrow { 10.0 } else { 17.0 };
    let mut columns = Vec::new();
    let fields = if narrow {
        vec![
            (Port, 79.0),
            (Protocol, 54.0),
            (State, 92.0),
            (Process, width - 307.0),
            (Pid, 62.0),
        ]
    } else {
        let rest = width - 362.0;
        vec![
            (Port, 94.0),
            (Protocol, 72.0),
            (Local, rest * 0.276),
            (Remote, rest * 0.37),
            (State, 100.0),
            (Process, rest * 0.354),
            (Pid, 62.0),
        ]
    };
    for (field, w) in fields {
        columns.push((field, x, w));
        x += w;
    }
    columns
}

pub(super) fn state_color(c: Connection, t: Theme) -> Color32 {
    match c.state {
        State::Listen => t.blue,
        State::Established => t.green,
        State::UdpBound => t.purple,
        State::SynReceived | State::SynSent => t.amber,
        _ => t.muted,
    }
}

pub(super) fn ellipsis(p: &Painter, at: Pos2, width: f32, text: &str, font: FontId, fg: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    let galley = p.layout_job(job);
    p.galley(at - vec2(0.0, galley.size().y * 0.5), galley, fg);
}

fn draw_entry(
    p: &Painter,
    rect: Rect,
    t: Theme,
    cols: &[(Column, f32, f32)],
    entry: Entry,
    data: &[Process],
    narrow: bool,
) {
    let c = entry.socket;
    let y = if narrow {
        rect.top() + 17.0
    } else {
        rect.center().y
    };
    for &(field, x, w) in cols {
        let at = pos2(rect.left() + x, y);
        match field {
            Column::Port => {
                p.text(at, Align2::LEFT_CENTER, c.local.port(), strong(15.0), t.fg);
            }
            Column::Protocol => {
                let color = if c.state == State::UdpBound {
                    t.purple
                } else {
                    t.blue
                };
                let badge = Rect::from_center_size(at + vec2(20.0, 0.0), vec2(41.0, 21.0));
                p.rect_filled(badge, 5, color.gamma_multiply(0.12));
                p.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    c.state.protocol(),
                    strong(12.0),
                    color,
                );
            }
            Column::Local => ellipsis(
                p,
                at,
                w - 9.0,
                &host(c.local),
                FontId::proportional(14.0),
                t.secondary,
            ),
            Column::Remote => ellipsis(
                p,
                at,
                w - 9.0,
                &c.remote.map_or_else(|| "—".into(), |r| r.to_string()),
                FontId::proportional(14.0),
                t.secondary,
            ),
            Column::State => {
                let color = state_color(c, t);
                p.circle_filled(at + vec2(4.0, 0.0), 3.0, color);
                p.text(
                    at + vec2(14.0, 0.0),
                    Align2::LEFT_CENTER,
                    c.state.label(),
                    FontId::proportional(13.0),
                    color,
                );
            }
            Column::Process => {
                let name = entry.name(data);
                let offset = if narrow {
                    0.0
                } else {
                    let (glyph, color) = process_icon(name, t);
                    icon(p, at + vec2(10.0, 0.0), glyph, 18.0, color);
                    26.0
                };
                ellipsis(
                    p,
                    at + vec2(offset, 0.0),
                    w - offset - 8.0,
                    name,
                    FontId::proportional(14.0),
                    if entry.process(data).is_some() {
                        t.fg
                    } else {
                        t.muted
                    },
                );
            }
            Column::Pid => {
                let text = if c.pid == 0 {
                    "—".into()
                } else {
                    c.pid.to_string()
                };
                ellipsis(
                    p,
                    at,
                    w - 2.0,
                    &text,
                    FontId::proportional(14.0),
                    t.secondary,
                );
            }
        }
    }
    if narrow {
        let endpoints = c
            .remote
            .map_or_else(|| c.local.to_string(), |r| format!("{}  →  {r}", c.local));
        ellipsis(
            p,
            rect.min + vec2(10.0, 39.0),
            rect.width() - 22.0,
            &endpoints,
            FontId::proportional(12.0),
            t.muted,
        );
    }
}
