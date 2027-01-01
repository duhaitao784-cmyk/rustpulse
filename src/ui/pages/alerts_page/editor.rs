mod applications;
use super::{AlertsPage, Rules, Theme};
use crate::model::alerts::{AppRules, Limits, Scope};
use crate::ui::{
    components::{action, icon, modal, row, segment},
    theme::{serif, strong},
};
use applications::Form;
use egui::{
    Align2, Context, FontId, Frame, Rect, ScrollArea, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use egui_phosphor::regular as icons;
use std::sync::Arc;

pub(super) struct Editor {
    scope: Scope,
    single: Draft,
    group: Draft,
    desktop: bool,
    apps: Arc<AppRules>,
    snoozes: Arc<crate::model::alerts::quiet::Snoozes>,
    managing: bool,
    muted_only: bool,
    removing: Option<usize>,
    form: Option<Form>,
    alternate: Option<Form>,
}

enum Choice {
    Cancel,
    Apply(bool),
}

struct Draft {
    limits: Limits,
    cpu: String,
    memory: String,
    seconds: String,
}

impl AlertsPage {
    /// 在按下应用按钮前使用独立草稿，取消、Esc 和点击遮罩都不改变正在运行的检测器。
    pub fn settings(&mut self, ctx: &Context, t: Theme) -> Option<(Rules, bool)> {
        let editor = self.editor.as_mut()?;
        let bounds = ctx.content_rect();
        let compact = bounds.height() < 490.0;
        let margin = if compact { 14 } else { 21 };
        let dialog = modal(ctx, t, "alert-settings", margin).show(ctx, |ui| {
            ui.set_width((bounds.width() - 76.0).min(545.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            if editor.form.is_some() {
                return editor.edit_app(ui, t, compact, &self.report);
            }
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
                serif(20.0),
                t.fg,
            );
            let restore =
                Rect::from_center_size(head.right_center() - vec2(43.0, 0.0), vec2(86.0, 28.0));
            if editor.managing {
                if button(ui, t, restore, "添加规则", true).clicked() {
                    editor.start_app(String::new(), editor.scope, false);
                    ctx.request_repaint();
                }
            } else if button(ui, t, restore, "恢复默认", false)
                .on_hover_text("重置两套全局规则和后台通知，保留应用规则与静音名单。")
                .clicked()
            {
                let defaults = Rules::default();
                editor.single = Draft::new(defaults.single);
                editor.group = Draft::new(defaults.group);
                editor.desktop = defaults.desktop;
                ctx.request_repaint();
            }
            ui.add_space(if compact { 5.0 } else { 11.0 });
            editor.tabs(ui, t);
            ui.add_space(4.0);
            let height = bounds.height() - if compact { 182.0 } else { 218.0 };
            if editor.managing {
                editor.list(ui, t, compact, height);
            } else {
                ScrollArea::vertical()
                    .id_salt("alert-settings-content")
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| editor.fields(ui, t, compact));
            }
            let settings = editor.values();
            let hint = row(ui, if compact { 28.0 } else { 37.0 });
            let hidden;
            let (message, color) = match &settings {
                Err((scope, error)) if editor.managing || *scope != editor.scope => {
                    hidden = format!("请检查「{}」设置。{error}", scope.label());
                    (hidden.as_str(), t.danger)
                }
                Err((_, error)) => (*error, t.danger),
                Ok(_) if editor.managing => (
                    "专属规则优先，停用或删除后沿用全局规则。应用后生效。",
                    t.muted,
                ),
                Ok(rules) if !rules.enabled() => {
                    ("所有检测均已关闭，应用后将停止新提醒。", t.amber)
                }
                Ok(rules)
                    if !rules.limits(editor.scope).enabled()
                        && rules.scope_enabled(editor.scope) =>
                {
                    (
                        "此范围的全局检测已关闭，已启用的应用专属规则仍会检测。",
                        t.muted,
                    )
                }
                Ok(rules) if !rules.limits(editor.scope).enabled() => (
                    "开启 CPU 或内存检测后，即可设置对应阈值和持续时间。",
                    t.muted,
                ),
                Ok(_) if editor.scope == Scope::Group => {
                    ("按组累加内存工作集，共享内存可能重复计入。", t.muted)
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
            ui.add_space(if compact { 4.0 } else { 6.0 });
            let footer = row(ui, 36.0);
            apply_buttons(ui, t, footer, settings.is_ok())
        });
        if dialog.should_close() || matches!(dialog.inner, Some(Choice::Cancel)) {
            if editor.form.as_mut().is_some_and(Form::cancel_cooldown) {
                ctx.request_repaint();
                return None;
            }
            if editor.form.as_ref().is_some_and(|f| !f.quick) {
                editor.form = None;
            } else {
                self.editor = None;
            }
            ctx.request_repaint();
        } else if let Some(Choice::Apply(save)) = dialog.inner {
            let rules = editor.values().ok()?;
            self.scope = if rules.scope_enabled(Scope::Group)
                && (editor.scope == Scope::Group || !rules.scope_enabled(Scope::Single))
            {
                Scope::Group
            } else {
                Scope::Single
            };
            self.editor = None;
            ctx.request_repaint();
            return Some((rules, save));
        }
        None
    }
}

impl Editor {
    pub(super) fn new(rules: Rules, scope: Scope) -> Self {
        Self {
            scope,
            single: Draft::new(rules.single),
            group: Draft::new(rules.group),
            desktop: rules.desktop,
            apps: rules.apps,
            snoozes: rules.snoozes,
            managing: false,
            muted_only: false,
            removing: None,
            form: None,
            alternate: None,
        }
    }

    fn values(&self) -> Result<Rules, (Scope, &'static str)> {
        Ok(Rules {
            single: self.single.values().map_err(|e| (Scope::Single, e))?,
            group: self.group.values().map_err(|e| (Scope::Group, e))?,
            desktop: self.desktop,
            apps: self.apps.clone(),
            snoozes: self.snoozes.clone(),
        })
    }

    fn tabs(&mut self, ui: &mut Ui, t: Theme) {
        let bar = row(ui, 34.0);
        let rail = Rect::from_min_size(bar.min, vec2(246.0, bar.height()));
        ui.painter().rect_filled(rail, 9, t.rail);
        for (i, scope) in [Scope::Single, Scope::Group].into_iter().enumerate() {
            let area = Rect::from_min_size(
                rail.min + vec2(3.0 + i as f32 * 78.0, 3.0),
                vec2(78.0, 28.0),
            );
            let selected = (!self.managing && scope == self.scope).then_some(t.accent);
            if segment(ui, t, area, ("alert-scope", scope), scope.label(), selected).clicked() {
                self.scope = scope;
                self.managing = false;
                self.removing = None;
                ui.ctx().request_repaint();
            }
        }
        let apps = Rect::from_min_size(rail.min + vec2(159.0, 3.0), vec2(84.0, 28.0));
        if segment(
            ui,
            t,
            apps,
            "app-rules",
            "应用规则",
            self.managing.then_some(t.accent),
        )
        .clicked()
        {
            self.managing = true;
            ui.ctx().request_repaint();
        }
        if self.managing {
            self.filter(ui, t, bar);
            return;
        }
        let hint = match self.scope {
            Scope::Single => "全局 · 每个进程独立检测",
            Scope::Group => "全局 · 主进程及全部后代",
        };
        ui.painter().text(
            bar.right_center(),
            Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(13.0),
            t.secondary,
        );
    }

    fn fields(&mut self, ui: &mut Ui, t: Theme, compact: bool) {
        let draft = match self.scope {
            Scope::Single => &mut self.single,
            Scope::Group => &mut self.group,
        };
        draft.fields(ui, t, compact, self.scope);
        let rect = row(ui, if compact { 40.0 } else { 63.0 });
        let left = rect.left_center() + vec2(21.0, 0.0);
        switch(ui, t, left, "后台通知", &mut self.desktop);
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
            "单进程和进程组共用此开关",
            FontId::proportional(13.0),
            t.secondary,
        );
    }
}

impl Draft {
    fn new(limits: Limits) -> Self {
        Self {
            cpu: limits.cpu_percent.to_string(),
            memory: limits.memory_mib.to_string(),
            seconds: limits.seconds.to_string(),
            limits,
        }
    }

    fn values(&self) -> Result<Limits, &'static str> {
        let mut limits = self.limits;
        if limits.cpu_enabled {
            limits.cpu_percent = self
                .cpu
                .parse()
                .ok()
                .filter(|n| Limits::CPU_RANGE.contains(n))
                .ok_or("CPU 阈值请输入 1 至 100 的整数。")?;
        }
        if limits.memory_enabled {
            limits.memory_mib = self
                .memory
                .parse()
                .ok()
                .filter(|n| Limits::MEMORY_RANGE.contains(n))
                .ok_or("内存阈值请输入 1 至 1048576 MiB 的整数。")?;
        }
        if limits.enabled() {
            limits.seconds = self
                .seconds
                .parse()
                .ok()
                .filter(|n| Limits::SECONDS_RANGE.contains(n))
                .ok_or("持续时间请输入 3 至 600 秒的整数。")?;
        }
        Ok(limits)
    }

    fn fields(&mut self, ui: &mut Ui, t: Theme, compact: bool, scope: Scope) {
        let timing = self.limits.enabled();
        let memory_presets = match scope {
            Scope::Single => [("512 MiB", "512"), ("1 GiB", "1024"), ("2 GiB", "2048")],
            Scope::Group => [("1 GiB", "1024"), ("2 GiB", "2048"), ("4 GiB", "4096")],
        };
        for (label, unit, input, toggle, choices) in [
            (
                "CPU 占用",
                "%",
                &mut self.cpu,
                Some(&mut self.limits.cpu_enabled),
                [("25%", "25"), ("50%", "50"), ("80%", "80")],
            ),
            (
                "内存占用",
                "MiB",
                &mut self.memory,
                Some(&mut self.limits.memory_enabled),
                memory_presets,
            ),
            (
                "持续时间",
                "秒",
                &mut self.seconds,
                None,
                [("5 秒", "5"), ("15 秒", "15"), ("30 秒", "30")],
            ),
        ] {
            let rect = row(ui, if compact { 44.0 } else { 68.0 });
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
                    timing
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
            let id = ui.make_persistent_id(("alert-setting", scope, label));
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

fn apply_buttons(ui: &mut Ui, t: Theme, footer: Rect, enabled: bool) -> Option<Choice> {
    let right = footer.right_center();
    let cancel = Rect::from_center_size(right - vec2(287.0, 0.0), vec2(76.0, 36.0));
    if button(ui, t, cancel, "取消", false).clicked() {
        return Some(Choice::Cancel);
    }
    let session = Rect::from_center_size(right - vec2(185.0, 0.0), vec2(108.0, 36.0));
    let save = Rect::from_center_size(right - vec2(60.0, 0.0), vec2(120.0, 36.0));
    let (once, remember) = ui
        .add_enabled_ui(enabled, |ui| {
            (
                button(ui, t, session, "仅本次应用", false).clicked(),
                button(ui, t, save, "保存并应用", true)
                    .on_hover_text(r"保存到程序目录下的 data\alerts.ini，重启后继续使用。")
                    .clicked(),
            )
        })
        .inner;
    (enabled && (once || remember)).then_some(Choice::Apply(remember))
}

pub(super) fn button(ui: &Ui, t: Theme, rect: Rect, label: &str, primary: bool) -> egui::Response {
    let click = action(ui, rect, ("rules-button", label));
    let bg = if !ui.is_enabled() {
        t.rail
    } else if primary {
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
        if !ui.is_enabled() {
            t.muted
        } else if primary {
            t.bg
        } else {
            t.fg
        },
    );
    click
}

#[test]
fn invalid_hidden_fields_block_both_scopes_until_fixed_or_disabled() {
    let mut editor = Editor::new(Rules::default(), Scope::Group);
    editor.group.limits.memory_enabled = true;
    editor.group.memory = "0".into();
    editor.scope = Scope::Single;
    editor.single.cpu = "80".into();
    assert_eq!(editor.values().unwrap_err().0, Scope::Group);
    editor.group.memory = "1024".into();
    editor.group.seconds = "5".into();
    editor.scope = Scope::Group;
    editor.single.seconds = "601".into();
    assert_eq!(editor.values().unwrap_err().0, Scope::Single);
    editor.single.seconds = "30".into();
    editor.group.cpu = "101".into();
    let rules = editor.values().unwrap();
    assert_eq!((rules.single.cpu_percent, rules.single.seconds), (80, 30));
    assert_eq!((rules.group.memory_mib, rules.group.seconds), (1024, 5));
    assert_eq!(rules.group.cpu_percent, Rules::default().group.cpu_percent);
}
