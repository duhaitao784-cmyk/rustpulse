//! 快捷静音只针对完整应用名和当前检测范围。过期后无需界面回调，采集线程自行恢复。
use super::{AlertsPage, Rules, Scope, Theme, editor::button};
use crate::{
    model::alerts::{
        AppRule,
        quiet::{Change, Mode, Snooze},
    },
    ui::{
        components::{action, icon, modal, row},
        pages::process_page::process_icon,
        theme::{serif, strong},
    },
};
use chrono::{DateTime, Local, Utc};
use egui::{Align2, Context, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::{Duration, Instant};

pub(super) enum Dialog {
    Application(String, Scope),
    Active,
}

pub(super) fn shortcut(
    ui: &Ui,
    t: Theme,
    area: Rect,
    id: impl egui::AsIdSalt,
    name: &str,
    scope: Scope,
) -> bool {
    let valid = AppRule::valid_name(name);
    let hit = if valid {
        action(ui, area, ("mute-application", id)).on_hover_text(format!(
            "{}  ·  {}\n限时静音、永久静音或恢复通知",
            name,
            scope.label()
        ))
    } else {
        ui.interact(
            area,
            ui.make_persistent_id(("mute-application", id)),
            egui::Sense::hover(),
        )
        .on_hover_text("此名称无法用于提醒规则")
    };
    let p = ui.painter();
    let hover = valid && (hit.hovered() || hit.has_focus());
    if hover {
        p.rect_filled(area, 6, t.amber.gamma_multiply(0.12));
    }
    let ink = if hover {
        t.amber
    } else if valid {
        t.secondary
    } else {
        t.muted
    };
    let caption = area.width() >= 54.0;
    let x = if caption { 17.0 } else { 0.0 };
    icon(
        p,
        area.center() - vec2(x, 0.0),
        icons::BELL_SLASH,
        16.0,
        ink,
    );
    if caption {
        p.text(
            area.center() + vec2(9.0, 0.0),
            Align2::CENTER_CENTER,
            "静音",
            strong(12.5),
            ink,
        );
    }
    valid && hit.clicked()
}

impl AlertsPage {
    pub fn quiet_change(&mut self, ctx: &Context, t: Theme) -> Option<Change> {
        if let Some((text, start)) = &self.feedback {
            let remaining = Duration::from_secs(4).saturating_sub(start.elapsed());
            if remaining.is_zero() || self.modal_open() {
                self.feedback = None;
            } else {
                ctx.request_repaint_after(remaining);
                let p = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("quiet-feedback"),
                ));
                let center = ctx.content_rect().center_top() + vec2(0.0, 32.0);
                let label = p.layout_no_wrap(text.clone(), strong(14.0), t.bg);
                p.rect_filled(
                    Rect::from_center_size(center, label.size() + vec2(34.0, 20.0)),
                    10,
                    t.accent,
                );
                p.galley(center - label.size() / 2.0, label, t.bg);
            }
        }
        let dialog = self.quick.as_ref()?;
        let now = Utc::now();
        let rules = &self.report.rules;
        let mut close = false;
        let view = modal(ctx, t, "alert-quiet", 18).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 72.0).min(462.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            let header = row(ui, 34.0);
            let title = match dialog {
                Dialog::Application(..) => "静音此应用",
                Dialog::Active => "限时静音管理",
            };
            icon(
                ui.painter(),
                header.left_center() + vec2(12.0, 0.0),
                icons::BELL_SLASH,
                23.0,
                t.accent,
            );
            ui.painter().text(
                header.left_center() + vec2(34.0, 0.0),
                Align2::LEFT_CENTER,
                title,
                serif(20.0),
                t.fg,
            );
            let dismiss =
                Rect::from_center_size(header.right_center() - vec2(31.0, 0.0), vec2(62.0, 30.0));
            close = button(ui, t, dismiss, "关闭", false).clicked();
            ui.add_space(9.0);
            match dialog {
                Dialog::Application(name, scope) => {
                    pick(ui, t, rules, name, *scope, now).map(|mode| Change {
                        name: name.clone(),
                        scope: *scope,
                        mode,
                    })
                }
                Dialog::Active => active(ui, t, rules, now),
            }
        });
        if close || view.should_close() || view.inner.is_some() {
            self.quick = None;
            ctx.request_repaint();
        }
        view.inner
    }

    pub fn quiet_feedback(&mut self, ctx: &Context, change: &Change) {
        let message = match change.mode {
            Mode::Session => "已静音至本次退出".into(),
            Mode::Until(end) => format!("已静音至 {}", end.with_timezone(&Local).format("%H:%M")),
            Mode::Resume => "已解除限时静音".into(),
            Mode::Always => "已加入静音名单".into(),
            Mode::Unmute => "已解除主动静音".into(),
        };
        let mut name: String = change.name.chars().take(12).collect();
        if name != change.name {
            name.push('…');
        }
        self.feedback = Some((
            format!("{name}  ·  {}  ·  {message}", change.scope.label()),
            Instant::now(),
        ));
        ctx.request_repaint();
    }
}

fn remaining(entry: &Snooze, now: DateTime<Utc>) -> String {
    let Some(end) = entry.until else {
        return "静音至本次退出".to_owned();
    };
    let seconds = (end - now).num_seconds().max(1);
    let left = if seconds >= 3600 {
        format!("{} 时 {} 分", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{} 分 {} 秒", seconds / 60, seconds % 60)
    } else {
        format!("{seconds} 秒")
    };
    format!(
        "剩余 {left}  ·  {} 到期",
        end.with_timezone(&Local).format("%H:%M")
    )
}

fn identity(ui: &Ui, t: Theme, rect: Rect, name: &str, scope: Scope, subtitle: &str) {
    let p = ui.painter();
    process_icon(p, rect.left_center() + vec2(21.0, 0.0), name, t, Some(32.0));
    let start = rect.left_center() + vec2(46.0, 0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), strong(15.0), t.fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 115.0);
    let label = p.layout_job(job);
    let badge =
        Rect::from_center_size(start + vec2(label.size().x + 34.0, -11.0), vec2(52.0, 21.0));
    p.rect_filled(badge, 6, t.blue.gamma_multiply(0.1));
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        scope.label(),
        strong(11.5),
        t.blue,
    );
    p.galley(start - vec2(0.0, 11.0 + label.size().y / 2.0), label, t.fg);
    p.text(
        start + vec2(0.0, 12.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(12.5),
        t.secondary,
    );
    ui.interact(
        rect,
        ui.make_persistent_id(("quiet-target", name, scope)),
        egui::Sense::hover(),
    )
    .on_hover_text(name);
}

fn pick(
    ui: &mut Ui,
    t: Theme,
    rules: &Rules,
    name: &str,
    scope: Scope,
    now: DateTime<Utc>,
) -> Option<Mode> {
    let current = rules.snoozes.find(name, scope, now);
    let manual = rules.effective(name, scope).origin.muted;
    let disabled = rules
        .apps
        .index(name, scope)
        .is_some_and(|i| !rules.apps.entries()[i].enabled);
    let area = row(ui, 64.0);
    ui.painter().rect_filled(area, 9, t.surface);
    let mut info = area.shrink2(vec2(6.0, 0.0));
    let mut selected = None;
    let description = if let Some(snooze) = current {
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let resume =
            Rect::from_center_size(area.right_center() - vec2(54.0, 0.0), vec2(88.0, 32.0));
        info.max.x = resume.left() - 4.0;
        if button(ui, t, resume, "提前解除", true).clicked() {
            selected = Some(Mode::Resume);
        }
        remaining(snooze, now)
    } else if manual {
        "已由应用规则静音，仍会保留超限记录和快照".into()
    } else {
        "仅影响同名应用的当前范围，CPU 和内存均静音".into()
    };
    identity(ui, t, info, name, scope, &description);
    ui.add_space(12.0);
    if manual {
        let line = row(ui, 40.0);
        if button(ui, t, line, "解除主动静音", true).clicked() {
            selected = Some(Mode::Unmute);
        }
    } else {
        let line = row(ui, 40.0);
        let width = (line.width() - 24.0) / 4.0;
        for (i, (caption, minutes)) in [
            ("15 分钟", 15),
            ("30 分钟", 30),
            ("1 小时", 60),
            ("2 小时", 120),
        ]
        .into_iter()
        .enumerate()
        {
            let area = Rect::from_min_size(
                line.min + vec2(i as f32 * (width + 8.0), 0.0),
                vec2(width, 40.0),
            );
            if button(ui, t, area, caption, false)
                .on_hover_text(format!(
                    "静音至 {}",
                    (now + chrono::Duration::minutes(minutes))
                        .with_timezone(&Local)
                        .format("%H:%M:%S")
                ))
                .clicked()
            {
                selected = Some(Mode::Until(now + chrono::Duration::minutes(minutes)));
            }
        }
        ui.add_space(9.0);
        let line = row(ui, 40.0);
        let left = Rect::from_min_size(line.min, vec2((line.width() - 8.0) / 2.0, 40.0));
        if button(ui, t, left, "直到本次退出", false).clicked() {
            selected = Some(Mode::Session);
        }
        let right = left.translate(vec2(left.width() + 8.0, 0.0));
        let permanent = ui
            .add_enabled_ui(!disabled, |ui| button(ui, t, right, "永久静音", false))
            .inner;
        if disabled {
            permanent.on_disabled_hover_text("已有停用的规则。请在应用规则中检查阈值后手动启用。");
        } else if permanent
            .on_hover_text("加入静音名单，保留已有阈值和冷却时长")
            .clicked()
        {
            selected = Some(Mode::Always);
        }
    }
    let note = row(ui, 35.0);
    let text = if manual && current.is_some() {
        "主动静音和限时静音同时生效。两项都解除后才会恢复通知。"
    } else if manual {
        "解除后沿用原有检测条件，期间的提醒不会补发。"
    } else {
        "静音期间保留记录。限时静音重启后仍有效，到期不补发。"
    };
    ui.painter().text(
        note.left_bottom() - vec2(0.0, 6.0),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(12.5),
        t.muted,
    );
    selected
}

fn active(ui: &mut Ui, t: Theme, rules: &Rules, now: DateTime<Utc>) -> Option<Change> {
    let items: Vec<_> = rules.snoozes.active(now).collect();
    if items.is_empty() {
        let line = row(ui, 80.0);
        ui.painter().text(
            line.center(),
            Align2::CENTER_CENTER,
            "暂无限时静音",
            strong(15.0),
            t.secondary,
        );
        return None;
    }
    ui.ctx().request_repaint_after(Duration::from_secs(1));
    let height = (ui.ctx().content_rect().height() - 162.0).min(360.0);
    let mut change = None;
    egui::ScrollArea::vertical().max_height(height).show_rows(
        ui,
        62.0,
        items.len(),
        |ui, range| {
            for index in range {
                let entry = items[index];
                let line = row(ui, 62.0);
                let rect =
                    Rect::from_center_size(line.right_center() - vec2(52.0, 0.0), vec2(88.0, 32.0));
                let info = Rect::from_min_max(line.min, pos2(rect.left() - 4.0, line.bottom()));
                identity(
                    ui,
                    t,
                    info,
                    &entry.name,
                    entry.scope,
                    &remaining(entry, now),
                );
                ui.painter()
                    .hline(line.x_range(), line.bottom(), t.divider());
                if ui
                    .push_id((&entry.name, entry.scope), |ui| {
                        button(ui, t, rect, "提前解除", false).clicked()
                    })
                    .inner
                {
                    change = Some(Change {
                        name: entry.name.clone(),
                        scope: entry.scope,
                        mode: Mode::Resume,
                    });
                }
            }
        },
    );
    change
}
