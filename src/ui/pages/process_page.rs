use super::Page;
use crate::ui::preview::{self, Process};
use crate::ui::{
    components::{Resource, action, header, icon, metric_cards, panel, row},
    theme::{Theme, strong},
};
use egui::{Align2, FontId, Frame, Key, Rect, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::cmp::Ordering;

#[derive(Default)]
pub struct ProcessPage {
    query: String,
    sort: Column,
    ascending: bool,
    selected: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Column {
    Name,
    Pid,
    State,
    #[default]
    Cpu,
    Memory,
    Disk,
    Network,
}

impl Column {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "进程名称",
            Self::Pid => "PID",
            Self::State => "状态",
            Self::Cpu => "CPU",
            Self::Memory => "内存",
            Self::Disk => "磁盘",
            Self::Network => "网络",
        }
    }

    fn compare(self, a: &Process, b: &Process) -> Ordering {
        match self {
            Self::Name => a
                .name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase()),
            Self::Pid => a.pid.cmp(&b.pid),
            Self::State => a.paused.cmp(&b.paused),
            Self::Cpu => a.cpu.total_cmp(&b.cpu),
            Self::Memory => a.memory.cmp(&b.memory),
            Self::Disk => a.disk.total_cmp(&b.disk),
            Self::Network => a.network.total_cmp(&b.network),
        }
    }
}

impl ProcessPage {
    pub fn show(&mut self, ui: &mut Ui, t: Theme, shortcuts: bool) -> Option<Resource> {
        let top = header(ui, Page::Processes.title(), t);
        let field = if top.width() >= 400.0 {
            let width = (top.width() - 212.0).min(290.0);
            Rect::from_center_size(
                top.right_center() - vec2(width / 2.0, 0.0),
                vec2(width, 38.0),
            )
        } else {
            ui.add_space(10.0);
            row(ui, 36.0)
        };
        self.search(ui, field, t, shortcuts);
        // 窗口较低时优先保证搜索框、表头和列表同时可见。
        let requested = if ui.available_height() >= 420.0 {
            ui.add_space(20.0);
            let card = metric_cards(ui, t, None);
            ui.add_space(20.0);
            card
        } else {
            ui.add_space(12.0);
            None
        };
        self.table(ui, t);
        requested
    }

    fn search(&mut self, ui: &mut Ui, rect: Rect, t: Theme, shortcuts: bool) {
        let id = ui.make_persistent_id("search");
        if shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::F)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if shortcuts
            && !self.query.is_empty()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.query.clear();
            ui.memory_mut(|m| m.surrender_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        let border = if focused {
            Stroke::new(1.0, t.accent)
        } else {
            t.border()
        };
        ui.painter()
            .rect(rect, 9, t.panel, border, StrokeKind::Inside);
        icon(
            ui.painter(),
            rect.left_center() + vec2(20.0, 0.0),
            icons::MAGNIFYING_GLASS,
            18.0,
            t.muted,
        );
        let edit = Rect::from_min_max(rect.min + vec2(36.0, 0.0), rect.max - vec2(32.0, 0.0));
        ui.place(
            edit,
            TextEdit::singleline(&mut self.query)
                .id(id)
                .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(0, 9)))
                .font(FontId::proportional(14.0))
                .text_color(t.fg)
                .min_size(edit.size())
                .desired_width(edit.width())
                .char_limit(128),
        );
        if self.query.is_empty() {
            let hint = if rect.width() < 235.0 {
                "名称或 PID"
            } else {
                "搜索进程名称或 PID"
            };
            ui.painter().text(
                edit.left_center() + vec2(2.0, 0.0),
                Align2::LEFT_CENTER,
                hint,
                FontId::proportional(14.0),
                t.muted,
            );
        }
        if self.query.is_empty() && !focused && rect.width() > 250.0 {
            ui.painter().text(
                rect.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                "Ctrl+F",
                FontId::monospace(11.0),
                t.muted,
            );
        } else if !self.query.is_empty() {
            let clear =
                Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(28.0, 28.0));
            icon(ui.painter(), clear.center(), icons::X, 16.0, t.muted);
            if action(ui, clear, "clear")
                .on_hover_text("清空搜索")
                .clicked()
            {
                self.query.clear();
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    fn filtered<'a>(&self, data: &'a [Process]) -> Vec<&'a Process> {
        let query = self.query.trim().to_ascii_lowercase();
        let mut rows: Vec<_> = data
            .iter()
            .filter(|p| {
                query.is_empty()
                    || p.name.to_ascii_lowercase().contains(&query)
                    || p.pid.to_string().contains(&query)
            })
            .collect();
        rows.sort_by(|a, b| {
            let order = self.sort.compare(a, b);
            if self.ascending {
                order
            } else {
                order.reverse()
            }
        });
        rows
    }

    fn table(&mut self, ui: &mut Ui, t: Theme) {
        let data = preview::processes(t);
        let rows = self.filtered(&data);
        let height = (ui.available_height() - 2.0).max(192.0);
        let table = row(ui, height);
        let p = ui.painter();
        panel(p, table, t);
        let top = table.top() + 45.0;
        let left = table.left() + 18.0;
        p.text(
            pos2(left, top - 22.0),
            Align2::LEFT_CENTER,
            "进程列表",
            strong(16.0),
            t.fg,
        );
        p.text(
            pos2(left + 78.0, top - 22.0),
            Align2::LEFT_CENTER,
            format!("{} 个进程", rows.len()),
            FontId::proportional(13.0),
            t.muted,
        );
        if let Some(selected) = rows.iter().find(|r| Some(r.pid) == self.selected) {
            p.text(
                pos2(table.right() - 18.0, top - 22.0),
                Align2::RIGHT_CENTER,
                format!("已选中  {}", selected.name),
                FontId::proportional(13.0),
                t.secondary,
            );
        }
        let head = Rect::from_min_size(
            pos2(table.left() + 1.0, top),
            vec2(table.width() - 2.0, 39.0),
        );
        p.rect_filled(head, 0, t.surface);

        let columns = columns(head.width());
        for &(column, start, end) in &columns {
            let cell = Rect::from_min_max(
                pos2(head.left() + start, head.top()),
                pos2(head.left() + end, head.bottom()),
            );
            let click = action(ui, cell, ("sort", column));
            let active = column == self.sort;
            let fg = if active {
                t.accent
            } else if click.hovered() || click.has_focus() {
                t.fg
            } else {
                t.muted
            };
            let anchor = if column == Column::Name {
                Align2::LEFT_CENTER
            } else {
                Align2::CENTER_CENTER
            };
            let at = if column == Column::Name {
                cell.left_center() + vec2(17.0, 0.0)
            } else {
                cell.center() - vec2(if active { 8.0 } else { 0.0 }, 0.0)
            };
            let label = p.text(at, anchor, column.label(), strong(13.0), fg);
            if active {
                icon(
                    p,
                    label.right_center() + vec2(10.0, 0.0),
                    if self.ascending {
                        icons::ARROW_UP
                    } else {
                        icons::ARROW_DOWN
                    },
                    13.0,
                    fg,
                );
            }
            if click.clicked() {
                self.ascending = if active {
                    !self.ascending
                } else {
                    matches!(column, Column::Name | Column::Pid | Column::State)
                };
                self.sort = column;
                ui.ctx().request_repaint();
            }
        }
        let body = Rect::from_min_max(head.left_bottom(), table.max - vec2(1.0, 6.0));
        if rows.is_empty() {
            icon(
                p,
                body.center() - vec2(0.0, 21.0),
                icons::MAGNIFYING_GLASS,
                30.0,
                t.muted,
            );
            p.text(
                body.center() + vec2(0.0, 16.0),
                Align2::CENTER_CENTER,
                "没有匹配的进程",
                FontId::proportional(15.0),
                t.muted,
            );
            return;
        }
        let mut viewport = ui.new_child(egui::UiBuilder::new().max_rect(body));
        egui::ScrollArea::vertical()
            .id_salt("process-rows")
            .auto_shrink([false, false])
            .show_rows(&mut viewport, 46.0, rows.len(), |ui, range| {
                for i in range {
                    let process = rows[i];
                    let rect = row(ui, 46.0);
                    let click = action(ui, rect, ("process", process.pid));
                    if columns[0].2 < 220.0 {
                        click.clone().on_hover_text(process.name);
                    }
                    if click.clicked() {
                        self.selected = if self.selected == Some(process.pid) {
                            None
                        } else {
                            Some(process.pid)
                        };
                    }
                    let p = ui.painter();
                    if self.selected == Some(process.pid) {
                        p.rect_filled(rect, 0, t.accent.gamma_multiply(0.12));
                    } else if click.hovered() || click.has_focus() {
                        p.rect_filled(rect, 0, t.surface);
                    }
                    if i > 0 {
                        p.hline(rect.x_range(), rect.top(), t.border());
                    }
                    draw_row(p, rect, process, &columns, t);
                }
            });
    }
}

// 窄窗口优先保留进程标识、CPU 和内存。
fn columns(width: f32) -> Vec<(Column, f32, f32)> {
    use Column::*;
    let mut fields = vec![(Pid, 72.0)];
    if width >= 555.0 {
        fields.push((State, 90.0));
    }
    fields.extend([(Cpu, 70.0), (Memory, 91.0)]);
    if width >= 755.0 {
        fields.extend([(Disk, 100.0), (Network, 104.0)]);
    }
    let base: f32 = fields.iter().map(|(_, w)| w).sum();
    let mut start = (width - base).min(width * 0.36);
    let scale = (width - start) / base;
    let mut result = vec![(Name, 0.0, start)];
    for (column, w) in fields {
        let end = start + w * scale;
        result.push((column, start, end));
        start = end;
    }
    result
}

fn draw_row(
    p: &egui::Painter,
    rect: Rect,
    proc: &Process,
    columns: &[(Column, f32, f32)],
    t: Theme,
) {
    for &(field, start, end) in columns {
        let center = pos2(rect.left() + (start + end) * 0.5, rect.center().y);
        let value = match field {
            Column::Name => {
                let logo = rect.left_center() + vec2(30.0, 0.0);
                p.rect_filled(
                    Rect::from_center_size(logo, vec2(27.0, 27.0)),
                    7,
                    proc.color.gamma_multiply(0.13),
                );
                icon(p, logo, proc.glyph, 19.0, proc.color);
                let font = FontId::proportional(14.0);
                let mut job =
                    egui::text::LayoutJob::simple_singleline(proc.name.into(), font, t.fg);
                job.wrap = egui::text::TextWrapping::truncate_at_width((end - 63.0).max(1.0));
                let text = p.layout_job(job);
                let at = logo + vec2(23.0, -text.size().y * 0.5);
                p.galley(at, text, t.fg);
                continue;
            }
            Column::State => {
                let (label, color) = if proc.paused {
                    ("已挂起", t.amber)
                } else {
                    ("运行中", t.green)
                };
                p.circle_filled(center - vec2(24.0, 0.0), 3.0, color);
                p.text(
                    center + vec2(6.0, 0.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(13.0),
                    t.secondary,
                );
                continue;
            }
            Column::Pid => proc.pid.to_string(),
            Column::Cpu => format!("{:.1}%", proc.cpu),
            Column::Memory => format!("{} MB", proc.memory),
            Column::Disk => format!("{:.1} MB/s", proc.disk),
            Column::Network => format!("{:.1} Mbps", proc.network),
        };
        let foreground = if field == Column::Pid {
            t.muted
        } else {
            t.secondary
        };
        p.text(
            center,
            Align2::CENTER_CENTER,
            value,
            FontId::proportional(14.0),
            foreground,
        );
    }
}
