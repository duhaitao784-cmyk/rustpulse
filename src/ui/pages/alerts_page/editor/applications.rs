//! 应用规则和全局设置共用一份未应用的草稿。回到列表可继续修改其他条目。
mod cooldown;
mod list;
use super::*;
use crate::model::alerts::{AppRule, Metric, Report};
use cooldown::Cooldown;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Policy {
    Custom,
    Mute,
    Cooldown,
}

pub(super) struct Form {
    index: Option<usize>,
    pub(super) quick: bool,
    scope: Scope,
    name: String,
    enabled: bool,
    policy: Policy,
    cooldown: Option<Cooldown>,
    muted: bool,
    cooldown_minutes: u16,
    single: Draft,
    group: Draft,
}

impl AlertsPage {
    pub fn edit_application(&mut self, name: String, scope: Scope) {
        let mut editor = Editor::new(self.report.rules.clone(), scope);
        editor.managing = true;
        editor.start_app(name, scope, true);
        self.editor = Some(editor);
    }
}

impl Editor {
    pub(super) fn start_app(&mut self, name: String, scope: Scope, quick: bool) {
        self.removing = None;
        self.alternate = None;
        let index = self.apps.index(&name, scope);
        let old = index.map(|i| &self.apps.entries()[i]);
        let draft = |global: &Draft| {
            let limits = old.and_then(|a| a.limits);
            let mut limits = limits.unwrap_or_else(|| global.values().unwrap_or(global.limits));
            if !limits.enabled() {
                limits.cpu_enabled = true;
                limits.memory_enabled = true;
            }
            Draft::new(limits)
        };
        self.form = Some(Form {
            index,
            quick,
            scope,
            name: old.map_or(name, |a| a.name.clone()),
            enabled: old.is_none_or(|a| a.enabled),
            policy: match old {
                Some(app) if app.limits.is_none() && app.muted => Policy::Mute,
                Some(app) if app.limits.is_none() => Policy::Cooldown,
                _ => Policy::Custom,
            },
            cooldown: None,
            muted: old.is_some_and(|a| a.muted),
            cooldown_minutes: old.map_or(0, |a| a.cooldown_minutes),
            single: draft(&self.single),
            group: draft(&self.group),
        });
    }

    pub(super) fn edit_app(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        compact: bool,
        report: &Report,
    ) -> Option<Choice> {
        let global = self.values();
        let form = self.form.as_mut()?;
        if form.cooldown.is_some() {
            form.edit_cooldown(ui, t, compact, report);
            return None;
        }
        let head = row(ui, if compact { 28.0 } else { 34.0 });
        icon(
            ui.painter(),
            head.left_center() + vec2(11.0, 0.0),
            icons::BELL,
            22.0,
            t.accent,
        );
        ui.painter().text(
            head.left_center() + vec2(33.0, 0.0),
            Align2::LEFT_CENTER,
            if form.index.is_some() {
                "编辑应用规则"
            } else {
                "添加应用规则"
            },
            serif(20.0),
            t.fg,
        );
        form.cooldown_button(ui, t, head);
        let on = head.right_center() - vec2(84.0, 0.0);
        switch(ui, t, on, "app-enabled", &mut form.enabled);
        ui.painter().text(
            on + vec2(30.0, 0.0),
            Align2::LEFT_CENTER,
            if form.enabled {
                "已启用"
            } else {
                "已停用"
            },
            strong(14.0),
            if form.enabled { t.green } else { t.muted },
        );
        ui.add_space(if compact { 4.0 } else { 10.0 });
        let old_scope = form.scope;
        form.identity(ui, t, compact);
        // 快捷入口按范围分别调出同一应用的草稿，只提交当前选中的那条。
        if form.quick && old_scope != form.scope {
            let (name, scope) = (form.name.trim().to_string(), form.scope);
            form.scope = old_scope;
            if let Some(other) = &mut self.alternate
                && other.name.trim().to_lowercase() == name.to_lowercase()
            {
                std::mem::swap(form, other);
            } else {
                let previous = self.form.take();
                self.start_app(name, scope, true);
                self.alternate = previous;
            }
            ui.ctx().request_discard("切换应用规则范围");
            return None;
        }
        let form = self.form.as_mut()?;
        form.fields(ui, t, compact, global.as_ref().ok());
        let values = global
            .map_err(|_| "请先返回并检查全局阈值。")
            .and_then(|rules| form.entry(&rules.apps));
        let (message, color) = match &values {
            Err(error) => (*error, t.danger),
            Ok(_) if !form.enabled => ("此规则已停用，应用后将继续使用全局规则。", t.amber),
            Ok(entry) if entry.muted => (
                "静音时仍保留记录和快照，不弹出通知，不增加未读数。",
                t.muted,
            ),
            Ok(entry) if entry.cooldown_minutes > 0 => (
                "同名应用共用冷却时间，CPU 和内存分别计时。冷却期间仍保留记录。",
                t.muted,
            ),
            Ok(_) if form.scope == Scope::Group => {
                ("按主进程名称匹配，对每个匹配的组单独计时。", t.muted)
            }
            _ => ("匹配所有同名进程，忽略大小写。每个实例独立计时。", t.muted),
        };
        let hint = row(ui, if compact { 28.0 } else { 37.0 });
        ui.painter().text(
            hint.left_center(),
            Align2::LEFT_CENTER,
            message,
            FontId::proportional(13.0),
            color,
        );
        ui.add_space(if compact { 3.0 } else { 5.0 });
        let footer = row(ui, 36.0);
        let stage =
            Rect::from_center_size(footer.left_center() + vec2(49.0, 0.0), vec2(98.0, 36.0));
        let staged = ui
            .add_enabled_ui(values.is_ok(), |ui| {
                button(
                    ui,
                    t,
                    stage,
                    if form.index.is_some() {
                        "更新列表"
                    } else {
                        "加入列表"
                    },
                    false,
                )
                .on_hover_text("暂存这条规则并返回列表，可继续添加。点击应用后生效。")
                .clicked()
            })
            .inner;
        let choice = apply_buttons(ui, t, footer, values.is_ok());
        // 只在确认时复制列表和重建索引，输入期间只校验当前条目。
        if staged || matches!(choice, Some(Choice::Apply(_))) {
            let mut entries = self.apps.entries().to_vec();
            let entry = values.ok()?;
            if let Some(i) = form.index {
                entries[i] = entry;
            } else {
                entries.push(entry);
            }
            self.apps = AppRules::new(entries)?.into();
            self.scope = form.scope;
            self.form = None;
            self.alternate = None;
            self.muted_only = false;
            ui.ctx().request_repaint();
        }
        choice
    }
}

impl Form {
    fn entry(&self, apps: &AppRules) -> Result<AppRule, &'static str> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("请输入完整进程名，例如 chrome.exe。");
        }
        if !AppRule::valid_name(name) {
            return Err("请填写进程名称，不能包含路径、通配符或无效字符。");
        }
        if apps
            .index(name, self.scope)
            .is_some_and(|i| Some(i) != self.index)
        {
            return Err("该进程名在此范围已有规则，请编辑已有条目。");
        }
        let limits = if self.policy != Policy::Custom {
            None
        } else {
            let limits = match self.scope {
                Scope::Single => self.single.values()?,
                Scope::Group => self.group.values()?,
            };
            if !limits.enabled() {
                return Err("请启用 CPU 或内存检测，或选择「仅静音」。");
            }
            Some(limits)
        };
        Ok(AppRule {
            name: name.to_owned(),
            scope: self.scope,
            enabled: self.enabled,
            limits,
            muted: self.policy == Policy::Mute || (self.policy == Policy::Custom && self.muted),
            cooldown_minutes: self.cooldown_minutes,
        })
    }

    fn identity(&mut self, ui: &mut Ui, t: Theme, compact: bool) {
        let bar = row(ui, if compact { 40.0 } else { 52.0 });
        let tabs = Rect::from_center_size(bar.right_center() - vec2(81.0, 0.0), vec2(162.0, 34.0));
        ui.painter().rect_filled(tabs, 9, t.rail);
        for (i, scope) in [Scope::Single, Scope::Group].into_iter().enumerate() {
            let rect = Rect::from_min_size(
                tabs.min + vec2(3.0 + i as f32 * 78.0, 3.0),
                vec2(78.0, 28.0),
            );
            if segment(
                ui,
                t,
                rect,
                ("app-scope", scope),
                scope.label(),
                (self.scope == scope).then_some(t.accent),
            )
            .on_hover_text(if scope == Scope::Group {
                "按主进程名称匹配整组"
            } else {
                "每个同名进程独立检测"
            })
            .clicked()
            {
                self.scope = scope;
                ui.ctx().request_repaint();
            }
        }
        let rect = Rect::from_center_size(
            bar.left_center() + vec2((bar.width() - 176.0) * 0.5, 0.0),
            vec2(bar.width() - 176.0, 34.0),
        );
        let id = ui.make_persistent_id(("app-name", self.index));
        let stroke = if ui.memory(|m| m.has_focus(id)) {
            Stroke::new(1.0, t.accent)
        } else {
            t.border()
        };
        ui.painter().rect(rect, 8, t.bg, stroke, StrokeKind::Inside);
        icon(
            ui.painter(),
            rect.left_center() + vec2(18.0, 0.0),
            icons::APP_WINDOW,
            18.0,
            t.muted,
        );
        let area = Rect::from_min_max(rect.min + vec2(34.0, 0.0), rect.max - vec2(8.0, 0.0));
        ui.place(
            area,
            TextEdit::singleline(&mut self.name)
                .id(id)
                .hint_text("进程名，如 chrome.exe")
                .font(FontId::proportional(14.0))
                .text_color(t.fg)
                .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(0, 7)))
                .min_size(area.size())
                .desired_width(area.width()),
        )
        .on_hover_text("填写进程完整名称，包含扩展名，忽略大小写和启动位置");
    }

    fn fields(&mut self, ui: &mut Ui, t: Theme, compact: bool, global: Option<&Rules>) {
        let bar = row(ui, if compact { 42.0 } else { 52.0 });
        let tabs = Rect::from_min_size(bar.left_center() - vec2(0.0, 17.0), vec2(264.0, 34.0));
        ui.painter().rect_filled(tabs, 9, t.rail);
        for (i, (policy, title)) in [
            (Policy::Custom, "自定义阈值"),
            (Policy::Mute, "仅静音"),
            (Policy::Cooldown, "仅冷却"),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                tabs.min + vec2(3.0 + i as f32 * 86.0, 3.0),
                vec2(86.0, 28.0),
            );
            if segment(
                ui,
                t,
                rect,
                ("app-mode", i),
                title,
                (self.policy == policy).then_some(t.accent),
            )
            .clicked()
            {
                if policy == Policy::Cooldown {
                    self.cooldown = Some(Cooldown::new(self.cooldown_minutes, Policy::Cooldown));
                } else {
                    self.policy = policy;
                }
                ui.ctx().request_repaint();
            }
        }
        if self.policy != Policy::Custom {
            ui.painter().text(
                bar.right_center(),
                Align2::RIGHT_CENTER,
                "阈值随全局设置更新",
                FontId::proportional(13.0),
                t.secondary,
            );
            let area = row(ui, if compact { 132.0 } else { 204.0 });
            let p = ui.painter();
            p.rect_filled(area.shrink2(vec2(0.0, 4.0)), 10, t.surface);
            let mid = area.center();
            if self.policy == Policy::Mute {
                icon(p, mid - vec2(0.0, 31.0), icons::BELL_SLASH, 27.0, t.amber);
            } else {
                p.text(
                    mid - vec2(0.0, 31.0),
                    Align2::CENTER_CENTER,
                    format!("通知冷却 {} 分钟", self.cooldown_minutes),
                    strong(16.0),
                    t.accent,
                );
            }
            p.text(
                mid,
                Align2::CENTER_CENTER,
                format!("沿用{}全局规则", self.scope.label()),
                strong(15.0),
                t.fg,
            );
            let text = global
                .map(|r| r.limits(self.scope))
                .filter(|l| l.enabled())
                .map(description)
                .unwrap_or_else(|| "此范围的全局检测未开启，开启后才会产生记录".to_owned());
            p.text(
                mid + vec2(0.0, 28.0),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(13.0),
                t.secondary,
            );
        } else {
            let left = bar.right_center() - vec2(84.0, 0.0);
            switch(ui, t, left, "app-muted", &mut self.muted);
            ui.painter().text(
                left + vec2(30.0, 0.0),
                Align2::LEFT_CENTER,
                "静音",
                strong(14.0),
                t.fg,
            );
            let draft = match self.scope {
                Scope::Single => &mut self.single,
                Scope::Group => &mut self.group,
            };
            ui.push_id(("custom", self.index), |ui| {
                draft.fields(ui, t, compact, self.scope)
            });
        }
    }
}

fn description(limits: Limits) -> String {
    let mut parts = Vec::new();
    for metric in Metric::ALL {
        if let Some(v) = metric.limit(limits) {
            parts.push(format!("{} ≥ {}", metric.label(), metric.threshold(v)));
        }
    }
    parts.push(format!("{} 秒", limits.seconds));
    parts.join("  ·  ")
}
