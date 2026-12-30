mod controls;
mod list;

use super::Page;
use crate::model::{Process, ProcessState};
use crate::ui::{
    LiveView,
    components::{Resource, action, icon, metric_cards, panel, row},
    theme::{Theme, strong},
};
use controls::ProcessControls;
use egui::{Align2, FontId, Frame, Key, Rect, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use list::{Column, ProcessList};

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

    pub fn overlays(&mut self, ui: &Ui, t: Theme, live: &LiveView, visible: bool) {
        if let Some(ended) = self.controls.show(ui, t, live, visible) {
            self.list.data.retain(|p| p.key != ended);
            if self.list.selected == Some(ended) {
                self.list.selected = None;
            }
            self.list.rebuild();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        live: &mut LiveView,
        shortcuts: bool,
    ) -> Option<Resource> {
        let top = live.header(ui, Page::Processes.title(), t);
        let field = if top.width() >= 400.0 {
            let width = (top.width() - 218.0).min(290.0);
            Rect::from_center_size(
                top.right_center() - vec2(width / 2.0, 0.0),
                vec2(width, 38.0),
            )
        } else {
            ui.add_space(10.0);
            row(ui, 36.0)
        };
        let previous_query = self.list.query.clone();
        self.search(ui, field, t, shortcuts && !self.controls.is_open());
        if self.list.query != previous_query {
            self.list.rebuild();
            self.reset_scroll = true;
        }
        // 窗口较低时优先保证搜索框、表头和列表同时可见。
        let requested = if ui.available_height() >= 420.0 {
            ui.add_space(20.0);
            let card = metric_cards(ui, t, live, None);
            ui.add_space(20.0);
            card
        } else {
            ui.add_space(12.0);
            None
        };
        self.table(ui, t, live);
        requested
    }

    fn search(&mut self, ui: &mut Ui, rect: Rect, t: Theme, shortcuts: bool) {
        let id = ui.make_persistent_id("search");
        if shortcuts && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::F)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if shortcuts
            && !self.list.query.is_empty()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.list.query.clear();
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
            TextEdit::singleline(&mut self.list.query)
                .id(id)
                .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(0, 9)))
                .font(FontId::proportional(14.0))
                .text_color(t.fg)
                .min_size(edit.size())
                .desired_width(edit.width())
                .char_limit(128),
        );
        if self.list.query.is_empty() {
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
        if self.list.query.is_empty() && !focused && rect.width() > 250.0 {
            ui.painter().text(
                rect.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                "Ctrl+F",
                FontId::monospace(11.0),
                t.muted,
            );
        } else if !self.list.query.is_empty() {
            let clear =
                Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(28.0, 28.0));
            icon(ui.painter(), clear.center(), icons::X, 16.0, t.muted);
            if action(ui, clear, "clear")
                .on_hover_text("清空搜索")
                .clicked()
            {
                self.list.query.clear();
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    fn table(&mut self, ui: &mut Ui, t: Theme, live: &LiveView) {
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
            if self.list.query.trim().is_empty() {
                format!("{} 个进程", self.list.visible.len())
            } else {
                format!(
                    "{} / {} 个进程",
                    self.list.visible.len(),
                    self.list.data.len()
                )
            },
            FontId::proportional(13.0),
            t.muted,
        );
        let mut right = table.right() - 18.0;
        if let Some(sample) = live.history.back() {
            let time = p.text(
                pos2(right, top - 22.0),
                Align2::RIGHT_CENTER,
                format!("采样于 {}", sample.local_time),
                FontId::proportional(13.0),
                t.muted,
            );
            right = time.left() - 20.0;
        }
        if table.width() >= 505.0
            && let Some(key) = self.list.selected
            && self
                .list
                .visible
                .iter()
                .any(|&i| self.list.data[i].key == key)
        {
            p.text(
                pos2(right, top - 22.0),
                Align2::RIGHT_CENTER,
                format!("已选中 PID {}", key.pid),
                FontId::proportional(13.0),
                t.secondary,
            );
        } else if table.width() >= 620.0 {
            let hint = p.text(
                pos2(right, top - 22.0),
                Align2::RIGHT_CENTER,
                "右键操作  ·  双击查看详情",
                FontId::proportional(12.0),
                t.muted,
            );
            icon(
                p,
                hint.left_center() - vec2(12.0, 0.0),
                icons::MOUSE_RIGHT_CLICK,
                15.0,
                t.muted,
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
            let click = action(ui, cell, ("sort", column)).on_hover_text(column.tip());
            let active = column == self.list.sort;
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
                    if self.list.ascending {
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
        let mut viewport = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("process-rows")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_scroll) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(&mut viewport, 46.0, self.list.visible.len(), |ui, range| {
            for i in range {
                let process = &self.list.data[self.list.visible[i]];
                let rect = row(ui, 46.0);
                let click = action(ui, rect, ("process", process.key));
                if click.secondary_clicked() || click.double_clicked() {
                    self.list.selected = Some(process.key);
                    self.controls.open(
                        process,
                        click.interact_pointer_pos().unwrap_or(rect.center()),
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
                let p = ui.painter();
                if self.list.selected == Some(process.key) {
                    p.rect_filled(rect, 0, t.accent.gamma_multiply(0.12));
                } else if click.hovered() || click.has_focus() {
                    p.rect_filled(rect, 0, t.surface);
                }
                if i > 0 {
                    p.hline(rect.x_range(), rect.top(), t.border());
                }
                draw_row(p, rect, process, &columns, t);
                if click.hovered() && !self.controls.is_open() {
                    let mut tip = format!("{}  ·  PID {}", process.name, process.key.pid);
                    if process.cpu_percent.is_none() || process.memory_bytes.is_none() {
                        tip.push_str("\n刚启动或权限受限时，暂不可用的指标显示为 —");
                    }
                    click.on_hover_text(tip);
                }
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
    fields.extend([(Cpu, 70.0), (Memory, 102.0)]);
    if width >= 755.0 {
        fields.extend([(Read, 101.0), (Write, 108.0)]);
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
                let (glyph, color) = process_icon(&proc.name, t);
                let logo = rect.left_center() + vec2(30.0, 0.0);
                p.rect_filled(
                    Rect::from_center_size(logo, vec2(27.0, 27.0)),
                    7,
                    color.gamma_multiply(0.13),
                );
                icon(p, logo, glyph, 19.0, color);
                let font = FontId::proportional(14.0);
                let mut job =
                    egui::text::LayoutJob::simple_singleline(proc.name.clone(), font, t.fg);
                job.wrap = egui::text::TextWrapping::truncate_at_width((end - 63.0).max(1.0));
                let text = p.layout_job(job);
                let at = logo + vec2(23.0, -text.size().y * 0.5);
                p.galley(at, text, t.fg);
                continue;
            }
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
            Column::Cpu => format_cpu(proc.cpu_percent),
            Column::Memory => format_memory(proc.memory_bytes),
            Column::Read => format_rate(proc.read_bytes_sec),
            Column::Write => format_rate(proc.write_bytes_sec),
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

fn state_label(state: ProcessState, t: Theme) -> (&'static str, egui::Color32) {
    match state {
        ProcessState::Running => ("运行中", t.green),
        ProcessState::Sleeping => ("休眠中", t.blue),
        ProcessState::Suspended => ("已挂起", t.amber),
        ProcessState::Stopped => ("已停止", t.muted),
        ProcessState::Unknown => ("未知", t.muted),
    }
}

fn format_cpu(cpu: Option<f32>) -> String {
    match cpu {
        Some(v) if v > 0.0 && v < 0.1 => "<0.1%".into(),
        Some(v) => format!("{v:.1}%"),
        None => "—".into(),
    }
}

fn format_memory(memory: Option<u64>) -> String {
    let Some(bytes) = memory else {
        return "—".into();
    };
    let mib = bytes as f64 / 1_048_576.0;
    if mib >= 1024.0 {
        format!("{:.2} GiB", mib / 1024.0)
    } else {
        format!("{mib:.1} MiB")
    }
}

fn format_rate(rate: Option<f32>) -> String {
    match rate {
        Some(n) if n >= 1e9 => format!("{:.1} GB/s", n / 1e9),
        Some(n) if n >= 1e6 => format!("{:.1} MB/s", n / 1e6),
        Some(n) if n >= 1e3 => format!("{:.1} KB/s", n / 1e3),
        Some(n) => format!("{n:.0} B/s"),
        None => "—".into(),
    }
}

fn process_icon(name: &str, t: Theme) -> (&'static str, egui::Color32) {
    match name.to_ascii_lowercase().as_str() {
        "rustpulse.exe" | "rustpulse" => (icons::PULSE, t.accent),
        "chrome.exe" => (icons::GOOGLE_CHROME_LOGO, t.amber),
        "msedge.exe" | "msedgewebview2.exe" | "firefox.exe" => (icons::GLOBE, t.blue),
        "code.exe" | "codex.exe" | "rustc.exe" | "cargo.exe" => (icons::CODE, t.purple),
        "wechat.exe" | "weixin.exe" => (icons::WECHAT_LOGO, t.green),
        "explorer.exe" => (icons::FOLDER_OPEN, t.amber),
        "windowsterminal.exe" | "cmd.exe" | "pwsh.exe" | "powershell.exe" | "conhost.exe" => {
            (icons::TERMINAL_WINDOW, t.green)
        }
        "onedrive.exe" => (icons::CLOUD, t.blue),
        "system" | "dwm.exe" | "winlogon.exe" | "csrss.exe" => (icons::WINDOWS_LOGO, t.blue),
        "svchost.exe" | "services.exe" | "runtimebroker.exe" => (icons::GEAR_SIX, t.secondary),
        "msmpeng.exe" | "securityhealthservice.exe" => (icons::SHIELD_CHECK, t.green),
        "notepad.exe" => (icons::NOTEPAD, t.purple),
        _ => (icons::APP_WINDOW, t.blue),
    }
}
