use super::{
    Alert, AlertsPage, Metric, Scope, Status, Theme, details::Details, duration_label, style,
};
use crate::{
    model::{alerts::NotificationResult, history::WINDOW},
    ui::{
        brand::Symbol,
        components::{action, icon, panel, row, segment},
        pages::{Page, ReplayRequest, process_page::process_icon},
        theme::strong,
    },
};
use egui::{Align2, Color32, FontId, Rect, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Filter {
    #[default]
    All,
    Active,
    Finished,
}

pub(super) enum ScrollTo {
    Top,
    Notification,
}

enum RowMode {
    Live { available: bool },
    History,
}

enum Review {
    Snapshot,
    Quiet,
    Process,
    System,
}

impl Filter {
    pub(super) fn includes(self, status: Status) -> bool {
        match self {
            Self::All => true,
            Self::Active => status == Status::Active,
            Self::Finished => status != Status::Active,
        }
    }
}

impl AlertsPage {
    pub(super) fn includes(&self, event: &Alert) -> bool {
        self.filter.includes(event.status) && (!self.groups_only || event.scope == Scope::Group)
    }

    pub(super) fn records(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        paused: bool,
    ) -> Option<(Metric, Instant)> {
        let has_groups = self.report.rules.scope_enabled(Scope::Group)
            || self.groups_only
            || self.report.events.iter().any(|e| e.scope == Scope::Group);
        let narrow = ui.available_width() < if has_groups { 900.0 } else { 810.0 };
        let height = (ui.available_height() - 2.0).max(112.0);
        let short = height < 200.0;
        let header = if height < 168.0 {
            38.0
        } else if short {
            44.0
        } else if height < 250.0 {
            48.0
        } else {
            58.0
        };
        let area = row(ui, height);
        let p = ui.painter();
        panel(p, area, t);
        let l = area.left() + 18.0;
        let r = area.right() - 18.0;
        let y = area.top() + header * 0.5;
        let title = p.text(
            pos2(l, y),
            Align2::LEFT_CENTER,
            if has_groups && area.width() < 430.0 {
                "记录"
            } else {
                "提醒记录"
            },
            strong(17.0),
            t.fg,
        );
        if area.width() >= if has_groups { 680.0 } else { 575.0 } {
            let subset = self
                .report
                .events
                .iter()
                .filter(|e| !self.groups_only || e.scope == Scope::Group);
            let total = subset.clone().count();
            let active = subset.filter(|e| e.status == Status::Active).count();
            p.text(
                title.right_center() + vec2(15.0, 0.0),
                Align2::LEFT_CENTER,
                format!("共 {total} 条   ·   {active} 条持续中"),
                FontId::proportional(13.0),
                if active > 0 { t.amber } else { t.muted },
            );
        }
        let tabs = Rect::from_center_size(pos2(r - 101.0, y), vec2(202.0, 34.0));
        if has_groups {
            let group =
                Rect::from_center_size(tabs.left_center() - vec2(57.0, 0.0), vec2(94.0, 32.0));
            let click =
                action(ui, group, "only-group-alerts").on_hover_text("只显示进程组的提醒记录");
            let ink = if self.groups_only {
                t.accent
            } else {
                t.secondary
            };
            if self.groups_only || click.hovered() || click.has_focus() {
                p.rect_filled(
                    group,
                    7,
                    if self.groups_only {
                        t.accent.gamma_multiply(0.1)
                    } else {
                        t.surface
                    },
                );
            }
            icon(
                p,
                group.left_center() + vec2(14.0, 0.0),
                if self.groups_only {
                    icons::CHECK_SQUARE
                } else {
                    icons::SQUARE
                },
                17.0,
                ink,
            );
            p.text(
                group.center() + vec2(10.0, 0.0),
                Align2::CENTER_CENTER,
                "仅进程组",
                strong(13.0),
                ink,
            );
            if click.clicked() {
                self.groups_only = !self.groups_only;
                self.scroll_to = Some(ScrollTo::Top);
                ui.ctx().request_repaint();
            }
        }
        p.rect_filled(tabs, 9, t.rail);
        for (index, (kind, label)) in [
            (Filter::All, "全部"),
            (Filter::Active, "持续中"),
            (Filter::Finished, "已结束"),
        ]
        .into_iter()
        .enumerate()
        {
            let at = tabs.left_center() + vec2(35.0 + index as f32 * 66.0, 0.0);
            let tab = Rect::from_center_size(at, vec2(64.0, 28.0));
            let click = segment(
                ui,
                t,
                tab,
                ("alerts-filter", kind),
                label,
                (kind == self.filter).then_some(t.accent),
            );
            if click.clicked() {
                self.filter = kind;
                self.scroll_to = Some(ScrollTo::Top);
                ui.ctx().request_repaint();
            }
        }
        let entries: Vec<_> = self
            .report
            .events
            .iter()
            .filter(|e| self.includes(e))
            .collect();
        let footer_height = if short { 28.0 } else { 39.0 };
        let mut body = Rect::from_min_max(
            area.min + vec2(1.0, header),
            area.max - vec2(1.0, footer_height),
        );
        p.hline(l..=r, body.bottom(), t.border());
        let snoozes = self.report.rules.snoozes.active(chrono::Utc::now()).count();
        if snoozes != 0 {
            let at = pos2(r - 58.0, body.bottom() + footer_height * 0.5);
            let area = Rect::from_center_size(at, vec2(116.0, 28.0));
            let click =
                action(ui, area, "active-snoozes").on_hover_text("查看剩余时间或提前解除限时静音");
            if click.hovered() || click.has_focus() {
                p.rect_filled(area, 6, t.blue.gamma_multiply(0.10));
            }
            icon(p, at - vec2(43.0, 0.0), icons::BELL_SLASH, 16.0, t.blue);
            p.text(
                at + vec2(9.0, 0.0),
                Align2::CENTER_CENTER,
                format!("限时静音 {snoozes}"),
                strong(13.0),
                t.blue,
            );
            if click.clicked() {
                self.quick = Some(super::quiet::Dialog::Active);
                ui.ctx().request_repaint();
            }
        }
        let footer = if snoozes != 0 && area.width() < 780.0 {
            "静音期间继续记录超限和峰值"
        } else if entries.is_empty() {
            "保留本次运行中最近 100 条已结束的提醒"
        } else if paused {
            "查看快照保持暂停，打开进程或整机曲线会恢复刷新"
        } else if narrow {
            "点击记录看进程曲线，「快照」看峰值，「回溯」看整机"
        } else {
            "点击记录查看进程或整组曲线，「快照」保留触发和峰值读数，「回溯」查看触发时的整机曲线"
        };
        icon(
            p,
            pos2(l + 8.0, body.bottom() + footer_height * 0.5),
            icons::INFO,
            16.0,
            t.muted,
        );
        p.text(
            pos2(l + 24.0, body.bottom() + footer_height * 0.5),
            Align2::LEFT_CENTER,
            footer,
            FontId::proportional(12.5),
            t.muted,
        );

        if entries.is_empty() {
            self.scrolled = false;
            let disabled = !self.report.rules.enabled()
                || (self.groups_only && !self.report.rules.scope_enabled(Scope::Group));
            let (message, tip) = if self.report.error.is_some() {
                ("采集暂时中断", "等待读数恢复后重新计时")
            } else if self.groups_only && disabled {
                ("进程组提醒已关闭", "可在「提醒设置」中启用进程组检测")
            } else if disabled {
                ("资源检测已关闭", "点击「提醒设置」开启 CPU 或内存检测")
            } else if self.filter == Filter::Finished {
                ("暂无已结束的提醒", "超标结束后，对应记录会出现在这里")
            } else {
                (
                    "暂无持续高占用提醒",
                    if has_groups {
                        "持续达到设定阈值后，提醒将显示在这里"
                    } else {
                        "单个进程达到阈值并持续足够长时，会在这里提醒你"
                    },
                )
            };
            let center = body.center();
            let fg = if disabled || self.report.error.is_some() {
                t.muted
            } else {
                t.green
            };
            let compact = body.height() < 128.0;
            let at = center - vec2(0.0, if compact { 26.0 } else { 33.0 });
            p.circle_filled(
                at,
                if compact { 17.0 } else { 26.0 },
                fg.gamma_multiply(0.11),
            );
            let side = if compact { 20.0 } else { 28.0 };
            if disabled {
                icon(p, at, icons::BELL_SLASH, side, fg);
            } else {
                Symbol::Page(Page::Performance).paint(p, at, side, fg, fg);
            }
            p.text(
                center + vec2(0.0, if compact { 7.0 } else { 16.0 }),
                Align2::CENTER_CENTER,
                message,
                strong(16.0),
                t.fg,
            );
            p.text(
                center + vec2(0.0, if compact { 32.0 } else { 43.0 }),
                Align2::CENTER_CENTER,
                tip,
                FontId::proportional(13.0),
                t.muted,
            );
            return None;
        }
        if !narrow && body.height() >= 110.0 {
            table_header(ui, t, &mut body);
        } else {
            p.hline(l..=r, body.top(), t.border());
        }
        let mut table = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let mut open = None;
        let height = if narrow { 94.0 } else { 72.0 };
        let end = self.report.at.unwrap_or_else(Instant::now);
        let mut scroll = egui::ScrollArea::vertical().id_salt(("alert-log", self.filter));
        // 同批可能有多条更新的静音记录，打开通知时直接定位第一条非静音记录。
        let first = entries.iter().position(|e| !e.origin.muted).unwrap_or(0);
        let step = height + table.spacing().item_spacing.y;
        let target = self.scroll_to.take();
        if let Some(ref to) = target {
            let index = match to {
                ScrollTo::Top => 0,
                ScrollTo::Notification => first,
            };
            scroll = scroll.vertical_scroll_offset(index as f32 * step);
        }
        let output = scroll
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show_rows(&mut table, height, entries.len(), |ui, range| {
                for i in range {
                    let event = entries[i];
                    let rect = row(ui, height);
                    let Some(at) = event.trigger.at else { continue };
                    let available = end.saturating_duration_since(at) <= WINDOW;
                    match draw_event(ui, t, rect, event, narrow, RowMode::Live { available }) {
                        Some(Review::Snapshot) => {
                            self.details = Some(Details::new(event));
                            ui.ctx().request_repaint();
                        }
                        Some(Review::Quiet) => {
                            self.quick = Some(super::quiet::Dialog::Application(
                                event.name.to_string(),
                                event.scope,
                            ));
                            ui.ctx().request_repaint();
                        }
                        Some(Review::Process) => {
                            self.replay = Some(ReplayRequest::from_alert(event, at));
                        }
                        Some(Review::System) => open = Some((event.metric, at)),
                        None => {}
                    }
                }
            });
        self.scrolled = !matches!(target, Some(ScrollTo::Notification))
            && (output.state.clamped_offset().y > 1.0
                || first as f32 * step >= output.inner_rect.height());
        open
    }
}

pub(super) fn status(t: Theme, state: Status) -> (&'static str, Color32) {
    match state {
        Status::Active => ("持续中", t.danger),
        Status::Recovered => ("已恢复", t.green),
        Status::Exited => ("已退出", t.muted),
        Status::GroupEnded => ("组已解散", t.muted),
        Status::Interrupted => ("采集中断", t.amber),
        Status::RuleChanged => ("规则变更", t.muted),
        Status::Stopped => ("监控结束", t.muted),
    }
}

pub(super) fn history_row(
    ui: &Ui,
    t: Theme,
    area: Rect,
    event: &std::sync::Arc<Alert>,
    narrow: bool,
) -> Option<super::history::Action> {
    use super::history::Action;
    match draw_event(ui, t, area, event, narrow, RowMode::History)? {
        Review::Quiet => Some(Action::Quiet(event.name.to_string(), event.scope)),
        _ => Some(Action::Snapshot(event.clone())),
    }
}

fn draw_event(
    ui: &Ui,
    t: Theme,
    rect: Rect,
    event: &Alert,
    narrow: bool,
    mode: RowMode,
) -> Option<Review> {
    let history = matches!(mode, RowMode::History);
    let p = ui.painter();
    let l = rect.left() + 18.0;
    let r = rect.right();
    let y = rect.center().y;
    let (state, fg) = status(t, event.status);
    let metric = event.metric;
    let value = metric.display(event.trigger.value);
    let peak = metric.display(event.peak.value);
    let threshold = metric.threshold(event.limit);
    let duration = duration_label(event.duration);
    let record = action(
        ui,
        Rect::from_min_max(rect.min, rect.max - vec2(83.0, 0.0)),
        ("alert-event", event.id),
    );
    if record.hovered() || record.has_focus() {
        p.rect_filled(rect, 0, t.surface);
    }
    if record.secondary_clicked() && crate::model::alerts::AppRule::valid_name(&event.name) {
        return Some(Review::Quiet);
    }
    let delivery = match event.notification.get() {
        Some(NotificationResult::Submitted) => {
            "\nWindows 已接收后台通知请求，横幅显示取决于系统设置。"
        }
        Some(NotificationResult::Failed) => "\n未能提交后台通知，提醒记录已保留。",
        None => "",
    };
    let replay = record.clicked().then_some(if history {
        Review::Snapshot
    } else {
        Review::Process
    });
    let hint = if history {
        "点击查看触发和峰值快照".to_owned()
    } else {
        format!("点击查看{}最近 10 分钟内的性能历史", event.scope.label())
    };
    record.on_hover_text(format!(
        "{}  ·  {}  ·  {}\n{} 触发值 {}    阈值 {}\n峰值 {}    持续 {}    {}\n{}{delivery}\n{hint}",
        event.name,
        event.identity(),
        if history {
            event.trigger.wall_at.format("%Y-%m-%d %T").to_string()
        } else {
            event.trigger.time()
        },
        metric.label(),
        value,
        threshold,
        peak,
        duration,
        state,
        event.origin_details(),
    ));
    p.hline(l..=r - 18.0, rect.bottom(), t.border());
    let at = pos2(l + 16.0, if narrow { y - 22.0 } else { y });
    process_icon(p, at, &event.name, t, Some(32.0));
    let mut name =
        egui::text::LayoutJob::simple_singleline(event.name.to_string(), strong(14.0), t.fg);
    let mut end = r - if narrow { 170.0 } else { 649.0 };
    let start = l + 43.0;
    if event.scope == Scope::Group {
        let badge = p.layout_no_wrap(
            format!("进程组 · {} 个", event.trigger.members),
            strong(11.5),
            t.blue,
        );
        let rect = Rect::from_center_size(
            pos2(end - badge.size().x / 2.0 - 6.0, at.y - 11.0),
            vec2(badge.size().x + 12.0, 21.0),
        );
        p.rect_filled(rect, 5, t.blue.gamma_multiply(0.11));
        p.galley(rect.center() - badge.size() * 0.5, badge, t.blue);
        end = rect.left() - 7.0;
    }
    name.wrap = egui::text::TextWrapping::truncate_at_width((end - start).max(1.0));
    let name = p.layout_job(name);
    p.galley(pos2(start, at.y - 11.0 - name.size().y / 2.0), name, t.fg);
    let mut pid = if history && narrow {
        format!(
            "PID {}  ·  {}",
            event.key.pid,
            event.trigger.wall_at.format(
                if event.key.pid > 99_999 || (event.origin.quiet.is_some() && rect.width() < 510.0)
                {
                    "%m-%d %H:%M"
                } else {
                    "%m-%d %T"
                }
            )
        )
    } else if narrow {
        format!("PID {}   ·   {}", event.key.pid, event.trigger.time())
    } else {
        format!("PID {}", event.key.pid)
    };
    if event.origin.muted {
        pid.push_str(match event.origin.quiet {
            Some(crate::model::alerts::quiet::Suppression::Cooldown(_)) => "  ·  冷却",
            Some(_) if narrow && rect.width() < 510.0 => "  ·  限时",
            Some(_) => "  ·  限时静音",
            None => "  ·  静音",
        });
    } else if event.origin.custom {
        pid.push_str("  ·  专属");
    }
    p.text(
        pos2(start, at.y + 11.0),
        Align2::LEFT_CENTER,
        pid,
        FontId::proportional(12.0),
        t.muted,
    );
    let (symbol, color) = style(metric, t);
    let tag = Rect::from_center_size(pos2(r - 120.0, at.y - 11.0), vec2(68.0, 22.0));
    let mute = Rect::from_center_size(pos2(r - 120.0, at.y + 13.0), vec2(68.0, 23.0));
    if super::quiet::shortcut(ui, t, mute, event.id, &event.name, event.scope) {
        return Some(Review::Quiet);
    }
    p.rect_filled(tag, 6, fg.gamma_multiply(0.12));
    p.text(tag.center(), Align2::CENTER_CENTER, state, strong(12.0), fg);
    if narrow {
        let bottom = y + 19.0;
        icon(p, pos2(l + 9.0, bottom), symbol, 17.0, color);
        p.text(
            pos2(l + 24.0, bottom),
            Align2::LEFT_CENTER,
            format!("{}  {}", metric.label(), value),
            strong(13.0),
            color,
        );
        p.text(
            pos2(l + 128.0, bottom),
            Align2::LEFT_CENTER,
            if history {
                format!("峰值 {peak}")
            } else {
                format!("阈值 {threshold}")
            },
            FontId::proportional(12.0),
            t.muted,
        );
        p.text(
            pos2(r - 87.0, bottom),
            Align2::RIGHT_CENTER,
            duration,
            strong(12.0),
            t.secondary,
        );
    } else {
        p.text(
            pos2(r - 598.0, y - if history { 10.0 } else { 0.0 }),
            Align2::CENTER_CENTER,
            event.trigger.time(),
            FontId::proportional(14.0),
            t.secondary,
        );
        if history {
            p.text(
                pos2(r - 598.0, y + 11.0),
                Align2::CENTER_CENTER,
                event.trigger.wall_at.format("%Y-%m-%d").to_string(),
                FontId::proportional(12.0),
                t.muted,
            );
        }
        icon(p, pos2(r - 530.0, y), symbol, 18.0, color);
        p.text(
            pos2(r - 502.0, y),
            Align2::CENTER_CENTER,
            metric.label(),
            strong(13.0),
            color,
        );
        p.text(
            pos2(r - 414.0, y - 10.0),
            Align2::CENTER_CENTER,
            value,
            strong(14.0),
            t.fg,
        );
        p.text(
            pos2(r - 414.0, y + 11.0),
            Align2::CENTER_CENTER,
            format!("阈值 {threshold}"),
            FontId::proportional(12.0),
            t.muted,
        );
        p.text(
            pos2(r - 304.0, y),
            Align2::CENTER_CENTER,
            peak,
            strong(14.0),
            color,
        );
        p.text(
            pos2(r - 206.0, y),
            Align2::CENTER_CENTER,
            duration,
            FontId::proportional(13.0),
            t.secondary,
        );
    }
    let offset = if history {
        0.0
    } else if narrow {
        20.0
    } else {
        15.0
    };
    let snapshot = Rect::from_center_size(pos2(r - 46.0, y - offset), vec2(62.0, 28.0));
    let click = action(ui, snapshot, ("alert-snapshot", event.id))
        .on_hover_text("查看触发和峰值快照，复制完整的提醒报告");
    if click.hovered() || click.has_focus() {
        p.rect_filled(snapshot, 6, t.blue.gamma_multiply(0.12));
    }
    icon(
        p,
        snapshot.center() - vec2(15.0, 0.0),
        icons::CAMERA,
        16.0,
        t.blue,
    );
    p.text(
        snapshot.center() + vec2(9.0, 0.0),
        Align2::CENTER_CENTER,
        "快照",
        strong(13.0),
        t.blue,
    );
    if click.clicked() {
        return Some(Review::Snapshot);
    }
    let RowMode::Live { available } = mode else {
        return replay;
    };
    let button = snapshot.translate(vec2(0.0, 2.0 * offset));
    if !available {
        ui.interact(
            button,
            ui.make_persistent_id(("alert-history", event.id)),
            egui::Sense::hover(),
        )
        .on_hover_text("整机曲线已过期。点击「快照」仍可查看触发和峰值读数。");
        p.text(
            button.center(),
            Align2::CENTER_CENTER,
            "已过期",
            FontId::proportional(12.0),
            t.muted,
        );
        return replay;
    }
    let click = action(ui, button, ("alert-history", event.id))
        .on_hover_text("查看触发时刻的整机曲线与进程排行");
    if click.hovered() || click.has_focus() {
        p.rect_filled(button, 6, t.accent.gamma_multiply(0.14));
    }
    icon(
        p,
        button.center() - vec2(15.0, 0.0),
        icons::CLOCK_COUNTER_CLOCKWISE,
        16.0,
        t.accent,
    );
    p.text(
        button.center() + vec2(9.0, 0.0),
        Align2::CENTER_CENTER,
        "回溯",
        strong(13.0),
        t.accent,
    );
    click.clicked().then_some(Review::System).or(replay)
}

pub(super) fn table_header(ui: &Ui, t: Theme, body: &mut Rect) {
    let p = ui.painter();
    let l = body.left() + 17.0;
    let head = Rect::from_min_size(body.min, vec2(body.width(), 34.0));
    p.rect_filled(head, 0, t.surface);
    let right = head.right();
    for (x, label) in [
        (l, "进程名称"),
        (right - 598.0, "触发时间"),
        (right - 509.0, "资源"),
        (right - 414.0, "触发值"),
        (right - 304.0, "峰值"),
        (right - 206.0, "持续时间"),
        (right - 120.0, "状态"),
        (right - 46.0, "查看"),
    ] {
        p.text(
            pos2(x, head.center().y),
            if x == l {
                Align2::LEFT_CENTER
            } else {
                Align2::CENTER_CENTER
            },
            label,
            strong(12.5),
            t.muted,
        );
    }
    body.min.y += head.height();
}
