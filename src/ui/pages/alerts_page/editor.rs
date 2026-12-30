use super::{AlertsPage, Rules, Theme};
use crate::ui::{
    components::{action, icon, row},
    theme::strong,
};
use egui::{
    Align2, Context, FontId, Frame, Modal, Rect, ScrollArea, Stroke, StrokeKind, TextEdit, Ui,
    pos2, vec2,
};
use egui_phosphor::regular as icons;

pub(super) struct Editor {
    rules: Rules,
    cpu: String,
    memory: String,
    seconds: String,
}

impl AlertsPage {
    /// 在按下应用按钮前使用独立草稿，取消、Esc 和点击遮罩都不改变正在运行的检测器。
    pub fn settings(&mut self, ctx: &Context, t: Theme) -> Option<(Rules, bool)> {
        let editor = self.editor.as_mut()?;
        let bounds = ctx.content_rect();
        let dialog = Modal::new(egui::Id::unique("alert-settings"))
            .frame(
                Frame::popup(&ctx.global_style())
                    .inner_margin(21)
                    .corner_radius(15)
                    .fill(t.panel)
                    .stroke(t.border()),
            )
            .show(ctx, |ui| {
                ui.set_width((bounds.width() - 76.0).min(545.0));
                ui.spacing_mut().item_spacing.y = 0.0;
                let head = row(ui, 31.0);
                icon(
                    ui.painter(),
                    head.left_center() + vec2(12.0, 0.0),
                    icons::SLIDERS_HORIZONTAL,
                    23.0,
                    t.accent,
                );
                ui.painter().text(
                    head.left_center() + vec2(35.0, 0.0),
                    Align2::LEFT_CENTER,
                    "设置提醒规则",
                    strong(20.0),
                    t.fg,
                );
                let restore =
                    Rect::from_center_size(head.right_center() - vec2(43.0, 0.0), vec2(86.0, 28.0));
                if button(ui, t, restore, "恢复默认", false) {
                    *editor = Editor::new(Rules::default());
                    ctx.request_repaint();
                }
                ui.add_space(9.0);
                ScrollArea::vertical()
                    .id_salt("alert-settings-content")
                    .max_height((bounds.height() - 175.0).max(155.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| editor.fields(ui, t));
                let settings = editor.values();
                let hint = row(ui, 37.0);
                let (message, color) = match settings {
                    Err(error) => (error, t.danger),
                    Ok(rules) if !rules.cpu_enabled && !rules.memory_enabled => {
                        ("两项检测均已关闭，应用后将停止新提醒。", t.amber)
                    }
                    _ => (
                        "任一指标达到阈值并持续指定时间后提醒，恢复前不重复提示。",
                        t.muted,
                    ),
                };
                ui.painter().text(
                    hint.left_center(),
                    Align2::LEFT_CENTER,
                    message,
                    FontId::proportional(13.0),
                    color,
                );
                ui.add_space(6.0);
                let footer = row(ui, 36.0);
                let right = footer.right_center();
                let cancel = Rect::from_center_size(right - vec2(287.0, 0.0), vec2(76.0, 36.0));
                if button(ui, t, cancel, "取消", false) {
                    return Some(None);
                }
                let session = Rect::from_center_size(right - vec2(185.0, 0.0), vec2(108.0, 36.0));
                let save = Rect::from_center_size(right - vec2(60.0, 0.0), vec2(120.0, 36.0));
                let (once, remember) = ui
                    .add_enabled_ui(settings.is_ok(), |ui| {
                        (
                            button(ui, t, session, "仅本次应用", false),
                            button(ui, t, save, "保存并应用", true),
                        )
                    })
                    .inner;
                if let Ok(rules) = settings
                    && (once || remember)
                {
                    return Some(Some((rules, remember)));
                }
                None
            });
        if dialog.should_close() {
            self.editor = None;
        } else if let Some(choice) = dialog.inner {
            self.editor = None;
            ctx.request_repaint();
            return choice;
        }
        None
    }
}

impl Editor {
    pub(super) fn new(rules: Rules) -> Self {
        Self {
            cpu: rules.cpu_percent.to_string(),
            memory: rules.memory_mib.to_string(),
            seconds: rules.seconds.to_string(),
            rules,
        }
    }

    fn values(&self) -> Result<Rules, &'static str> {
        let mut rules = self.rules;
        if rules.cpu_enabled {
            rules.cpu_percent = self
                .cpu
                .parse()
                .ok()
                .filter(|n| Rules::CPU_RANGE.contains(n))
                .ok_or("CPU 阈值请输入 1 至 100 的整数。")?;
        }
        if rules.memory_enabled {
            rules.memory_mib = self
                .memory
                .parse()
                .ok()
                .filter(|n| Rules::MEMORY_RANGE.contains(n))
                .ok_or("内存阈值请输入 1 至 1048576 MiB 的整数。")?;
        }
        if rules.cpu_enabled || rules.memory_enabled {
            rules.seconds = self
                .seconds
                .parse()
                .ok()
                .filter(|n| Rules::SECONDS_RANGE.contains(n))
                .ok_or("持续时间请输入 3 至 600 秒的整数。")?;
        }
        Ok(rules)
    }

    fn fields(&mut self, ui: &mut Ui, t: Theme) {
        let compact = ui.ctx().content_rect().height() < 450.0;
        let mut cpu = self.rules.cpu_enabled;
        let mut memory = self.rules.memory_enabled;
        for (label, unit, input, toggle, choices) in [
            (
                "CPU 占用",
                "%",
                &mut self.cpu,
                Some(&mut cpu),
                [("25%", "25"), ("50%", "50"), ("80%", "80")],
            ),
            (
                "内存占用",
                "MiB",
                &mut self.memory,
                Some(&mut memory),
                [("512 MiB", "512"), ("1 GiB", "1024"), ("2 GiB", "2048")],
            ),
            (
                "持续时间",
                "秒",
                &mut self.seconds,
                None,
                [("5 秒", "5"), ("15 秒", "15"), ("30 秒", "30")],
            ),
        ] {
            let rect = row(ui, if compact { 46.0 } else { 68.0 });
            let y = rect.center().y;
            let p = ui.painter();
            p.hline(rect.x_range(), rect.bottom(), t.border());
            let left = rect.left_center() + vec2(21.0, 0.0);
            let enabled = match toggle {
                Some(value) => {
                    switch(ui, t, left, label, value);
                    *value
                }
                None => {
                    icon(p, left, icons::TIMER, 22.0, t.secondary);
                    true
                }
            };
            let fg = if enabled { t.fg } else { t.muted };
            p.text(
                left + vec2(31.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                strong(15.0),
                fg,
            );
            let field =
                Rect::from_center_size(rect.right_center() - vec2(56.0, 0.0), vec2(112.0, 36.0));
            let width = ((field.left() - rect.left() - 141.0) / 3.0).min(74.0);
            for (i, (caption, preset)) in choices.into_iter().enumerate() {
                let x = field.left() - 12.0 - width * (2.5 - i as f32);
                let area = Rect::from_center_size(pos2(x, y), vec2(width - 4.0, 30.0));
                let chosen = enabled && input == preset;
                let response = enabled.then(|| action(ui, area, ("alert-preset", label, i)));
                let hover = response
                    .as_ref()
                    .is_some_and(|r| r.hovered() || r.has_focus());
                if chosen || hover {
                    p.rect_filled(
                        area,
                        7,
                        if chosen {
                            t.accent.gamma_multiply(0.12)
                        } else {
                            t.surface
                        },
                    );
                }
                let color = if chosen {
                    t.accent
                } else if enabled {
                    t.secondary
                } else {
                    t.muted
                };
                p.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    caption,
                    strong(12.5),
                    color,
                );
                if response.is_some_and(|r| r.clicked()) {
                    *input = preset.to_owned();
                    ui.ctx().request_repaint();
                }
            }
            let id = ui.make_persistent_id(("alert-setting", label));
            let border = if ui.memory(|m| m.has_focus(id)) {
                Stroke::new(1.0, t.accent)
            } else {
                t.border()
            };
            p.rect(field, 8, t.bg, border, StrokeKind::Inside);
            p.text(
                field.right_center() - vec2(10.0, 0.0),
                Align2::RIGHT_CENTER,
                unit,
                FontId::proportional(13.0),
                t.muted,
            );
            let edit = Rect::from_min_max(field.min + vec2(9.0, 0.0), field.max - vec2(36.0, 0.0));
            if enabled {
                ui.place(
                    edit,
                    TextEdit::singleline(input)
                        .id(id)
                        .font(FontId::proportional(15.0))
                        .text_color(fg)
                        .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(0, 8)))
                        .min_size(edit.size())
                        .desired_width(edit.width())
                        .char_limit(10),
                );
            } else {
                ui.painter().text(
                    edit.left_center(),
                    Align2::LEFT_CENTER,
                    input.as_str(),
                    FontId::proportional(15.0),
                    fg,
                );
            }
        }
        self.rules.cpu_enabled = cpu;
        self.rules.memory_enabled = memory;
        let rect = row(ui, if compact { 44.0 } else { 63.0 });
        let left = rect.left_center() + vec2(21.0, 0.0);
        switch(ui, t, left, "后台通知", &mut self.rules.desktop);
        ui.painter().text(
            left + vec2(31.0, 0.0),
            Align2::LEFT_CENTER,
            "后台通知",
            strong(15.0),
            t.fg,
        );
        ui.painter().text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            "窗口在后台时发送系统通知",
            FontId::proportional(13.0),
            t.secondary,
        );
    }
}

fn switch(ui: &Ui, t: Theme, center: egui::Pos2, title: &str, on: &mut bool) {
    let rect = Rect::from_center_size(center, vec2(38.0, 22.0));
    let target = Rect::from_min_max(rect.min - vec2(1.0, 7.0), rect.max + vec2(82.0, 7.0));
    let click = action(ui, target, ("toggle-alert", title));
    if click.clicked() {
        *on = !*on;
        ui.ctx().request_repaint();
    }
    let base = if *on {
        t.accent
    } else {
        t.muted.gamma_multiply(0.52)
    };
    ui.painter().rect_filled(rect, 11, base);
    ui.painter().circle_filled(
        center + vec2(if *on { 8.0 } else { -8.0 }, 0.0),
        8.0,
        egui::Color32::WHITE,
    );
    if click.hovered() || click.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.0),
            14,
            Stroke::new(1.0, base),
            StrokeKind::Outside,
        );
    }
}

fn button(ui: &Ui, t: Theme, rect: Rect, label: &str, primary: bool) -> bool {
    let click = action(ui, rect, ("rules-button", label));
    let bg = if primary {
        t.accent
    } else if click.hovered() || click.has_focus() {
        t.line
    } else {
        t.surface
    };
    ui.painter().rect_filled(rect, 8, bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        strong(14.0),
        if primary { t.bg } else { t.fg },
    );
    click.clicked()
}
