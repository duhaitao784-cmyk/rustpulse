mod controls;
mod list;
mod name;
mod toolbar;
mod tree;
mod usage;

use super::Page;
use crate::model::{Process, ProcessKey, ProcessState, process_group::Usage};
use crate::ui::{
    LiveView,
    components::{Resource, action, format_memory, icon, metric_cards, panel, row, search_box},
    theme::{Theme, strong},
};
use controls::ProcessControls;
pub use controls::Replay;
use egui::{Align2, FontId, Key, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use list::{Column, ProcessList};
pub(super) use name::process_icon;

#[derive(Default)]
pub struct ProcessPage {
    list: ProcessList,
    controls: ProcessControls,
    reset_scroll: bool,
}

impl ProcessPage {
    pub fn update(&mut self, data: Vec<Process>) {
        self.controls.update(&data);
        self.list.update(data);
    }

    pub fn blocks_shortcuts(&self) -> bool {
        self.controls.is_open()
    }

    pub(super) fn data(&self) -> &[Process] {
        &self.list.data
    }

    pub(super) fn open_owner(&mut self, key: ProcessKey, at: egui::Pos2, details: bool) {
        if let Some(process) = self.list.data.iter().find(|p| p.key == key) {
            self.controls.open(process, at, details);
        }
    }

    pub fn overlays(
        &mut self,
        ui: &Ui,
        t: Theme,
        live: &LiveView,
        visible: bool,
    ) -> Option<ProcessKey> {
        if let Some(ended) = self.controls.show(ui, t, live, visible) {
            let before = self.list.data.len();
            self.list.data.retain(|p| p.key != ended);
            if self.list.selected == Some(ended) {
                self.list.selected = None;
            }
            self.list.rebuild();
            return (self.list.data.len() != before).then_some(ended);
        }
        None
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        live: &mut LiveView,
        shortcuts: bool,
    ) -> Option<Resource> {
        let top = live.header(ui, Page::Processes, t);
        let field = if top.width() >= 400.0 {
            let width = (top.width() - if top.width() < 550.0 { 212.0 } else { 278.0 }).min(326.0);
            Rect::from_center_size(
                top.right_center() - vec2(width / 2.0, 0.0),
                vec2(width, 40.0),
            )
        } else {
            ui.add_space(10.0);
            row(ui, 36.0)
        };
        let shortcuts = shortcuts && !self.controls.is_open();
        let id = ui.make_persistent_id("search");
        let hint = if field.width() < 235.0 {
            "名称或 PID"
        } else {
            "搜索进程名称或 PID"
        };
        if search_box(ui, field, t, &mut self.list.query, id, hint, shortcuts) {
            self.list.search_changed();
            self.reset_scroll = true;
        } else if shortcuts && self.list.tree_mode && !ui.memory(|m| m.has_focus(id)) {
            self.branch_shortcuts(ui);
        }
        // 窗口较低时优先保证搜索框、表头和列表同时可见。
        let requested = if ui.available_height() >= 420.0 {
            ui.add_space(18.0);
            let card = metric_cards(ui, t, live, None);
            ui.add_space(12.0);
            card
        } else {
            ui.add_space(12.0);
            None
        };
        self.table(ui, t, live);
        requested
    }

    fn branch_shortcuts(&mut self, ui: &Ui) {
        let Some(row) = self.list.selected_row().filter(|row| row.children > 0) else {
            return;
        };
        let arrow = if row.expanded {
            Key::ArrowLeft
        } else {
            Key::ArrowRight
        };
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, arrow)) {
            self.list.toggle(self.list.data[row.index].key);
            ui.ctx().request_repaint();
        }
    }

    fn table(&mut self, ui: &mut Ui, t: Theme, live: &LiveView) {
        let height = (ui.available_height() - 2.0).max(192.0);
        let table = row(ui, height);
        let p = ui.painter();
        let top = table.top() + if table.height() < 300.0 { 44.0 } else { 51.0 };
        self.toolbar(
            ui,
            Rect::from_min_max(table.min, pos2(table.right(), top)),
            t,
            live,
        );
        let (sort, ascending) = self.list.order();
        panel(p, Rect::from_min_max(pos2(table.left(), top), table.max), t);
        let head = Rect::from_min_size(
            pos2(table.left() + 1.0, top + 1.0),
            vec2(table.width() - 2.0, 37.0),
        );
        crate::ui::components::table_head(p, head, t);

        let columns = columns(head.width(), self.list.tree_mode);
        for &(column, start, end) in &columns {
            let cell = Rect::from_min_max(
                pos2(head.left() + start, head.top()),
                pos2(head.left() + end, head.bottom()),
            );
            let click = action(ui, cell, ("sort", column));
            let click = if self.list.tree_mode {
                let mut tip = format!("{}\n仅对同级进程排序", column.tip());
                if self.list.grouped
                    && matches!(
                        column,
                        Column::Cpu | Column::Memory | Column::Read | Column::Write
                    )
                {
                    tip.push_str("，按整组占用比较\n* 仅汇总有读数的成员，— 表示整组暂无读数");
                    if column == Column::Memory {
                        tip.push_str("\n工作集相加可能重复计算共享内存");
                    }
                }
                click.on_hover_text(tip)
            } else {
                click.on_hover_text(column.tip())
            };
            let active = column == sort;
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
                    if ascending {
                        icons::ARROW_UP
                    } else {
                        icons::ARROW_DOWN
                    },
                    13.0,
                    fg,
                );
            }
            if click.clicked() {
                self.list.sort_by(column);
                self.reset_scroll = true;
                ui.ctx().request_repaint();
            }
        }
        let body = Rect::from_min_max(head.left_bottom(), table.max - vec2(1.0, 6.0));
        if self.list.visible.is_empty() {
            let (glyph, message) = if let Some(error) = live.error {
                (icons::WARNING_CIRCLE, error)
            } else if live.history.is_empty() {
                (icons::CLOCK, "正在读取本机进程…")
            } else {
                (icons::MAGNIFYING_GLASS, "没有匹配的进程")
            };
            icon(p, body.center() - vec2(0.0, 21.0), glyph, 30.0, t.muted);
            p.text(
                body.center() + vec2(0.0, 16.0),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(15.0),
                t.muted,
            );
            return;
        }
        self.rows(ui, t, body, &columns);
    }

    fn rows(&mut self, ui: &mut Ui, t: Theme, body: Rect, columns: &[(Column, f32, f32)]) {
        let mut viewport = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("process-rows")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let mut toggle = None;
        // 用完整的行填满视口，避免底部出现半截进程名称。
        let height = body.height() / (body.height() / 43.0).round().max(1.0);
        scroll.show_rows(
            &mut viewport,
            height,
            self.list.visible.len(),
            |ui, range| {
                for i in range {
                    let entry = self.list.visible[i];
                    let process = &self.list.data[entry.index];
                    let usage = &self.list.usage[entry.index];
                    let rect = row(ui, height);
                    let click = action(ui, rect, ("process", process.key));
                    let p = ui.painter();
                    if self.list.selected == Some(process.key) {
                        p.rect_filled(rect, 0, t.brand.gamma_multiply(0.10));
                        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, height)), 0, t.brand);
                    } else if click.hovered() || click.has_focus() {
                        p.rect_filled(rect, 0, t.surface);
                    }
                    if i > 0 {
                        p.hline(
                            rect.left() + 16.0..=rect.right() - 16.0,
                            rect.top(),
                            t.divider(),
                        );
                    }
                    let cell = Rect::from_min_size(rect.min, vec2(columns[0].2, rect.height()));
                    let arrow = name::draw(
                        ui,
                        cell,
                        process,
                        self.list.tree_mode.then_some(entry),
                        usage.members,
                        t,
                    );
                    draw_metrics(p, rect, process, usage, columns, t);
                    if arrow.as_ref().is_some_and(egui::Response::clicked) {
                        toggle = Some(process.key);
                    } else if click.secondary_clicked()
                        || click.double_clicked()
                        || arrow
                            .as_ref()
                            .is_some_and(egui::Response::secondary_clicked)
                    {
                        self.list.selected = Some(process.key);
                        self.controls.open(
                            process,
                            click
                                .interact_pointer_pos()
                                .or_else(|| ui.ctx().pointer_interact_pos())
                                .unwrap_or(rect.center()),
                            click.double_clicked(),
                        );
                        ui.ctx().request_repaint();
                    } else if click.clicked() {
                        self.list.selected = if self.list.selected == Some(process.key) {
                            None
                        } else {
                            Some(process.key)
                        };
                        ui.ctx().request_repaint();
                    }
                    if click.hovered()
                        && !self.controls.is_open()
                        && !arrow.is_some_and(|r| r.hovered())
                    {
                        let mut tip = format!("{}  ·  PID {}", process.name, process.key.pid);
                        if self.list.tree_mode
                            && entry.depth > 0
                            && let Some(pid) = process.parent_pid
                        {
                            tip.push_str(&format!(
                                "\n父进程 PID {pid}  ·  第 {} 层",
                                entry.depth + 1
                            ));
                        }
                        if usage.members > 1 {
                            tip.push_str(&group_tip(process, usage));
                        } else if process.cpu_percent.is_none() || process.memory_bytes.is_none() {
                            tip.push_str("\n刚启动或权限受限时，暂不可用的指标显示为 —");
                        }
                        click.on_hover_text(tip);
                    }
                }
            },
        );
        // 等虚拟列表绘制结束再换行索引，避免当前范围在点击折叠后越界。
        if let Some(key) = toggle {
            self.list.toggle(key);
            ui.ctx().request_repaint();
        }
    }
}

fn group_tip(process: &Process, usage: &Usage) -> String {
    let mut tip = format!(
        "\n整组共 {} 个进程，包含本进程和全部后代\n整组  读取 {}  ·  写入 {}\n本进程  CPU {}  ·  内存 {}\n本进程  读取 {}  ·  写入 {}",
        usage.members,
        usage.read.format(usage.members, format_rate),
        usage.write.format(usage.members, format_rate),
        format_cpu(process.cpu_percent),
        format_memory(process.memory_bytes),
        format_rate(process.read_bytes_sec),
        format_rate(process.write_bytes_sec),
    );
    let counts = [
        usage.cpu.known,
        usage.memory.known,
        usage.read.known,
        usage.write.known,
    ];
    if counts.iter().any(|&n| n < usage.members) {
        tip.push_str(&format!(
            "\n有读数的进程数  CPU {}  ·  内存 {}  ·  读取 {}  ·  写入 {}\n* 仅汇总有读数的成员，— 表示暂无读数",
            counts[0], counts[1], counts[2], counts[3],
        ));
    }
    tip.push_str("\n工作集相加可能重复计算共享内存");
    if process.key.started.is_some() {
        tip.push_str("\n右键可查看进程组历史，结束操作只针对本进程");
    }
    tip
}

// 窄窗口优先保留进程标识、CPU 和内存。
fn columns(width: f32, tree: bool) -> Vec<(Column, f32, f32)> {
    use Column::*;
    let mut fields = vec![(Pid, 72.0)];
    if width >= 555.0 {
        fields.push((State, 90.0));
    }
    fields.extend([(Cpu, 70.0), (Memory, 102.0)]);
    if width >= 755.0 {
        fields.extend([(Read, 101.0), (Write, 108.0)]);
    }
    let base: f32 = fields.iter().map(|(_, w)| w).sum();
    let mut start = (width - base).min(width * if tree { 0.40 } else { 0.36 });
    let scale = (width - start) / base;
    let mut result = vec![(Name, 0.0, start)];
    for (column, w) in fields {
        let end = start + w * scale;
        result.push((column, start, end));
        start = end;
    }
    result
}

fn draw_metrics(
    p: &egui::Painter,
    rect: Rect,
    proc: &Process,
    usage: &Usage,
    columns: &[(Column, f32, f32)],
    t: Theme,
) {
    for &(field, start, end) in columns {
        let center = pos2(rect.left() + (start + end) * 0.5, rect.center().y);
        let value = match field {
            Column::Name => continue,
            Column::State => {
                let (label, color) = state_label(proc.state, t);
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
            Column::Pid => proc.key.pid.to_string(),
            Column::Cpu => usage.cpu.format(usage.members, format_cpu),
            Column::Memory => usage.memory.format(usage.members, format_memory),
            Column::Read => usage.read.format(usage.members, format_rate),
            Column::Write => usage.write.format(usage.members, format_rate),
        };
        let foreground = if field == Column::Pid {
            t.muted
        } else if usage.members > 1 {
            t.fg
        } else {
            t.secondary
        };
        p.text(
            center,
            Align2::CENTER_CENTER,
            value,
            if field == Column::Pid {
                FontId::monospace(12.5)
            } else if usage.members > 1 {
                strong(14.0)
            } else {
                FontId::proportional(14.0)
            },
            foreground,
        );
    }
}

fn state_label(state: ProcessState, t: Theme) -> (&'static str, egui::Color32) {
    match state {
        ProcessState::Running => ("运行中", t.green),
        ProcessState::Sleeping => ("休眠中", t.blue),
        ProcessState::Suspended => ("已挂起", t.amber),
        ProcessState::Stopped => ("已停止", t.muted),
        ProcessState::Unknown => ("未知", t.muted),
    }
}

pub(super) fn format_cpu(cpu: Option<f32>) -> String {
    match cpu {
        Some(v) if v > 0.0 && v < 0.1 => "<0.1%".into(),
        Some(v) => format!("{v:.1}%"),
        None => "—".into(),
    }
}

pub(super) fn format_rate(rate: Option<f32>) -> String {
    match rate {
        Some(n) if n >= 1e9 => format!("{:.1} GB/s", n / 1e9),
        Some(n) if n >= 1e6 => format!("{:.1} MB/s", n / 1e6),
        Some(n) if n >= 1e3 => format!("{:.1} KB/s", n / 1e3),
        Some(n) => format!("{n:.0} B/s"),
        None => "—".into(),
    }
}
